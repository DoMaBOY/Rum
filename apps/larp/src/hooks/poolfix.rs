// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted from larp-more-better v0.9.0 (apps/larp/src/poolfix.rs & crates/larp-game/src/hooks.rs).
// Boot-time expansion of the title's 48-byte render record pool (R3),
// 32-byte GPU record pool[9] (R4), and R3 material slice (18 MiB -> 64 MiB).
//
// Env vars:
//   LARP_RECORD_POOL       = 1/on/auto (default: 40,000), 0/off, or integer (20,000..=40,000)
//   LARP_MATERIAL_POOL_MIB = on/auto (default: 64 MiB), 0/off, or integer MiB (18..=256)

use std::ffi::c_void;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

#[derive(Clone, Copy)]
struct FnSite {
    rva: usize,
    entry: &'static [u8],
    rip_relative: &'static [usize],
}

#[derive(Clone, Copy)]
struct RecordPools {
    gpu_slabs_init: FnSite,
    r3_slab_size: usize,
    r4_slab_size: usize,
    frameheap_layout_init: FnSite,
    record48_count_offset: usize,
    material_kib_offset: usize,
    r3_frame_kib_offset: usize,
    r3_slice_base: usize,
    r3_slice_capacity: usize,
    gpu_heap_base: usize,
    gpupool_count_lookup: FnSite,
    record32_pool_index: u32,
}

const TABLE: RecordPools = RecordPools {
    // FUN_145c5ff00: push r15, r14, rsi, rdi, rbx; sub rsp, 40h
    gpu_slabs_init: FnSite {
        rva: 0x5C5_FF00,
        entry: &[0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x40],
        rip_relative: &[],
    },
    r3_slab_size: 0xA94_3918,
    r4_slab_size: 0xA94_3920,
    // FUN_140cc8170: push r15, r14, r13, r12, rsi, rdi, rbp, rbx
    frameheap_layout_init: FnSite {
        rva: 0x0CC_8170,
        entry: &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53],
        rip_relative: &[],
    },
    record48_count_offset: 0x18,
    material_kib_offset: 0x1C,
    r3_frame_kib_offset: 0x10,
    r3_slice_base: 0x77A_EB08,
    r3_slice_capacity: 0x77A_EB18,
    gpu_heap_base: 0x75D_F140,
    // FUN_1450cef10: mov rax, [rip + 0x5AEFFD9]
    gpupool_count_lookup: FnSite {
        rva: 0x50C_EF10,
        entry: &[0x48, 0x8B, 0x05, 0xD9, 0xFF, 0xAE, 0x05],
        rip_relative: &[3],
    },
    record32_pool_index: 9,
};

const R3_EXTRA_BYTES: u64 = 4 * 1024 * 1024;
const R4_EXTRA_BYTES: u64 = 4 * 1024 * 1024;
const SLAB_HEADROOM_BYTES: u64 = 1024 * 1024;

const KIB: u64 = 1024;
const MIB: u64 = 1024 * KIB;
const STOCK_MATERIAL_MIB: u64 = 18;
const DEFAULT_MATERIAL_MIB: u64 = 64;
const MAX_MATERIAL_MIB: u64 = 256;
const SLICE_ALIGNMENT: u64 = 128;
const SLAB_PAGE_BYTES: u64 = 64 * KIB;

const RECORD48_STRIDE: u64 = 48;
const RECORD32_STRIDE: u64 = 32;
const MIN_RECORD_COUNT: u32 = 20_000;
const DEFAULT_RECORD_COUNT: u32 = 40_000;
const MAX_RECORD_COUNT: u32 = 40_000;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> *mut c_void;
    fn ReadProcessMemory(
        process: *mut c_void,
        src: *const c_void,
        dst: *mut c_void,
        len: usize,
        copied: *mut usize,
    ) -> i32;
}

fn read_bytes(address: usize, bytes: &mut [u8]) -> bool {
    if address == 0 || address.checked_add(bytes.len()).is_none() {
        return false;
    }
    let mut copied = 0usize;
    let ok = unsafe {
        ReadProcessMemory(
            GetCurrentProcess(),
            address as *const c_void,
            bytes.as_mut_ptr().cast(),
            bytes.len(),
            &mut copied,
        )
    };
    ok != 0 && copied == bytes.len()
}

