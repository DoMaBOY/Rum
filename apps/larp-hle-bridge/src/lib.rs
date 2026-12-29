//! Narrow C ABI over VODKA's existing HLE registry.
//!
//! This deliberately reuses VODKA's real HLE function addresses rather than
//! generating C++ success stubs. The host engine remains responsible for PE
//! loading, import policy and process lifetime.

#![deny(unsafe_op_in_unsafe_fn)]

use std::ffi::{CStr, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::io::Read;

const ABI_VERSION: u32 = 3;

#[unsafe(no_mangle)]
pub extern "C" fn modengine_vodka_hle_abi_version() -> u32 {
    ABI_VERSION
}

#[unsafe(no_mangle)]
pub extern "C" fn modengine_vodka_hle_module_count() -> usize {
    catch_unwind(AssertUnwindSafe(|| larp_hle::registry().len())).unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn modengine_vodka_hle_export_count() -> usize {
    catch_unwind(AssertUnwindSafe(|| {
        larp_hle::registry().iter().map(|module| module.exports.len()).sum()
    }))
    .unwrap_or(0)
}

/// Resolves a VODKA HLE export by imported DLL and export spelling.
/// Ordinals are passed as `#<decimal>` (for example `#42`). Returns zero on
/// missing exports or invalid input. The returned address remains valid while
/// this DLL stays loaded.
///
/// # Safety
/// `dll` and `symbol` must each be valid NUL-terminated UTF-8 strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn modengine_vodka_hle_resolve(
    dll: *const c_char,
    symbol: *const c_char,
) -> usize {
    catch_unwind(AssertUnwindSafe(|| {
        if dll.is_null() || symbol.is_null() {
            return 0;
        }
        // SAFETY: required by this function's C ABI contract.
        let Ok(dll) = (unsafe { CStr::from_ptr(dll) }).to_str() else {
            return 0;
        };
        // SAFETY: required by this function's C ABI contract.
        let Ok(symbol) = (unsafe { CStr::from_ptr(symbol) }).to_str() else {
            return 0;
        };
        larp_hle::registry()
            .iter()
            .filter(|module| module.serves(dll))
            .flat_map(|module| module.exports.iter())
            .find(|export| export.name == symbol)
            .map_or(0, |export| export.address)
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn modengine_vodka_hle_set_main_image(image_base: usize) -> i32 {
    if image_base == 0 {
        return 0;
    }
    catch_unwind(AssertUnwindSafe(|| {
        larp_hle::runtime::set_main_image(image_base);
        1
    }))
    .unwrap_or(0)
}

/// Sets the original on-disk path associated with a mapped title image.
///
/// # Safety
/// `path_utf8` must be a valid NUL-terminated UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn modengine_vodka_hle_set_image_path(
    image_base: usize,
    path_utf8: *const c_char,
) -> i32 {
    if image_base == 0 || path_utf8.is_null() {
        return 0;
    }
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: required by this function's C ABI contract.
        let Ok(path) = (unsafe { CStr::from_ptr(path_utf8) }).to_str() else {
            return 0;
        };
        larp_hle::runtime::set_image_path(image_base, Path::new(path));
        1
    }))
    .unwrap_or(0)
}


/// Installs the selected title's manifest-derived context into VODKA's real HLE runtime.
/// `storage_path_utf8` is the host path used for this title's persistent local storage.
///
/// # Safety
/// Both pointers must be valid NUL-terminated UTF-8 strings for the duration of the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn modengine_vodka_hle_set_title_context(
    title_id: u32,
    store_id_utf8: *const c_char,
    storage_path_utf8: *const c_char,
    storage_bytes: u64,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if store_id_utf8.is_null() || storage_path_utf8.is_null() {
            return 0;
        }
        // SAFETY: required by this exported C ABI contract.
        let Ok(store_id) = (unsafe { CStr::from_ptr(store_id_utf8) }).to_str() else {
            return 0;
        };
        // SAFETY: required by this exported C ABI contract.
        let Ok(storage_path) = (unsafe { CStr::from_ptr(storage_path_utf8) }).to_str() else {
            return 0;
        };
        larp_hle::runtime::set_title(larp_hle::runtime::Title {
            id: title_id,
            store_id: store_id.to_owned(),
            storage: PathBuf::from(storage_path),
            storage_bytes,
        });
        1
    }))
    .unwrap_or(0)
}

/// Mounts the installed title folder and temporary directory as the guest's
/// fixed G: and T: drives, matching VODKA 0.9.2's installed-title runtime.
///
/// # Safety
/// Both pointers must be valid NUL-terminated UTF-8 strings for the duration of the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn modengine_vodka_hle_mount_title_drives(
    title_root_utf8: *const c_char,
    temp_root_utf8: *const c_char,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if title_root_utf8.is_null() || temp_root_utf8.is_null() {
            return 0;
        }
        // SAFETY: required by this exported C ABI contract.
        let Ok(title_root) = (unsafe { CStr::from_ptr(title_root_utf8) }).to_str() else {
            return 0;
        };
        // SAFETY: required by this exported C ABI contract.
        let Ok(temp_root) = (unsafe { CStr::from_ptr(temp_root_utf8) }).to_str() else {
            return 0;
        };
        larp_hle::modules::files::mount_at('G', Path::new(title_root));
        larp_hle::modules::files::mount_at('T', Path::new(temp_root));
        1
    }))
    .unwrap_or(0)
}


/// Resolves the title ID exactly as VODKA does: prefer MicrosoftGame.config,
/// then identify a known executable build by the BLAKE3 hash of the original
/// on-disk executable. The main image and its original path must be set first.
#[unsafe(no_mangle)]
pub extern "C" fn modengine_vodka_hle_resolve_title_id(manifest_title_id: u32) -> u32 {
    if manifest_title_id != 0 {
        return manifest_title_id;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let Some(base) = larp_hle::runtime::main_image() else {
            return 0;
        };
        let Some(path) = larp_hle::runtime::image_path(base) else {
            return 0;
        };
        let Ok(mut file) = std::fs::File::open(path) else {
            return 0;
        };
        let mut hasher = blake3::Hasher::new();
        let mut buffer = [0u8; 1024 * 1024];
        loop {
            let count = match file.read(&mut buffer) {
                Ok(0) => break,
                Ok(count) => count,
                Err(_) => return 0,
            };
            hasher.update(&buffer[..count]);
        }
        let digest = hasher.finalize().to_hex().to_string();
        larp_game::identify(&digest).map_or(0, |build| build.title_id)
    }))
    .unwrap_or(0)
}
