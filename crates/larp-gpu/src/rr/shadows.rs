// Adapted from Kelvaroq-Resurrectum b29 (GPL-3.0-or-later) / 808squigg Fidelity 1.7.2.
// Feeds host user-data words to the 20 enhanced Sun RT shadow shaders (b19)
// and the 5 full-rate Lamp RT shadow shaders (b21).

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

pub(crate) const USER_SUN_WORD: u32 = 0x1a1;
pub(crate) const USER_SUN_SEED: u32 = 0x1a2;
pub(crate) const USER_SUN_OPTIONS: u32 = 0x1a3;

pub(crate) const USER_LAMP_WORD: u32 = 0x1a6;
pub(crate) const USER_LAMP_SEED: u32 = 0x1a7;
pub(crate) const USER_LAMP_OPTIONS: u32 = 0x1a8;

const SUN_RR_ON: u32 = 0x5252_3173;     // sun_rr.hlsli
const LAMPS_RAW: u32 = 0x5252_4c70;     // lamps.hlsli
const LAMPS_FRESH: u32 = 0x5252_4c71;   // lamps.hlsli (clears raw atlas history after RR->SR)
const LAMP_MOST: u32 = 8;

const ONE_RAY: u32 = 1;
const TWO_RAYS: u32 = 2;
const WHOLE_LEAVES: u32 = 4;

const SUN_WORDS: [(u32, u32); 3] = [
    (0, USER_SUN_WORD),
    (1, USER_SUN_SEED),
    (2, USER_SUN_OPTIONS),
];

const LAMP_WORDS: [(u32, u32); 3] = [
    (0, USER_LAMP_WORD),
    (1, USER_LAMP_SEED),
    (2, USER_LAMP_OPTIONS),
];

const SUN_PROGRAMS: [&str; 20] = [
    "1250dc0656b3c091", "221925bf9ed4e06e", "22f3f0f74693bff9", "43ce3255529b200a",
    "534b3645dd344ab2", "693d1d787d4a22eb", "7ec122fc9eedf367", "813783478ebb80e6",
    "881646f629ed5b13", "9701445db7a7e2f9", "9ad3577822ed8af2", "a41f0b553a07e79d",
    "a96bb7e19625fc8d", "b1e1f8b58b12a8bb", "c2d3fdeffa839418", "d50c03da6d935d87",
    "e9c39e7efe3c508d", "f656e96a62bb116b", "fb515ca95d694c18", "ffd9788ba9fec033",
];

const SUN_EVERY_PIXEL: [bool; 20] = [
    true, false, false, true, true, false, false, true, true, false,
    false, true, false, true, false, false, true, false, true, true,
];

const LAMP_PROGRAMS: [&str; 5] = [
    "002e93a6cc2aa355", // _Half
    "07c93bfb77fecebb", // _Full
    "0e64f14fae060d04", // _Quarter
    "96ccb14ef981fd85", // _Eighth
    "dbdbf36298727135", // _FullAdaptive
];

static LAMP_LAST: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];

fn on_unless_zero(v: Option<&str>) -> bool {
    !matches!(v.map(str::trim), Some("0" | "off" | "false" | "OFF" | "FALSE"))
}

fn raw_sun_asked() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| on_unless_zero(std::env::var("LARP_RR_RAW_SUN").ok().as_deref()))
}

fn raw_lamps_asked() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| on_unless_zero(std::env::var("LARP_RR_RAW_LOCAL_SHADOWS").ok().as_deref()))
}

fn sun_options() -> u32 {
    static OPTS: OnceLock<u32> = OnceLock::new();
    *OPTS.get_or_init(|| {
        let rays = match std::env::var("LARP_SUN_RAYS").ok().as_deref().map(str::trim) {
            Some("0" | "1") => ONE_RAY,
            Some("2") => TWO_RAYS,
            _ => 0, // Default: 4 rays/px
        };
        let leaves = if on_unless_zero(std::env::var("LARP_SUN_LEAF_ALPHA").ok().as_deref()) {
            0
        } else {
            WHOLE_LEAVES
        };
        rays | leaves
    })
}

fn lamp_options() -> u32 {
    static OPTS: OnceLock<u32> = OnceLock::new();
    *OPTS.get_or_init(|| match std::env::var("LARP_LOCAL_SHADOW_RAYS").ok().as_deref().map(str::trim) {
        Some("0" | "1") => ONE_RAY,
        Some("2") => TWO_RAYS,
        _ => 0, // Default: up to 4 rays/px in soft penumbras under RR
    })
}

fn lamp_after_raw(last: u64, seed: u32) -> u64 {
    let before = if (last >> 32) as u32 == seed { last as u32 } else { 0 };
    u64::from(seed) << 32 | u64::from((before + 1).min(LAMP_MOST))
}

fn lamp_after_fresh(last: u64) -> Option<u64> {
    (last as u32 != 0).then(|| last - 1)
}

/// Returns `(slot, &[(user_data_dword_index, host_word_kind)])` for Pass 1 Sun/Lamp replacements.
pub(crate) fn extra_words(hash: &str, stage: &str) -> Option<(u8, &'static [(u32, u32)])> {
    if stage != "compute" {
        return None;
    }
    if let Ok(idx) = SUN_PROGRAMS.binary_search(&hash) {
        let words = if SUN_EVERY_PIXEL[idx] { &SUN_WORDS[..] } else { &SUN_WORDS[2..] };
        return Some((idx as u8, words));
    }
    if let Ok(idx) = LAMP_PROGRAMS.binary_search(&hash) {
        return Some((idx as u8, &LAMP_WORDS));
    }
    None
}

/// Resolves Pass 1 Sun/Lamp host words inside `draw.rs::host_word`.
pub(crate) fn word_for(kind: u32, slot: u8) -> Option<u32> {
    let seed = crate::queue::presented() as u32;
    match kind {
        USER_SUN_WORD => {
            let idx = usize::from(slot);
            if idx < SUN_PROGRAMS.len() && crate::rr::ready() && raw_sun_asked() {
                static SAID: AtomicBool = AtomicBool::new(false);
                if !SAID.swap(true, Relaxed) {
                    tracing::info!("Ray Reconstruction: raw 4-ray sun RT shadows active (LARP_RR_RAW_SUN=0 disables)");
                }
                Some(SUN_RR_ON)
            } else {
                Some(0)
            }
        }
        USER_SUN_SEED => Some(seed),
        USER_SUN_OPTIONS => Some(sun_options()),
        USER_LAMP_WORD => {
            let idx = usize::from(slot);
            if idx >= LAMP_PROGRAMS.len() {
                return Some(0);
            }
            if crate::rr::ready() && raw_lamps_asked() {
                let _ = LAMP_LAST[idx].fetch_update(Relaxed, Relaxed, |last| Some(lamp_after_raw(last, seed)));
                static SAID: AtomicBool = AtomicBool::new(false);
                if !SAID.swap(true, Relaxed) {
                    tracing::info!("Ray Reconstruction: raw full-rate lamp RT shadows active (LARP_RR_RAW_LOCAL_SHADOWS=0 disables)");
                }
                Some(LAMPS_RAW)
            } else if LAMP_LAST[idx].fetch_update(Relaxed, Relaxed, lamp_after_fresh).is_ok() {
                Some(LAMPS_FRESH)
            } else {
                Some(0)
            }
        }
        USER_LAMP_SEED => Some(seed),
        USER_LAMP_OPTIONS => Some(lamp_options()),
        _ => None,
    }
}