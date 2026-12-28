// Adapted from PengVIn (phone_blend.rs, GPL-3.0-or-later).
// Smooths putting the phone away in first person by copying the way-in
// duration (800 ms) and curve (0x15) onto the phone pair's empty way-out
// timed definition when the pair node is constructed at title+0xc70a5f.

use std::ffi::c_void;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering::Relaxed;

const IMAGE: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";
const SWITCH: &str = "LARP_PHONE_BLEND";

/// Factory call to the pair constructor (image offset, 5-byte `call rel32`).
const SITE: usize = 0xc7_0a5f;
const CALL: [u8; 5] = [0xe8, 0x1c, 0x00, 0x00, 0x00];
/// Pair constructor: `(node, from) -> node`.
const BUILD: usize = 0xc7_0a80;
type Build = unsafe extern "win64" fn(usize, usize) -> usize;

/// Vtables (image offsets): pair node, pair definition, timed node definition.
const PAIR: usize = 0x65b_6a90;
const PAIR_DEF: usize = 0x664_15e0;
const TIMED_DEF: usize = 0x664_1680;
/// Phone blend pair definition hash at `def + 0x8`.
const PHONE: u32 = 0x0d02_c77e;

/// Struct field offsets.
const DEF: usize = 0x8;
const NAME: usize = 0x8;
const WAY_IN: usize = 0x50;
const WAY_OUT: usize = 0x58;
const ON: usize = 0x34;
const OFF: usize = 0x38;

static TITLE_BUILD: AtomicUsize = AtomicUsize::new(0);
static BASE: AtomicUsize = AtomicUsize::new(0);

