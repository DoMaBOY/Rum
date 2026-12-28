// Adapted from Kelvaroq-Resurrectum b29 (build 28) / Clancy / Coroq (GPL-3.0-or-later).
// Relocates the 47,500-entry drawable scene queue (title+0x940BFF0) into a fenced 32 MB block
// so dense frames cannot overwrite the queue cursor (title+0x4DAC096 / 0xD311AD crash).

use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

const IMAGE: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";
const SWITCH: &str = "LARP_SCENE_QUEUE";

const QUEUE: u32 = 0x940_BFF0;
const CURSOR: u32 = 0x957_F170;
const ENTRY: u32 = 0x20;
const STOCK: usize = 47_500;
const _: () = assert!((CURSOR - QUEUE) as usize == STOCK * ENTRY as usize);

const POOL: u32 = 0x93F_6820;
const GAP: i32 = (QUEUE - POOL) as i32;
const SITES: u32 = 30;

const ENTRIES: u32 = 1 << 20;
const ROOM: u32 = ENTRIES * ENTRY;
const PAGE: usize = 0x1000;

const FIELDS: [(u32, i32); 10] = [
    (0x10E_0D36, GAP),
    (0x10E_0D3E, GAP),
    (0x25F_5512, GAP),
    (0x25F_551A, GAP),
    (0x3D7_5901, GAP),
    (0x3D7_7276, GAP),
    (0x547_C0BF, GAP),
    (0x220_117E, GAP + 0x18),
    (0x266_B929, GAP + 0x18),
    (0x547_BFF7, GAP + 0x0C),
];
const NEGATED: [(u32, i32); 7] = [
    (0x220_0F32, -GAP),
    (0x266_B8B4, -GAP),
    (0x3D7_58C0, -GAP),
    (0x3D7_58ED, -GAP),
    (0x3D7_71DB, -GAP),
    (0x546_C607, -GAP),
    (0x547_BF87, -GAP),
];

const COMPACT: usize = 0xD3_1110;
const COMPACT_ENTRY: [u8; 5] = [0x41, 0x56, 0x56, 0x57, 0x53];
const RESET: usize = 0xE4_9D00;
const RESET_ENTRY: [u8; 11] = [0x48, 0x83, 0xEC, 0x28, 0x48, 0x8D, 0x0D, 0x15, 0xCB, 0x5A, 0x08];

static AT: AtomicUsize = AtomicUsize::new(0);
static CURSOR_AT: AtomicUsize = AtomicUsize::new(0);
static HOLDS: AtomicUsize = AtomicUsize::new(STOCK);
static MOST: AtomicU64 = AtomicU64::new(0);
static TOLD: AtomicU64 = AtomicU64::new(0);
static COMPACTS: AtomicUsize = AtomicUsize::new(0);
static RESETS: AtomicUsize = AtomicUsize::new(0);

fn enabled() -> bool {
    !matches!(std::env::var(SWITCH).as_deref().map(str::trim), Ok("0" | "off" | "false" | "no"))
}

fn last_page(home: usize) -> usize {
    (home + ROOM as usize) / PAGE * PAGE - PAGE
}

fn fence_off(page: usize) {
    unsafe extern "system" {
        fn VirtualProtect(addr: *const c_void, size: usize, protect: u32, old: *mut u32) -> i32;
    }
    const PAGE_NOACCESS: u32 = 0x01;
    let mut old = 0u32;
    if unsafe { VirtualProtect(page as *const c_void, PAGE, PAGE_NOACCESS, &mut old) } == 0 {
        tracing::warn!("scene queue: could not fence guard page at {page:#x}");
    }
}

