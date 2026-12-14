# Developer Guide

This guide covers setting up a local Rust environment, navigating the PRISM workspace, running tests, and building release installers.

## 1. Prerequisites

- **Windows 10 (1903+) or Windows 11 (`x86_64`)**
- **Rust Toolchain:** Pinned to `1.100.1` via [`rust-toolchain.toml`](../rust-toolchain.toml). Install `rustup` from [rustup.rs](https://rustup.rs/) and Cargo will pick up the pinned channel automatically.
- **Native Windows Linker Toolchain (choose one):**
  - `x86_64-pc-windows-msvc`: Visual Studio Build Tools with *Desktop development with C++* + Windows 10/11 SDK
  - `x86_64-pc-windows-gnu`: MinGW-w64 (`gcc` / `ld`)
  - Both targets are configured for static CRT linking in [`.cargo/config.toml`](../.cargo/config.toml).

---

## 2. Workspace Architecture Overview

PRISM is organized into **12 library crates** and **4 binaries**:

### Applications (`apps/`)
- `apps/prism-ui` -> **`PRISM.exe`**: Frameless Direct2D/DirectWrite control panel window (`1180x760` default, `850x580` min) with custom titlebar, preview panel, and Named Pipe client.
- `apps/prism-runtime` -> **`PRISM_Runtime.exe`**: Resident background engine managing D3D11 WorkerW/Progman desktop wallpaper presentation, Media Foundation decoding, tray icon, global hotkeys, GSMTC media listener, floating flyouts, widgets, and automation governor.
- `apps/prism-media-worker` -> **`PRISM_Media.exe`**: Short-lived out-of-process worker for media metadata probing (`--probe`), WIC thumbnail generation, and optimization tasks.
- `apps/prism-setup` -> **`PRISM_Setup.exe`**: Standalone GUI/CLI installer and uninstaller embedding release binaries at compile time.

### Crates (`crates/`)
| Crate | Responsibility |
| --- | --- |
| `prism-core` | Domain models, settings sanitization, playlist rotation state machine, policy governor, glass presets, logging |
| `prism-config` | Path-traversal-safe config loading, atomic temp-file writes, `.bak` backups, corruption recovery |
| `prism-ipc` | Versioned JSON message framing over Windows Named Pipes with current-user SID SDDL ACL |
| `prism-monitor` | DXGI display enumeration, multi-monitor span/per-monitor math, Fill/Fit/Stretch/Center framing |
| `prism-renderer` | Direct3D 11 device creation (HW + WARP fallback), DXVA video processor checks, Direct2D/DirectWrite factories |
| `prism-wallpaper` | Desktop desktop-host attachment behind icons and D3D11 texture/video swapchain presentation |
| `prism-media` | WIC image/GIF decoding, Media Foundation hardware/software video frames, thumbnail generation |
| `prism-audio` | Windows GSMTC active session monitor, album art stream extraction, transport controls, WASAPI volume/device helpers |
| `prism-flyouts` | Independent glass OSD flyout windows (Media, Up Next, Lock Keys, Volume, Brightness, Wallpaper) |
| `prism-widgets` | Floating glass desktop widgets (Clock, Media, Wallpaper, System Status) + compact taskbar bar |
| `prism-automation` | Fullscreen window detection, process/game rule matching, battery saver, Windows light/dark theme detection |
| `prism-system` | Low-level Win32 helpers: tray notifications, global hotkeys, memory/CPU telemetry, icon resources |

---

## 3. Running & Testing Locally

```powershell
# Check formatting
cargo fmt --all -- --check

# Run all workspace unit & integration tests
cargo test --workspace

# Run Clippy static analysis
cargo clippy --workspace --all-targets

# Launch the UI (auto-spawns PRISM_Runtime.exe if built side-by-side)
cargo build --workspace --exclude prism-setup
.\target\debug\PRISM.exe
```

> **Note on `prism-setup` build order:** `apps/prism-setup/src/main.rs` embeds `target\release\PRISM.exe`, `PRISM_Runtime.exe`, and `PRISM_Media.exe` via `include_bytes!`. Always build the workspace binaries first before building `prism-setup`:
> ```powershell
> cargo build --release --workspace --exclude prism-setup
> cargo build --release -p prism-setup
> ```

---

## 4. Packaging Releases

Run the automated release packager to create portable ZIPs, installer ZIPs, standalone `PRISM-1.0.0-Setup.exe`, and `SHA256SUMS.txt` under `dist\`:

```powershell
powershell -ExecutionPolicy Bypass -File .\tools\package-release.ps1
```

---

## 5. Debugging Tips

- **IPC & Runtime Logs:** Logs are stored in `%LOCALAPPDATA%\PRISM\logs` (or `.\data\logs` in portable mode).
- **Direct Launch of Runtime:** You can run `PRISM_Runtime.exe` directly from a terminal to observe startup timing, GPU adapter selection, and pipe events.
- **Named Pipe Security:** Pipe access uses a per-user SID SDDL descriptor so other local users cannot send commands to your session. Run UI and Runtime under the same Windows user account.
