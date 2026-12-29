// Adapted from Kelvaroq-Resurrectum b29 (GPL-3.0-or-later).
// Build 24: exact uint(3 * pixel) reflection hit-word index past f32's 2^24 limit
// (row 1456 at native 3840x2160 / 4K DLAA). Bit-exact no-op below 5,592,405.5 pixels.

use super::bitcode::{Bin, Cast, V, pred};
use super::lower::Lower;
use crate::gfx10::{Fields, Operand, Valu};
use crate::ir::{Inst, Program, Reg, Value};
use std::sync::OnceLock;

pub const SWITCH: &str = "LARP_HIT_WORDS_EXACT";
const THREE: u32 = 0x4040_0000; // 3.0f
const LAST: f32 = 5_592_405.5;  // 3 * 5_592_405 = 2^24 - 1
const LITERAL: u32 = 255;

pub fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var(SWITCH).ok().is_none_or(|v| v.trim() != "0"))
}

struct Registers([u64; 8]);
impl Registers {
    const NONE: Self = Self([0; 8]);
    fn add(&mut self, r: u32) {
        self.0[(r as usize & 511) / 64] |= 1 << (r & 63);
    }
    fn has(&self, r: u32) -> bool {
        (self.0[(r as usize & 511) / 64] >> (r & 63)) & 1 != 0
    }
    fn is_empty(&self) -> bool {
        self.0 == [0; 8]
    }
}

fn short_product(word: u32) -> bool {
    matches!(word >> 25, 7 | 8)
}

fn long_product(word: u32) -> bool {
    word >> 26 == 0x35 && matches!(word >> 16 & 0x3FF, 0x107 | 0x108)
}

pub fn in_code(code: &[u8]) -> bool {
    let words = || code.chunks_exact(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let (mut threes, mut products) = (Registers::NONE, Registers::NONE);
    let mut before = [0u32; 2];
    for word in words() {
        if word == THREE {
            let [second, first] = before;
            if short_product(first) && first & 0x1FF == LITERAL {
                products.add(256 + (first >> 17 & 0xFF));
            }
            if long_product(second) && (first & 0x1FF == LITERAL || first >> 9 & 0x1FF == LITERAL) {
                products.add(256 + (second & 0xFF));
            }
            if first & 0xFF80_FFFF == 0xBE80_03FF {
                threes.add(first >> 16 & 0x7F);
            }
            if first & 0xFE01_FFFF == 0x7E00_02FF {
                threes.add(256 + (first >> 17 & 0xFF));
            }
        }
        before = [before[1], word];
    }
    if !threes.is_empty() {
        let mut first = 0;
        for word in words() {
            if short_product(word) && (threes.has(word & 0x1FF) || threes.has(256 + (word >> 9 & 0xFF))) {
                products.add(256 + (word >> 17 & 0xFF));
            }
            if long_product(first) && (threes.has(word & 0x1FF) || threes.has(256 + (word >> 9 & 0xFF))) {
                products.add(256 + (first & 0xFF));
            }
            first = word;
        }
    }
    if products.is_empty() {
        return false;
    }
    let mut first = 0;
    words().any(|word| {
        let short = word & 0xFE01_FE00 == 0x7E00_0E00 && products.has(word & 0x1FF);
        let long = first >> 26 == 0x35 && first >> 16 & 0x3FF == 0x187 && products.has(word & 0x1FF);
        first = word;
        short || long
    })
}

fn plain(inst: &Inst) -> Option<&Valu> {
    match &inst.fields {
        Fields::Valu(v)
            if [v.neg, v.abs, v.omod] == [0; 3] && !v.clamp && v.sdwa.is_none() && v.dpp.is_none() =>
        {
            Some(v)
        }
        _ => None,
    }
}

fn made_by<'a>(program: &'a Program, inst: &Inst, operand: &Operand) -> Option<&'a Inst> {
    let value: Value = match *operand {
        Operand::Vector { reg, .. } => inst.read(Reg::V(reg))?,
        Operand::Scalar { code, .. } => inst.read(Reg::S(code))?,
        _ => return None,
    };
    program.blocks.iter().flat_map(|b| &b.insts).find(|i| i.writes.iter().any(|w| w.1 == value))
}

fn is_three(program: &Program, inst: &Inst, operand: &Operand) -> bool {
    if let Operand::Literal(bits) = *operand {
        return bits == THREE;
    }
    made_by(program, inst, operand).is_some_and(|m| match (m.name(), &m.fields) {
        ("s_mov_b32", Fields::Sop { src, .. }) => src[..] == [Operand::Literal(THREE)],
        ("v_mov_b32", _) => plain(m).is_some_and(|v| v.src[..] == [Operand::Literal(THREE)]),
        _ => false,
    })
}

/// Exact `3 * uint(pixel)` when `inst` is `v_cvt_u32_f32(3.0 * pixel)` and `pixel >= 5_592_405.5`.
pub(super) fn exact(l: &mut Lower<'_>, inst: &Inst, a: V, r: V) -> V {
    if inst.name() != "v_cvt_u32_f32" || l.src0.is_some() || !on() || !in_code(&l.x.native.code) {
        return r;
    }
    let Some(product) = plain(inst).and_then(|v| v.src.first()).and_then(|op| made_by(l.x.p, inst, op)) else {
        return r;
    };
    if !matches!(product.name(), "v_mul_f32" | "v_mul_legacy_f32") {
        return r;
    }
    let Some([x, y]) = plain(product).and_then(|v| <[Operand; 2]>::try_from(v.src.as_slice()).ok()) else {
        return r;
    };
    let other = match (is_three(l.x.p, product, &x), is_three(l.x.p, product, &y)) {
        (true, false) => 1,
        (false, true) => 0,
        _ => return r,
    };
    let Ok(pixel) = l.fsrc(product, other) else { return r };
    let c = l.cur;
    let m = &mut l.s.m;
    let last = m.f32(LAST.to_bits());
    let past = m.cmp(c, pred::OGE, pixel, last);
    let three_f = m.f32(THREE);
    let again = m.bin(c, Bin::Mul, three_f, pixel);
    let same = m.cmp(c, pred::OEQ, a, again);
    let past = m.bin(c, Bin::And, past, same);
    let whole = m.cast(c, Cast::FpToUi, pixel, l.s.t.i32);
    let three_i = m.i32(3);
    let place = m.bin(c, Bin::Mul, whole, three_i);
    m.select(c, past, place, r)
}