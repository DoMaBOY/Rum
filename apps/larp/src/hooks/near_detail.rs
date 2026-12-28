// Adapted from Kelvaroq-Resurrectum b29 / InternalEXE/coroq 94af8af1 (GPL-3.0-or-later).
// Recomputes far frustum corners in double precision to stop near-detail border pop-out.

use std::sync::atomic::{AtomicUsize, Ordering};

const IMAGE: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";
const SWITCH: &str = "LARP_NEAR_DETAIL";

const CORNER: usize = 0x55C_A220;
const CORNER_BYTES: [u8; 104] = [
    0x48, 0x81, 0xEC, 0x88, 0x00, 0x00, 0x00, 0xC5, 0x78, 0x29, 0x6C, 0x24, 0x70, 0xC5, 0x78, 0x29,
    0x64, 0x24, 0x60, 0xC5, 0x78, 0x29, 0x5C, 0x24, 0x50, 0xC5, 0x78, 0x29, 0x54, 0x24, 0x40, 0xC5,
    0x78, 0x29, 0x4C, 0x24, 0x30, 0xC5, 0x78, 0x29, 0x44, 0x24, 0x20, 0xC5, 0xF8, 0x29, 0x7C, 0x24,
    0x10, 0xC5, 0xF8, 0x29, 0x34, 0x24, 0xC5, 0xF8, 0x28, 0xA9, 0x90, 0x00, 0x00, 0x00, 0xC4, 0xE2,
    0x79, 0x18, 0x41, 0x44, 0xC5, 0x78, 0x28, 0x81, 0xB0, 0x00, 0x00, 0x00, 0xC4, 0x62, 0x79, 0x18,
    0x49, 0x4C, 0xC5, 0xF8, 0x28, 0xB1, 0x80, 0x00, 0x00, 0x00, 0xC4, 0xE2, 0x79, 0x18, 0x59, 0x40,
    0xC5, 0xF8, 0x28, 0xB9, 0xA0, 0x00, 0x00, 0x00,
];
const CALLS: [usize; 8] = [
    0xA1_C6C9, 0xA1_C6E6, 0xA1_C703, 0xA1_C720,
    0xA1_C8AB, 0xA1_C8CD, 0xA1_C8EF, 0xA1_C914,
];

const CAMERA: usize = 0x40;
const PROJECTION: usize = 0x80;
const VIEWPORT: usize = 0x200;

type Corner = unsafe extern "system" fn(*const u8, f32, f32, *mut [f32; 4], *mut [f32; 4]);
type Matrix = [[f64; 4]; 4];

static TITLE: AtomicUsize = AtomicUsize::new(0);

unsafe fn matrix(view: *const u8, at: usize) -> Matrix {
    unsafe { view.add(at).cast::<[[f32; 4]; 4]>().read_unaligned() }.map(|row| row.map(f64::from))
}

fn times(a: &Matrix, b: &Matrix) -> Matrix {
    a.map(|row| std::array::from_fn(|c| (0..4).map(|k| row[k] * b[k][c]).sum()))
}

fn seen_at(to_screen: &Matrix, screen: [f64; 4]) -> Option<[f32; 4]> {
    let mut rows: [[f64; 5]; 4] = std::array::from_fn(|r| {
        std::array::from_fn(|c| if c < 4 { to_screen[c][r] } else { screen[r] })
    });
    for k in 0..4 {
        let pivot = (k..4).max_by(|&a, &b| rows[a][k].abs().total_cmp(&rows[b][k].abs()))?;
        rows.swap(k, pivot);
        let lead = rows[k];
        if lead[k] == 0.0 {
            return None;
        }
        for row in &mut rows[k + 1..] {
            let share = row[k] / lead[k];
            row.iter_mut().zip(lead).for_each(|(v, l)| *v -= share * l);
        }
    }
    let mut point = [0.0; 4];
    for r in (0..4).rev() {
        let known: f64 = (r + 1..4).map(|c| rows[r][c] * point[c]).sum();
        point[r] = (rows[r][4] - known) / rows[r][r];
    }
    let point = point.map(|v| (v / point[3]) as f32);
    point.iter().all(|v| v.is_finite()).then_some(point)
}

unsafe extern "system" fn corner(
    view: *const u8,
    x: f32,
    y: f32,
    near: *mut [f32; 4],
    far: *mut [f32; 4],
) {
    let title: Corner = unsafe { std::mem::transmute(TITLE.load(Ordering::Acquire)) };
    unsafe { title(view, x, y, near, far) };
    let to_screen =
        unsafe { times(&times(&matrix(view, CAMERA), &matrix(view, PROJECTION)), &matrix(view, VIEWPORT)) };
    if let Some(point) = seen_at(&to_screen, [f64::from(x), f64::from(y), 1.0, 1.0]) {
        unsafe { far.write_unaligned(point) };
    }
}

const fn call(at: usize) -> [u8; 5] {
    let to = ((CORNER - at - 5) as u32).to_le_bytes();
    [0xE8, to[0], to[1], to[2], to[3]]
}

unsafe fn redirect(base: usize) -> Result<(), String> {
    let read = |rva: usize, len: usize| unsafe {
        std::slice::from_raw_parts((base + rva) as *const u8, len)
    };
    if read(CORNER, CORNER_BYTES.len()) != CORNER_BYTES {
        return Err(format!("title+{CORNER:#x} does not match expected bytes"));
    }
    if let Some(at) = CALLS.iter().find(|&&at| read(at, 5) != call(at)) {
        return Err(format!("title+{at:#x} does not match expected call"));
    }
    TITLE.store(base + CORNER, Ordering::Release);
    for at in CALLS {
        unsafe { larp_loader::call_site(base + at, &call(at), corner as *const () as usize) }
            .map_err(|e| format!("title+{at:#x}: {e}"))?;
    }
    Ok(())
}

pub fn install(blake3_hex: &str, base: usize) {
    const WITHOUT: &str = "small objects near the player can vanish for a frame";
    if matches!(std::env::var(SWITCH).as_deref().map(str::trim), Ok("0" | "off" | "false" | "no")) {
        tracing::info!("near detail: title default ({SWITCH}=0): {WITHOUT}");
        return;
    }
    if !blake3_hex.eq_ignore_ascii_case(IMAGE) {
        tracing::debug!("near detail: unsupported build: {WITHOUT}");
        return;
    }
    match unsafe { redirect(base) } {
        Ok(()) => tracing::info!(
            "near detail: double-precision frustum far corners active (title+{:#x}; {SWITCH}=0 disables)",
            CALLS[0]
        ),
        Err(why) => tracing::warn!("near detail: {why}: {WITHOUT}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn singular_view_returns_none() {
        assert_eq!(seen_at(&[[0.0; 4]; 4], [0.0, 0.0, 1.0, 1.0]), None);
    }
}