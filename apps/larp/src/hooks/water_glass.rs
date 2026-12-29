// Adapted from Kelvaroq-Resurrectum b29 / InternalEXE/coroq 9959c35a (GPL-3.0-or-later).
// Fixes windows, windscreens, and glass turning black when viewed from underwater.

const IMAGE: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";
const SWITCH: &str = "LARP_WATER_GLASS";

const TEST: usize = 0x20_5046;
/// `mov eax, esi; or eax, 0x20; cmp eax, 0x2B` (pass 0x0B or 0x2B: glass/mirror).
const BLACK_BEHIND: [u8; 8] = [0x89, 0xF0, 0x83, 0xC8, 0x20, 0x83, 0xF8, 0x2B];
/// `lea eax, [rsi - 0x0B]; and al, 0xDF; or al, dil` (keep scene copy on post-water pass).
const SCENE_BEHIND: [u8; 8] = [0x8D, 0x46, 0xF5, 0x24, 0xDF, 0x40, 0x08, 0xF8];
/// Surrounding byte guards for the pass register, flag register, and branch.
const AROUND: [(usize, &[u8]); 3] = [
    (0x20_4CC0, &[0x89, 0xD6]),
    (0x20_4CD8, &[0x44, 0x89, 0xCF, 0x44, 0x89, 0xC5]),
    (0x20_504E, &[0x0F, 0x84, 0xEA, 0x02, 0x00, 0x00, 0x89, 0xE9, 0x89, 0xFA, 0x41, 0x89, 0xD8]),
];

unsafe fn keep_the_scene(base: usize) -> Result<(), String> {
    let other = AROUND.iter().find(|(rva, bytes)| {
        unsafe { std::slice::from_raw_parts((base + rva) as *const u8, bytes.len()) != *bytes }
    });
    if let Some((rva, _)) = other {
        return Err(format!("title+{rva:#x} does not match expected bytes"));
    }
    unsafe { larp_loader::patch(base + TEST, &BLACK_BEHIND, &SCENE_BEHIND) }.map_err(|e| e.to_string())
}

pub fn install(blake3_hex: &str, base: usize) {
    const WITHOUT: &str = "windows seen from under water stay black";
    if matches!(std::env::var(SWITCH).as_deref().map(str::trim), Ok("0" | "off" | "false" | "no")) {
        tracing::info!("glass under water: title default ({SWITCH}=0): {WITHOUT}");
        return;
    }
    if !blake3_hex.eq_ignore_ascii_case(IMAGE) {
        tracing::debug!("glass under water: unsupported build: {WITHOUT}");
        return;
    }
    match unsafe { keep_the_scene(base) } {
        Ok(()) => tracing::info!("glass under water: scene kept behind glass at title+{TEST:#x} ({SWITCH}=0 disables)"),
        Err(why) => tracing::warn!("glass under water: {why}: {WITHOUT}"),
    }
}