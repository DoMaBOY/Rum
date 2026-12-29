// Adapted from Kelvaroq-Resurrectum b29 (build 28) / Clancy / Coroq (GPL-3.0-or-later).
// Doubles 1,750-entry pools (preventing title+0x4F29D73 int 3 crashes), raises frame-job
// and worker pool limits, and returns null instead of trapping at title+0xC3263B.

use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};

const IMAGE: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";
const SWITCH: &str = "LARP_TITLE_POOLS";

const SIZE_OF: usize = 0x50C_EF40;
const SIZE_OF_ENTRY: [u8; 7] = [0x85, 0xD2, 0x74, 0x2A, 0x41, 0x89, 0xD2];

const FULL_ONE: u32 = 1_750;
const TIMES: u32 = 2;

struct Named {
    name: u32,
    what: &'static str,
    larger: fn(u32) -> u32,
}

const NAMED: [Named; 4] = [
    Named { name: 0x2B86_8553, what: "frame job contexts", larger: |n| n.max(32) },
    Named { name: 0x1EFC_75E3, what: "worker objects (192B)", larger: twice },
    Named { name: 0xDA79_3F18, what: "worker objects (544B)", larger: twice },
    Named { name: 0x89FD_A7D2, what: "worker objects (224B)", larger: twice },
];

fn twice(n: u32) -> u32 {
    n.saturating_mul(2).min(0x1_FFF0).max(n)
}

const NOTHING_LEFT: usize = 0xC3_263B;
const NOTHING_LEFT_OLD: [u8; 10] = [0x31, 0xFF, 0xE9, 0xA6, 0x00, 0x00, 0x00, 0xCC, 0x31, 0xFF];
const NOTHING_LEFT_NEW: [u8; 10] = [0x31, 0xFF, 0xE9, 0xA6, 0x00, 0x00, 0x00, 0xEB, 0xF7, 0xCC];

#[repr(C)]
struct Entry {
    name: u32,
    size: u32,
    next: *const Entry,
}

unsafe fn looked_up(table: *const *const Entry, buckets: u32, name: u32) -> Option<u32> {
    if buckets == 0 {
        return None;
    }
    let mut entry = unsafe { table.add((name % buckets) as usize).read() };
    while !entry.is_null() {
        let e = unsafe { &*entry };
        if e.name == name {
            return (e.size != u32::MAX).then_some(e.size);
        }
        entry = e.next;
    }
    None
}

static TABLE: AtomicUsize = AtomicUsize::new(0);
const MOST_POOLS: usize = 2048;
static ASKED: [AtomicU64; MOST_POOLS] = [const { AtomicU64::new(0) }; MOST_POOLS];
static POOLS: AtomicUsize = AtomicUsize::new(0);
static MADE_LARGER: AtomicU32 = AtomicU32::new(0);

fn is_configuration(table: *const *const Entry, buckets: u32) -> bool {
    match TABLE.load(Ordering::Relaxed) {
        0 => {
            let known = NAMED.iter().any(|n| unsafe { looked_up(table, buckets, n.name) }.is_some());
            if known {
                TABLE.store(table as usize, Ordering::Relaxed);
            }
            known
        }
        at => at == table as usize,
    }
}

fn keep(name: u32, size: u32) -> bool {
    let word = u64::from(name) << 32 | u64::from(size);
    let n = POOLS.load(Ordering::Relaxed).min(MOST_POOLS);
    if ASKED[..n].iter().any(|a| a.load(Ordering::Relaxed) == word) {
        return false;
    }
    let at = POOLS.fetch_add(1, Ordering::Relaxed);
    if let Some(slot) = ASKED.get(at) {
        slot.store(word, Ordering::Relaxed);
        true
    } else {
        false
    }
}

fn made_larger(name: u32, size: u32) -> Option<(u32, &'static str)> {
    let (larger, what) = match NAMED.iter().find(|n| n.name == name) {
        Some(n) => ((n.larger)(size), n.what),
        None if size == FULL_ONE => (size * TIMES, "1750-entry object pool"),
        None => return None,
    };
    (larger > size).then_some((larger, what))
}

extern "system" fn size_of(table: *const *const Entry, buckets: u32, name: u32, otherwise: u32) -> u32 {
    let size = unsafe { looked_up(table, buckets, name) }.unwrap_or(otherwise);
    if !is_configuration(table, buckets) {
        return size;
    }
    let first = keep(name, size);
    let Some((larger, what)) = made_larger(name, size) else {
        return size;
    };
    if first {
        MADE_LARGER.fetch_add(1, Ordering::Relaxed);
        tracing::info!("title pools: {what} ({name:#010x}): {size} -> {larger}");
    }
    larger
}

pub fn install(blake3_hex: &str, base: usize) {
    if matches!(std::env::var(SWITCH).as_deref().map(str::trim), Ok("0" | "off" | "false" | "no")) {
        tracing::info!("title pools: disabled ({SWITCH}=0)");
        return;
    }
    if !blake3_hex.eq_ignore_ascii_case(IMAGE) {
        tracing::debug!("title pools: unsupported build");
        return;
    }
    match unsafe { larp_loader::replace(base + SIZE_OF, &SIZE_OF_ENTRY, size_of as *const () as usize) } {
        Ok(()) => tracing::info!(
            "title pools: active at title+{SIZE_OF:#x} (1750->3500 + worker/job pools; {SWITCH}=0 disables)"
        ),
        Err(e) => tracing::warn!("title pools: replace at title+{SIZE_OF:#x} failed: {e}"),
    }
    if let Err(e) = unsafe { larp_loader::patch(base + NOTHING_LEFT, &NOTHING_LEFT_OLD, &NOTHING_LEFT_NEW) } {
        tracing::warn!("title pools: null-return patch at title+{NOTHING_LEFT:#x} failed: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raises_named_and_1750_pools_only() {
        assert_eq!(made_larger(0x1111_2222, 1_750).map(|x| x.0), Some(3_500));
        assert_eq!(made_larger(0x2B86_8553, 3).map(|x| x.0), Some(32));
        assert_eq!(made_larger(0x1111_2222, 500), None);
    }
}