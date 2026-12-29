// Adapted from Kelvaroq-Resurrectum b29 (build 9, GPL-3.0-or-later).
// Returns "not loaded" for the sentinel no-model handle (0x0FFFFFFF) at title+0x4E68560
// instead of indexing 16 GB past the model table (title+0x4E68581 crash).

use std::sync::atomic::{AtomicU64};

const IMAGE: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";
const SWITCH: &str = "LARP_MODEL_NONE_GUARD";

const CHECK: usize = 0x4E6_8560;
const CHECK_BYTES: [u8; 38] = [
    0x56, 0x53, 0x48, 0x83, 0xEC, 0x28, 0x89, 0xC8, 0x89, 0xCE, 0x25, 0xFF, 0xFF, 0xFF, 0x0F, 0x3D,
    0xFF, 0xFF, 0xFF, 0x0F, 0x74, 0x4B, 0x48, 0x8B, 0x0D, 0x1B, 0x40, 0xD6, 0x05, 0x89, 0xC0, 0xB3,
    0x01, 0x66, 0x83, 0x3C, 0x81, 0xFF,
];
const FRAME: u8 = CHECK_BYTES[5];
const LEAVE: usize = 0x4E6_8593;
const LEAVE_BYTES: [u8; 9] = [0x89, 0xD8, 0x48, 0x83, 0xC4, FRAME, 0x5B, 0x5E, 0xC3];
const NONE: usize = 0x4E6_85C1;
const NONE_BYTES: [u8; 7] = [0xB8, 0xFF, 0xFF, 0xFF, 0xFF, 0xEB, 0xAE];

static ANSWERS: AtomicU64 = AtomicU64::new(0);

fn stub(answers: usize) -> Vec<u8> {
    let mut code = Vec::with_capacity(23);
    code.extend([0x48, 0xB8]);
    code.extend((answers as u64).to_le_bytes());
    code.extend([0xF0, 0x48, 0xFF, 0x00]); // lock inc qword ptr [rax]
    code.extend([0x31, 0xC0]);             // xor eax, eax (not loaded)
    code.extend([0x48, 0x83, 0xC4, FRAME + 8]); // drop call return + frame
    code.extend([0x5B, 0x5E, 0xC3]);       // pop rbx; pop rsi; ret
    code
}

fn same(base: usize, rva: usize, bytes: &[u8]) -> bool {
    unsafe { std::slice::from_raw_parts((base + rva) as *const u8, bytes.len()) == bytes }
}

pub fn install(blake3_hex: &str, base: usize) {
    if matches!(std::env::var(SWITCH).as_deref().map(str::trim), Ok("0" | "off" | "false" | "no")) {
        tracing::info!("model check guard: disabled ({SWITCH}=0)");
        return;
    }
    if !blake3_hex.eq_ignore_ascii_case(IMAGE) {
        tracing::debug!("model check guard: unsupported build");
        return;
    }
    if !(same(base, CHECK, &CHECK_BYTES) && same(base, LEAVE, &LEAVE_BYTES)) {
        tracing::warn!("model check guard: bytes at title+{CHECK:#x} did not match; skipped");
        return;
    }
    let code = stub(&ANSWERS as *const AtomicU64 as usize);
    match unsafe { larp_loader::call_stub(base + NONE, &NONE_BYTES, &code) } {
        Ok(()) => tracing::info!(
            "model check guard: active at title+{CHECK:#x} ({SWITCH}=0 disables)"
        ),
        Err(e) => tracing::warn!("model check guard: patch at title+{NONE:#x} failed: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn branch_offsets_and_stub_layout_match() {
        assert_eq!(CHECK + 22 + CHECK_BYTES[21] as usize, NONE);
        let back = (NONE + NONE_BYTES.len()) as isize + isize::from(NONE_BYTES[6] as i8);
        assert_eq!(back as usize, CHECK + 22);
        let code = stub(0x1122_3344_5566_7788);
        assert_eq!(code.len(), 23);
        assert_eq!(code[16..], [0x48, 0x83, 0xC4, 0x30, 0x5B, 0x5E, 0xC3]);
    }
}