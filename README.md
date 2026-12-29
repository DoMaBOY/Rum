# Rum

**[💬 Join Rum on Fluxer](https://fluxer.gg/UGJkMN0B)** · **[☕ Support on Ko-fi](https://ko-fi.com/domab)**

**Rum** is a standalone Windows x64 fork of **VODKA** and `larp`—an Xbox Series compatibility layer built for high frame rates, stable VRAM usage, and a streamlined PC experience. It pairs upstream runtime performance with a custom Vice City–themed launcher, synchronized in-game overlays, Discord Rich Presence, strict shader-pack integrity, isolated app storage, and a verified paired release pipeline.

> [!IMPORTANT]
> **Official Downloads Only**
> Download Rum exclusively from [**GitHub Releases (`DoMaBOY/Rum`)**](https://github.com/DoMaBOY/Rum/releases). Always verify `rum-win64.zip` against `SHA256SUMS.txt` from the same release before running it.

> [!NOTE]
> **No Game Files Included**
> This repository and its release archives contain **no** game files, game code, game assets, saves, caches, or proprietary SDK binaries. You must supply your own copy of the title.

## What Changed in Rum

### Shaders & Graphics Fixes
* **Verified Shader Pack Integrity (`SHADER_PACK_SHA256`)** — Synchronized the launcher's compiled shader fingerprint against the active `shader-replace/` pack and automated `bundled_shader_fingerprint` checks so `rum-launcher.exe`, `rum.exe`, and `shader-replace/` always match cleanly.
* **Automatic Retired Shader & Marker Cleanup** — Pruned retired shader files (such as `1d7b30217b395cd8.vertex.dxil` per `crates/larp-gpu/src/retired_shaders.rs`) and stripped stray dev/pack markers (`.vodka-build`, `.rum-build`, `.shader-pack-version`) so PC Health checks pass with zero warnings.
* **Clean Bundled Shader Auto-Detection** — Cleared stale manual `shaderReplace` path overrides so Rum automatically resolves and validates the bundled `shader-replace/` folder beside `rum.exe`.
* **Shader Readiness & Offline Prewarming** — Integrated shader readiness/status tracking in the launcher alongside **Full**, **Balanced**, and **Fast** offline shader preparation (`rum.exe prepare-shaders`).
* **Upscaling, Ray Tracing & Frame Generation** — Supports DLSS, FSR, and XeSS upscaling, DLSS Ray Reconstruction (with Raw Reflections option), and built-in **MFG-Unlocker** integration for native Streamline DLSS Frame Generation (2×–4×) + NVIDIA Reflex on RTX 20/30/40/50 GPUs.
* **Built-in Ultrawide, HDR & Visual Fixes** — Integrated `VI-Ultrawide` (16:9, 16:10, 21:9, 32:9, 3:2, 4:3), full HDR peak/black-level/HUD calibration, Rain fix, First-person camera (`F7`), and live post-processing toggles (Motion blur, Depth of field, Colour filter, Vignette, Aim/speed vignette, Dark screen edges, Heat haze).

### Rum App, UI & In-Game Overlay
* **Vice City Launcher Overhaul (`EMBER` / `VICE`)** — Custom 4-stop purple/pink gradient theme, seamless top tab bar, default startup on the **Rum** tab, upgraded dashboard, custom preset management, and a sidebar **Logs** shortcut.
* **Synced In-Game Overlays (`F9` / `F10`)** — Matched the Rum purple/pink palette across `launcher/src/theme.css` and `crates/larp-overlay/src/theme.rs`, restored `color-scheme: dark` for WCAG contrast compliance, and updated the frame-time hitch graph (`spike_color(&Theme::EMBER)`) so hitch spikes stay legible against the pink accent.
* **Discord Rich Presence** — Built-in Discord RPC with custom Application ID support, dual interactive buttons (**GET UR LAUNCHER** and **Support on Ko-fi**), and a circular Rum logo corner badge.
* **Isolated & Hardened Windows Build** — Rebranded binaries (`rum.exe`, `rum-launcher.exe`), isolated launcher storage in `%APPDATA%\app.domaboy.rum`, disabled automatic scanning for external VODKA/LarpCore installs, and restricted static DLL imports to `System32` (`/DEPENDENTLOADFLAG:0x800`) to prevent mod DLL conflicts.
* **Paired Release Verification & Updater** — Embedded matching `<12-hex>-<14-digits>` `RUM-BUILD-ID` stamps in both `rum.exe` and `rum-launcher.exe`, wired the built-in updater to `DoMaBOY/Rum` GitHub Releases, and enforced `SHA256SUMS.txt` verification.

### Controls, Mods & Saves
* **Full PC Controls** — Native mouse and keyboard support, DualSense haptics/triggers, custom aircraft flight bindings, and live `bindings.ini` reloading.
* **Mod & Save Management** — Profile-based native `.dll`/`.asi` and VISE mod management, plus one-click save folder switching and importing.

## Requirements

| Component | Requirement |
| --- | --- |
| **OS** | Windows 10 or 11 (64-bit) |
| **CPU** | x86-64-v3 with AVX2 |
| **GPU** | **NVIDIA RTX** (recommended/tested) or **AMD Radeon RX 6000+ / RDNA 2+** (experimental) |
| **VRAM** | 8 GB or more |
| **Graphics API** | Direct3D 12 with Shader Model 6.6, Enhanced Barriers, and Resource Binding Tier 3 (DXR required for hardware ray tracing) |
| **Runtime** | Microsoft Edge WebView2 Evergreen Runtime (for the GUI launcher; `rum.exe` CLI works without it) |

## Quick Start

1. Download **`rum-win64.zip`** and **`SHA256SUMS.txt`** from the latest [GitHub Release](https://github.com/DoMaBOY/Rum/releases).
2. Verify the archive hash in PowerShell:
   ```powershell
   Get-FileHash -Algorithm SHA256 .\rum-win64.zip
   ```
   Confirm it matches the digest in `SHA256SUMS.txt`.
3. Extract the **entire** archive (`rum.exe`, `rum-launcher.exe`, and `shader-replace/`) into a single writable folder outside your game directory.
4. Launch **`rum-launcher.exe`**:
   * Select your game folder under **Settings → Launcher → Folders**.
   * Leave the **Shader replace** override blank so Rum automatically validates the bundled `shader-replace/` folder beside `rum.exe`.
   * Let the launcher install recommended GPU runtimes (or manage them under **System → Runtimes**).
   * Pick your console quality profile, display resolution, and graphics preset, then click **Play**.

## In-Game Shortcuts

| Key | Action |
| --- | --- |
| **`F9`** | Cycle performance overlay (Compact → Full graph → Off) |
| **`F10`** | Open in-game Rum settings menu (Graphics, Display, Controls, Keybinds, DualSense) |
| **`F11`** | Dismiss or toggle performance alerts |
| **`F7`** | Toggle First-Person view (when enabled) |
| **`F8`** | Cycle vehicle camera auto-center (`Auto` / `Off` / `Original`) |
| **`F5` / `F6`** | Temporary on-foot controls / Lock or unlock cursor |
| **`[` / `]`** | Decrease / increase aim sensitivity |
| **`Alt + Enter`** | Toggle borderless fullscreen |

## Building & Packaging from Source

### Prerequisites
* **Rust** (version pinned in `rust-toolchain.toml`)
* **Visual Studio Build Tools** (Desktop development with C++ x64 + Windows SDK)
* **DirectX Shader Compiler (`dxc.exe`)**
* **Node.js** & **WebView2**

### Paired Build & Release Commands

Always build `rum.exe`, `rum-launcher.exe`, and `shader-replace/` together using the paired scripts so `RUM_BUILD_ID` (`<12-hex>-<14-digits>`) and `SHADER_PACK_SHA256` stay aligned:

```powershell
# Full paired build (syncs version manifests, runs tests, auto-syncs shader hash, stages clean shader-replace)
.\scripts\build-rum-pair.ps1 -Version 1.0.0

# Fast local rebuild + launch without running the full test suite
.\scripts\build-rum-pair.ps1 -SkipTests -Launch

# Package verified GitHub Release assets (rum-win64.zip + SHA256SUMS.txt)
.\scripts\package-rum-release.ps1
```

* **`build-rum-pair.ps1`** runs tests in `"dev"` mode, embeds a shared `RUM_BUILD_ID` into both binaries (with a valid hex non-Git fallback), automatically updates `SHADER_PACK_SHA256` if compiled shaders change, stages a clean `shader-replace/` pack, and prunes retired shader files listed in `crates/larp-gpu/src/retired_shaders.rs`.
* **`package-rum-release.ps1`** verifies matching `RUM-BUILD-ID` stamps in both executables, blocks stray dev markers (`.vodka-build`, `.rum-build`, `.shader-pack-version`), creates `rum-win64.zip` with forward-slash ZIP entries, and writes `SHA256SUMS.txt`.

## License & Credits

Rum is licensed under **GPL-3.0-or-later**. See [LICENSE](LICENSE) for full distribution terms and [CHANGELOG.md](CHANGELOG.md) for release history.

This project builds on the work of:

* **VODKA** (skuza & contributors) — Upstream fork, runtime performance architecture, and launcher foundation.
* **VIctory** (Marvisak & contributors) — Original Xbox Series compatibility layer.
* **XCL** (ivall & contributors) — Title behavior reference and fixes.
* **Darner** (TrustNo1 & contributors) — Mouse/keyboard bindings, input hooks, and post-processing toggles.
* **larp (CNF build)** (`roystonfernz21` & contributors) and **larpcity/larp** — Core compatibility layer and community fixes.
* **VI-Ultrawide** (outcome), **Universal MFG-Unlocker** (dashdogy), **GIMZZY**, **OceanDrive**, **dualsense-ps5-parity**, **DropItLikeItsHot**, **MiniXS**, **Boxon**, and all upstream community contributors.