/// Call BEFORE any detours are installed (next to `subrender::recording_threads`).
pub fn room(blake3_hex: &str, base: usize) {
    if !blake3_hex.eq_ignore_ascii_case(IMAGE) {
        return;
    }
    AT.store(base + QUEUE as usize, Ordering::Release);
    CURSOR_AT.store(base + CURSOR as usize, Ordering::Release);
    if !enabled() {
        tracing::info!("scene queue: stock {STOCK} entries ({SWITCH}=0)");
        return;
    }
    // Verify all 7 negated displacement fields before moving anything.
    if let Some(&(rva, old)) = NEGATED.iter().find(|&&(rva, old)| {
        unsafe { std::slice::from_raw_parts((base + rva as usize) as *const u8, 4) != old.to_le_bytes() }
    }) {
        tracing::warn!("scene queue: unexpected negated field at title+{rva:#x} (expected {old:#x}); left stock");
        return;
    }
    let spec = larp_loader::Moved {
        rva: QUEUE,
        len: CURSOR - QUEUE,
        room: ROOM,
        sites: SITES,
        extra: &[],
        fields: &FIELDS,
    };
    match unsafe { larp_loader::move_data(base, &[spec]) } {
        Ok(homes) => {
            let home = homes[0];
            let delta = home as i64 - (base + QUEUE as usize) as i64;
            for &(rva, old) in &NEGATED {
                let Ok(new) = i32::try_from(i64::from(old) - delta) else {
                    tracing::error!("scene queue: negated field at title+{rva:#x} out of i32 reach");
                    return;
                };
                if let Err(e) = unsafe {
                    larp_loader::patch(base + rva as usize, &old.to_le_bytes(), &new.to_le_bytes())
                } {
                    tracing::error!("scene queue: negated patch at title+{rva:#x} failed: {e}");
                    return;
                }
            }
            fence_off(last_page(home));
            AT.store(home, Ordering::Release);
            let capacity = (last_page(home) - home) / ENTRY as usize;
            HOLDS.store(capacity, Ordering::Release);
            tracing::info!(
                "scene queue: relocated to {capacity}-entry fenced block (stock {STOCK}; {SWITCH}=0 disables)"
            );
        }
        Err(e) => tracing::warn!("scene queue: not moved ({e}); keeping stock {STOCK} entries"),
    }
}

/// Optional peak-occupancy logger. Call after `room` and before the title starts.
pub fn count(blake3_hex: &str, base: usize) {
    if !blake3_hex.eq_ignore_ascii_case(IMAGE) {
        return;
    }
    for (rva, entry, rip, hook, original) in [
        (COMPACT, &COMPACT_ENTRY[..], &[][..], compacting as *const () as usize, &COMPACTS),
        (RESET, &RESET_ENTRY[..], &[7usize][..], resetting as *const () as usize, &RESETS),
    ] {
        if let Err(e) = unsafe { larp_loader::detour(base + rva, entry, rip, hook, original) } {
            tracing::warn!("scene queue: counter detour at title+{rva:#x} failed: {e}");
        }
    }
}

extern "system" fn compacting() -> usize {
    look();
    let orig: extern "system" fn() -> usize = unsafe { std::mem::transmute(COMPACTS.load(Ordering::Acquire)) };
    orig()
}

extern "system" fn resetting() -> usize {
    look();
    let orig: extern "system" fn() -> usize = unsafe { std::mem::transmute(RESETS.load(Ordering::Acquire)) };
    orig()
}

fn look() {
    let cursor_ptr = CURSOR_AT.load(Ordering::Relaxed);
    if cursor_ptr == 0 {
        return;
    }
    let cursor = unsafe { (*(cursor_ptr as *const AtomicUsize)).load(Ordering::Relaxed) };
    let now = (cursor.saturating_sub(AT.load(Ordering::Relaxed)) / ENTRY as usize) as u64;
    if now > MOST.fetch_max(now, Ordering::Relaxed) {
        let told = TOLD.load(Ordering::Relaxed);
        let step = if now > STOCK as u64 { 10_000 } else { 5_000 };
        if now >= told + step || (now > STOCK as u64 && told <= STOCK as u64) {
            TOLD.store(now, Ordering::Relaxed);
            tracing::info!(
                entries = now,
                capacity = HOLDS.load(Ordering::Relaxed),
                "scene queue: new peak draw entries (stock limit {STOCK})"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_page_and_field_tables_are_consistent() {
        assert_eq!(GAP, 0x1_57D0);
        let home = 0x1_5000_0030usize;
        let end = last_page(home);
        assert_eq!(end % PAGE, 0);
        assert!(end + PAGE <= home + ROOM as usize);
        assert!((end - home) / ENTRY as usize > 20 * STOCK);
    }
}