unsafe extern "system" {
    fn GetCurrentProcess() -> *mut c_void;
    fn ReadProcessMemory(
        process: *mut c_void,
        base_address: *const c_void,
        buffer: *mut c_void,
        size: usize,
        bytes_read: *mut usize,
    ) -> i32;
    fn WriteProcessMemory(
        process: *mut c_void,
        base_address: *mut c_void,
        buffer: *const c_void,
        size: usize,
        bytes_written: *mut usize,
    ) -> i32;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Timed {
    on: u32,
    off: u32,
    curve: u32,
}

impl Timed {
    fn from(bytes: [u8; 12]) -> Self {
        let word = |i: usize| u32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
        Self {
            on: word(0),
            off: word(4),
            curve: word(8),
        }
    }
}

/// Returns `[time_off, curve]` to copy onto `way_out` when `way_out` is unset
/// (`on == 0 && off == 0`) and `way_in` has a non-zero duration.
fn way_back(way_in: Timed, way_out: Timed) -> Option<[u32; 2]> {
    (way_out.on == 0 && way_out.off == 0 && way_in.on > 0).then_some([way_in.on, way_in.curve])
}

fn read_mem<const N: usize>(at: usize) -> Option<[u8; N]> {
    if at < 0x10000 {
        return None;
    }
    let mut buf = [0u8; N];
    let mut got = 0usize;
    let ok = unsafe {
        ReadProcessMemory(
            GetCurrentProcess(),
            at as *const c_void,
            buf.as_mut_ptr().cast(),
            N,
            &mut got,
        )
    };
    (ok != 0 && got == N).then_some(buf)
}

fn write_mem(at: usize, bytes: &[u8]) -> bool {
    if at < 0x10000 {
        return false;
    }
    let mut wrote = 0usize;
    let ok = unsafe {
        WriteProcessMemory(
            GetCurrentProcess(),
            at as *mut c_void,
            bytes.as_ptr().cast(),
            bytes.len(),
            &mut wrote,
        )
    };
    ok != 0 && wrote == bytes.len()
}

fn qword(at: usize) -> Option<usize> {
    read_mem(at).map(usize::from_le_bytes)
}

fn ease(base: usize, node: usize) -> Option<u32> {
    if qword(node)? != base.checked_add(PAIR)? {
        return None;
    }
    let def = qword(node.checked_add(DEF)?)?;
    if qword(def)? != base.checked_add(PAIR_DEF)?
        || u32::from_le_bytes(read_mem(def.checked_add(NAME)?)?) != PHONE
    {
        return None;
    }
    let way_in = qword(def.checked_add(WAY_IN)?)?;
    let way_out = qword(def.checked_add(WAY_OUT)?)?;
    let timed_vt = base.checked_add(TIMED_DEF)?;
    if qword(way_in)? != timed_vt || qword(way_out)? != timed_vt {
        return None;
    }
    let [time, curve] = way_back(
        Timed::from(read_mem(way_in.checked_add(ON)?)?),
        Timed::from(read_mem(way_out.checked_add(ON)?)?),
    )?;
    let mut bytes = [0u8; 8];
    bytes[..4].copy_from_slice(&time.to_le_bytes());
    bytes[4..].copy_from_slice(&curve.to_le_bytes());
    write_mem(way_out.checked_add(OFF)?, &bytes).then_some(time)
}

unsafe extern "win64" fn built(node: usize, from: usize) -> usize {
    let title = unsafe { std::mem::transmute::<usize, Build>(TITLE_BUILD.load(Relaxed)) };
    let made = unsafe { title(node, from) };
    if let Some(time) = ease(BASE.load(Relaxed), node) {
        tracing::info!(
            ms = time,
            "phone blend: first-person phone put-away now eases back smoothly"
        );
    }
    made
}

pub fn install(blake3_hex: &str, base: usize) {
    if matches!(std::env::var(SWITCH).as_deref().map(str::trim), Ok("0" | "off" | "false" | "no")) {
        tracing::info!("phone blend: disabled ({SWITCH}=0)");
        return;
    }
    if !blake3_hex.eq_ignore_ascii_case(IMAGE) {
        tracing::debug!("phone blend: unsupported build");
        return;
    }
    BASE.store(base, Relaxed);
    TITLE_BUILD.store(base + BUILD, Relaxed);
    match unsafe { larp_loader::call_site(base + SITE, &CALL, built as *const () as usize) } {
        Ok(()) => tracing::info!(
            "phone blend: active at title+{SITE:#x} ({SWITCH}=0 disables)"
        ),
        Err(e) => tracing::warn!("phone blend: call-site hook at title+{SITE:#x} failed: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn call_target_and_easing_patch_match() {
        let rel = i32::from_le_bytes([CALL[1], CALL[2], CALL[3], CALL[4]]);
        assert_eq!((SITE + 5).wrapping_add_signed(rel as isize), BUILD);

        let base = 0x1_0000_0000usize;
        let mut way_in = [0u8; 0x40];
        way_in[..8].copy_from_slice(&(base + TIMED_DEF).to_le_bytes());
        way_in[ON..ON + 4].copy_from_slice(&800u32.to_le_bytes());
        way_in[OFF + 4..OFF + 8].copy_from_slice(&0x15u32.to_le_bytes());

        let mut way_out = [0u8; 0x40];
        way_out[..8].copy_from_slice(&(base + TIMED_DEF).to_le_bytes());

        let mut def = [0u8; 0x60];
        def[..8].copy_from_slice(&(base + PAIR_DEF).to_le_bytes());
        def[NAME..NAME + 4].copy_from_slice(&PHONE.to_le_bytes());
        def[WAY_IN..WAY_IN + 8].copy_from_slice(&(way_in.as_ptr() as usize).to_le_bytes());
        def[WAY_OUT..WAY_OUT + 8].copy_from_slice(&(way_out.as_mut_ptr() as usize).to_le_bytes());

        let node: [usize; 2] = [base + PAIR, def.as_ptr() as usize];

        assert_eq!(ease(base, node.as_ptr() as usize), Some(800));
        assert_eq!(&way_out[OFF..OFF + 4], &800u32.to_le_bytes());
        assert_eq!(&way_out[OFF + 4..OFF + 8], &0x15u32.to_le_bytes());
        // Second call sees way_out already populated and does nothing.
        assert_eq!(ease(base, node.as_ptr() as usize), None);
    }
}