// Adapted from PengVIn (shadows.rs::small_light_occlusion, GPL-3.0-or-later).
// Fixes inverted zero-flag checks (setne -> sete) in the mesh and box occlusion
// tests so tiny unblocked lights remain visible.

const IMAGE: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";
const SWITCH: &str = "LARP_SMALL_LIGHTS";

const MESH: usize = 0x022_7afd;
const BOX: usize = 0x022_90b3;

const MESH_OLD: [u8; 13] = [0xc4, 0xe2, 0x79, 0x17, 0xc0, 0x0f, 0x95, 0xc0, 0xe9, 0x67, 0xfd, 0xff, 0xff];
const MESH_NEW: [u8; 13] = [0xc4, 0xe2, 0x79, 0x17, 0xc0, 0x0f, 0x94, 0xc0, 0xe9, 0x67, 0xfd, 0xff, 0xff];

const BOX_OLD: [u8; 13] = [0xc4, 0xe2, 0x79, 0x17, 0xc0, 0x0f, 0x95, 0xc0, 0xe9, 0x79, 0xfd, 0xff, 0xff];
const BOX_NEW: [u8; 13] = [0xc4, 0xe2, 0x79, 0x17, 0xc0, 0x0f, 0x94, 0xc0, 0xe9, 0x79, 0xfd, 0xff, 0xff];

pub fn install(blake3_hex: &str, base: usize) {
    if matches!(std::env::var(SWITCH).as_deref().map(str::trim), Ok("0" | "off" | "false" | "no")) {
        tracing::info!("small light visibility: disabled ({SWITCH}=0)");
        return;
    }
    if !blake3_hex.eq_ignore_ascii_case(IMAGE) {
        tracing::debug!("small light visibility: unsupported build");
        return;
    }
    let mesh_ok = unsafe { larp_loader::patch(base + MESH, &MESH_OLD, &MESH_NEW) };
    let box_ok = unsafe { larp_loader::patch(base + BOX, &BOX_OLD, &BOX_NEW) };
    match (mesh_ok, box_ok) {
        (Ok(()), Ok(())) => tracing::info!(
            "small light visibility: mesh (+{MESH:#x}) and box (+{BOX:#x}) tests patched ({SWITCH}=0 disables)"
        ),
        (m, b) => tracing::warn!(
            mesh = ?m.err(),
            box_test = ?b.err(),
            "small light visibility: byte mismatch; skipped"
        ),
    }
}