fn verify_entries(base: usize, sites: &[(&str, FnSite)]) -> bool {
    for &(name, site) in sites {
        let Some(addr) = base.checked_add(site.rva) else {
            return false;
        };
        let mut got = vec![0u8; site.entry.len()];
        if !read_bytes(addr, &mut got) || got.as_slice() != site.entry {
            tracing::warn!(
                "poolfix: title+{:#x} ({name}) bytes do not match this build; skipping",
                site.rva
            );
            return false;
        }
    }
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PoolConfig {
    Default,
    Explicit(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MaterialBudget {
    bytes: u64,
}

impl MaterialBudget {
    const DEFAULT: Self = Self::from_mib(DEFAULT_MATERIAL_MIB);

    const fn from_mib(mib: u64) -> Self {
        let clamped = if mib < STOCK_MATERIAL_MIB {
            STOCK_MATERIAL_MIB
        } else if mib > MAX_MATERIAL_MIB {
            MAX_MATERIAL_MIB
        } else {
            mib
        };
        Self { bytes: clamped * MIB }
    }

    const fn reservation(self) -> u64 {
        match self.bytes - STOCK_MATERIAL_MIB * MIB {
            0 => 0,
            growth => growth + SLAB_PAGE_BYTES,
        }
    }

    const fn kib(self) -> u32 {
        (self.bytes / KIB) as u32
    }
}

struct At {
    rp: RecordPools,
    base: usize,
    records: Option<PoolConfig>,
    material: Option<MaterialBudget>,
}

static AT: OnceLock<At> = OnceLock::new();
static RECORDS_GROWN: AtomicBool = AtomicBool::new(false);
static MATERIAL_GROWN: AtomicBool = AtomicBool::new(false);
static LOGGED_RECORD32: AtomicBool = AtomicBool::new(false);

static ORIG_GPU_SLABS_INIT: AtomicUsize = AtomicUsize::new(0);
static ORIG_FRAMEHEAP_LAYOUT_INIT: AtomicUsize = AtomicUsize::new(0);
static ORIG_GPUPOOL_COUNT_LOOKUP: AtomicUsize = AtomicUsize::new(0);

fn parse_config(value: Option<&str>) -> Result<Option<PoolConfig>, String> {
    let Some(raw) = value else {
        return Ok(Some(PoolConfig::Default));
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(Some(PoolConfig::Default));
    }
    match trimmed.to_ascii_lowercase().as_str() {
        "0" | "off" | "false" | "no" => Ok(None),
        "1" | "on" | "true" | "auto" | "yes" => Ok(Some(PoolConfig::Default)),
        _ => match trimmed.parse::<u32>() {
            Ok(0) => Ok(None),
            Ok(n) => Ok(Some(PoolConfig::Explicit(
                n.clamp(MIN_RECORD_COUNT, MAX_RECORD_COUNT),
            ))),
            Err(_) => Err(format!("invalid LARP_RECORD_POOL={raw:?}")),
        },
    }
}

fn parse_material_budget(value: Option<&str>) -> Result<Option<MaterialBudget>, String> {
    let trimmed = value.unwrap_or_default().trim();
    match trimmed.to_ascii_lowercase().as_str() {
        "" | "on" | "true" | "auto" | "yes" => Ok(Some(MaterialBudget::DEFAULT)),
        "0" | "off" | "false" | "no" => Ok(None),
        _ => trimmed
            .parse::<u64>()
            .map(|mib| Some(MaterialBudget::from_mib(mib)))
            .map_err(|_| format!("invalid LARP_MATERIAL_POOL_MIB={trimmed:?}")),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SlabGrowth {
    records: bool,
    material_bytes: u64,
}

impl SlabGrowth {
    fn attempts(records: bool, material: Option<MaterialBudget>) -> impl Iterator<Item = Self> {
        let material_bytes = material.map_or(0, MaterialBudget::reservation);
        let stock = Self { records: false, material_bytes: 0 };
        let without_material = Self { records, material_bytes: 0 };
        [
            (material_bytes != 0).then_some(Self { records, material_bytes }),
            records.then_some(without_material),
            Some(stock),
        ]
        .into_iter()
        .flatten()
    }

    fn sizes(self, stock_r3: u64, stock_r4: u64) -> Option<(u64, u64)> {
        let (record_r3, record_r4) = if self.records {
            (R3_EXTRA_BYTES, R4_EXTRA_BYTES)
        } else {
            (0, 0)
        };
        Some((
            stock_r3.checked_add(record_r3)?.checked_add(self.material_bytes)?,
            stock_r4.checked_add(record_r4)?,
        ))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct R3Layout {
    material_start: u64,
    material_end: u64,
    records_start: u64,
    end: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct R3Slab {
    capacity: u64,
    heap_offset: u64,
    frame_kib: [u32; 2],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Slices {
    material_kib: u32,
    records: u32,
}

impl R3Slab {
    fn layout(self, material_kib: u32, records: u32) -> Option<R3Layout> {
        let frame_bytes = |kib: u32| u32::try_from(u64::from(kib) * KIB).ok().map(u64::from);
        let material_bytes = i32::try_from(u64::from(material_kib) * KIB).ok()? as u64;
        let material_start = frame_bytes(self.frame_kib[0])? + 2 * frame_bytes(self.frame_kib[1])?;
        let material_end = material_start + material_bytes;
        let records_start =
            (self.heap_offset + material_end).next_multiple_of(RECORD48_STRIDE) - self.heap_offset;
        let record_bytes = u64::from(records) * RECORD48_STRIDE;
        let end = if records == 0 {
            material_end
        } else {
            (records_start + record_bytes).next_multiple_of(SLICE_ALIGNMENT)
        };
        Some(R3Layout { material_start, material_end, records_start, end })
    }

    fn fits(self, material_kib: u32, records: u32) -> bool {
        self.layout(material_kib, records)
            .is_some_and(|layout| layout.end <= self.capacity)
    }

    fn plan(self, stock: Slices, wanted: Slices) -> Slices {
        let records = if self.fits(stock.material_kib, wanted.records) {
            wanted.records
        } else {
            stock.records
        };
        let spare = self
            .layout(stock.material_kib, records)
            .and_then(|layout| self.capacity.checked_sub(layout.end))
            .map_or(0, |bytes| bytes / KIB);
        let wanted_kib = wanted.material_kib.max(stock.material_kib);
        let growth = u64::from(wanted_kib - stock.material_kib).min(spare) as u32;
        let grown = stock.material_kib + growth;
        let material_kib = [grown, grown.saturating_sub(1)]
            .into_iter()
            .find(|&kib| kib > stock.material_kib && self.fits(kib, records));
        Slices {
            material_kib: material_kib.unwrap_or(stock.material_kib),
            records,
        }
    }
}

fn bounded_target(stock: u32, desired: u32, stride: u64, extra_slab_bytes: u64) -> u32 {
    if stock == 0 {
        return 0;
    }
    let usable = extra_slab_bytes.saturating_sub(SLAB_HEADROOM_BYTES);
    let max_delta = (usable / stride).min(u64::from(u32::MAX)) as u32;
    let budget_cap = stock.saturating_add(max_delta).min(MAX_RECORD_COUNT);
    desired.min(budget_cap).max(stock)
}

fn record48_target_count(stock: u32, cfg: PoolConfig) -> u32 {
    let desired = match cfg {
        PoolConfig::Default => DEFAULT_RECORD_COUNT,
        PoolConfig::Explicit(n) => n,
    };
    bounded_target(stock, desired, RECORD48_STRIDE, R3_EXTRA_BYTES)
}

fn record32_target_count(stock: u32, cfg: PoolConfig) -> u32 {
    let desired = match cfg {
        PoolConfig::Default => DEFAULT_RECORD_COUNT.max(stock.saturating_mul(2)),
        PoolConfig::Explicit(n) => n,
    };
    bounded_target(stock, desired, RECORD32_STRIDE, R4_EXTRA_BYTES)
}

extern "system" fn hook_gpu_slabs_init() -> u64 {
    let orig: extern "system" fn() -> u64 =
        unsafe { std::mem::transmute(ORIG_GPU_SLABS_INIT.load(Ordering::Acquire)) };
    let Some(t) = AT.get() else { return orig() };

    let r3_ptr = (t.base + t.rp.r3_slab_size) as *mut u64;
    let r4_ptr = (t.base + t.rp.r4_slab_size) as *mut u64;
    let (old_r3, old_r4) = unsafe { (r3_ptr.read_unaligned(), r4_ptr.read_unaligned()) };
    if old_r3 == 0 || old_r4 == 0 {
        return orig();
    }

    RECORDS_GROWN.store(false, Ordering::Release);
    MATERIAL_GROWN.store(false, Ordering::Release);

    let mut ret = 0;
    for growth in SlabGrowth::attempts(t.records.is_some(), t.material) {
        let Some((new_r3, new_r4)) = growth.sizes(old_r3, old_r4) else {
            continue;
        };
        unsafe {
            r3_ptr.write_unaligned(new_r3);
            r4_ptr.write_unaligned(new_r4);
        }
        ret = orig();
        if (ret as u8) != 0 {
            RECORDS_GROWN.store(growth.records, Ordering::Release);
            MATERIAL_GROWN.store(growth.material_bytes != 0, Ordering::Release);
            tracing::info!(
                "poolfix: GPU slabs R3 {} -> {} MiB ({} MiB materials), R4 {} -> {} MiB",
                old_r3 >> 20,
                new_r3 >> 20,
                growth.material_bytes >> 20,
                old_r4 >> 20,
                new_r4 >> 20
            );
            return ret;
        }
        tracing::warn!(?growth, "poolfix: R3/R4 slab allocation failed; trying smaller fallback");
    }
    ret
}

unsafe fn r3_slab(t: &At, cfg_ptr: usize) -> R3Slab {
    unsafe {
        let global = |rva: usize| ((t.base + rva) as *const u64).read_unaligned();
        R3Slab {
            capacity: global(t.rp.r3_slice_capacity),
            heap_offset: global(t.rp.r3_slice_base).wrapping_sub(global(t.rp.gpu_heap_base)),
            frame_kib: ((cfg_ptr + t.rp.r3_frame_kib_offset) as *const [u32; 2]).read_unaligned(),
        }
    }
}

unsafe fn deepen_slices(t: &At, cfg_ptr: usize) {
    let records_ptr = (cfg_ptr + t.rp.record48_count_offset) as *mut u32;
    let material_ptr = (cfg_ptr + t.rp.material_kib_offset) as *mut u32;
    let (slab, stock) = unsafe {
        let stock = Slices {
            material_kib: material_ptr.read_unaligned(),
            records: records_ptr.read_unaligned(),
        };
        (r3_slab(t, cfg_ptr), stock)
    };
    let records = t.records.filter(|_| RECORDS_GROWN.load(Ordering::Acquire));
    let material = t
        .material
        .filter(|_| MATERIAL_GROWN.load(Ordering::Acquire) && stock.material_kib != 0);
    let wanted = Slices {
        material_kib: material.map_or(stock.material_kib, MaterialBudget::kib),
        records: records.map_or(stock.records, |cfg| record48_target_count(stock.records, cfg)),
    };
    let planned = slab.plan(stock, wanted);
    unsafe {
        records_ptr.write_unaligned(planned.records);
        material_ptr.write_unaligned(planned.material_kib);
    }
    if planned.records < wanted.records || planned.material_kib < wanted.material_kib {
        tracing::warn!(?slab, ?wanted, ?planned, "poolfix: R3 lacked room for full requested slices");
    }
    tracing::info!(
        "poolfix: R3 material slice {} -> {} KiB, 48-byte render record pool {} -> {}",
        stock.material_kib,
        planned.material_kib,
        stock.records,
        planned.records
    );
}

extern "system" fn hook_frameheap_layout_init(cfg_ptr: usize, r4_bytes: usize, param_3: i32) {
    let orig: extern "system" fn(usize, usize, i32) =
        unsafe { std::mem::transmute(ORIG_FRAMEHEAP_LAYOUT_INIT.load(Ordering::Acquire)) };
    if let Some(t) = AT.get() {
        let grown = RECORDS_GROWN.load(Ordering::Acquire) || MATERIAL_GROWN.load(Ordering::Acquire);
        if grown && cfg_ptr != 0 {
            unsafe { deepen_slices(t, cfg_ptr) };
        }
    }
    orig(cfg_ptr, r4_bytes, param_3);
}

extern "system" fn hook_gpupool_count_lookup(pool_idx: u32) -> u32 {
    let orig: extern "system" fn(u32) -> u32 =
        unsafe { std::mem::transmute(ORIG_GPUPOOL_COUNT_LOOKUP.load(Ordering::Acquire)) };
    let stock = orig(pool_idx);
    let Some(t) = AT.get() else { return stock };

    if pool_idx == t.rp.record32_pool_index
        && RECORDS_GROWN.load(Ordering::Acquire)
        && let Some(cfg) = t.records
    {
        let grown = record32_target_count(stock, cfg);
        if grown > stock && !LOGGED_RECORD32.swap(true, Ordering::AcqRel) {
            let extra_kib = (u64::from(grown - stock) * RECORD32_STRIDE) >> 10;
            tracing::info!(
                "poolfix: 32-byte GPU record pool[{pool_idx}] {stock} -> {grown} (+{extra_kib} KiB in R4)"
            );
        }
        return grown;
    }
    stock
}

unsafe fn restore_code_bytes(target: usize, orig: &[u8]) {
    let mut current = vec![0u8; orig.len()];
    if read_bytes(target, &mut current) && current.as_slice() != orig {
        if let Err(e) = unsafe { larp_loader::patch(target, &current, orig) } {
            tracing::error!("poolfix: rollback at {target:#x} failed: {e}");
        }
    }
}

pub fn install(blake3_hex: &str, base: usize) {
    if !blake3_hex.eq_ignore_ascii_case(BUILD) {
        tracing::debug!("poolfix: unsupported build");
        return;
    }

    let records = match parse_config(std::env::var("LARP_RECORD_POOL").ok().as_deref()) {
        Ok(c) => c,
        Err(why) => {
            tracing::warn!("poolfix: {why}; using default 40,000 record expansion");
            Some(PoolConfig::Default)
        }
    };
    let material = match parse_material_budget(std::env::var("LARP_MATERIAL_POOL_MIB").ok().as_deref()) {
        Ok(m) => m,
        Err(why) => {
            tracing::warn!("poolfix: {why}; using default 64 MiB material slice");
            Some(MaterialBudget::DEFAULT)
        }
    };
    if records.is_none() && material.is_none() {
        tracing::info!("poolfix: disabled (LARP_RECORD_POOL=0 and LARP_MATERIAL_POOL_MIB=0)");
        return;
    }

    let rp = TABLE;
    let sites = [
        ("gpu_slabs_init", rp.gpu_slabs_init),
        ("frameheap_layout_init", rp.frameheap_layout_init),
        ("gpupool_count_lookup", rp.gpupool_count_lookup),
    ];
    if !verify_entries(base, &sites) {
        return;
    }

    let detours: [(&str, FnSite, usize, &AtomicUsize); 3] = [
        (
            "gpu_slabs_init",
            rp.gpu_slabs_init,
            hook_gpu_slabs_init as *const () as usize,
            &ORIG_GPU_SLABS_INIT,
        ),
        (
            "frameheap_layout_init",
            rp.frameheap_layout_init,
            hook_frameheap_layout_init as *const () as usize,
            &ORIG_FRAMEHEAP_LAYOUT_INIT,
        ),
        (
            "gpupool_count_lookup",
            rp.gpupool_count_lookup,
            hook_gpupool_count_lookup as *const () as usize,
            &ORIG_GPUPOOL_COUNT_LOOKUP,
        ),
    ];

    let mut placed: Vec<(usize, &'static [u8], &AtomicUsize)> = Vec::with_capacity(3);
    for (name, site, hook, orig) in detours {
        let addr = base + site.rva;
        if let Err(e) = unsafe { larp_loader::detour(addr, site.entry, site.rip_relative, hook, orig) } {
            for (p_addr, p_orig, p_tramp) in placed.into_iter().rev() {
                unsafe { restore_code_bytes(p_addr, p_orig) };
                p_tramp.store(0, Ordering::Release);
            }
            tracing::warn!("poolfix: {name} at title+{:#x} failed: {e}; rolled back all hooks", site.rva);
            return;
        }
        placed.push((addr, site.entry, orig));
    }

    let _ = AT.set(At { rp, base, records, material });
    tracing::info!(
        "poolfix: installed (3/3 hooks; LARP_RECORD_POOL={records:?}, LARP_MATERIAL_POOL_MIB={material:?})"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_parsing_and_clamping() {
        assert_eq!(parse_config(None), Ok(Some(PoolConfig::Default)));
        assert_eq!(parse_config(Some("0")), Ok(None));
        assert_eq!(parse_config(Some("32000")), Ok(Some(PoolConfig::Explicit(32_000))));
        assert_eq!(parse_config(Some("99999")), Ok(Some(PoolConfig::Explicit(MAX_RECORD_COUNT))));
        assert_eq!(parse_material_budget(None), Ok(Some(MaterialBudget::DEFAULT)));
        assert_eq!(parse_material_budget(Some("off")), Ok(None));
        assert_eq!(parse_material_budget(Some("128")).unwrap().unwrap().kib(), 128 * 1024);
    }

    #[test]
    fn slab_growth_fallbacks_end_with_stock() {
        let list: Vec<_> = SlabGrowth::attempts(true, Some(MaterialBudget::DEFAULT)).collect();
        assert_eq!(list.len(), 3);
        assert!(list[0].records && list[0].material_bytes > 0);
        assert!(list[1].records && list[1].material_bytes == 0);
        assert!(!list[2].records && list[2].material_bytes == 0);
    }

    #[test]
    fn r3_plan_grows_material_and_records_when_room_exists() {
        let slab = R3Slab {
            capacity: 120 * MIB,
            heap_offset: 0x10_0000,
            frame_kib: [4096, 2048],
        };
        let stock = Slices { material_kib: 18 * 1024, records: 20_000 };
        let wanted = Slices { material_kib: 64 * 1024, records: 40_000 };
        let planned = slab.plan(stock, wanted);
        assert_eq!(planned, wanted);
    }
}