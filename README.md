<div align="center">

<img src="assets/branding/prism-logo.png" alt="PRISM Crystal Glass Desktop Logo" width="128" />

# PRISM — Crystal Glass Desktop

**Your Desktop. Reimagined in Crystal.**

Native Windows 10/11 live wallpaper engine, GSMTC media control center, customizable glass flyouts, and floating desktop widgets—written 100% in pure Rust with zero Electron, Chromium, or WebView2 overhead.

[![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%7C%2011%20x64-0078D4?style=flat-square&logo=windows)](#system-requirements)
[![Language](https://img.shields.io/badge/Rust-1.100.1-DEA584?style=flat-square&logo=rust)](rust-toolchain.toml)
[![Graphics](https://img.shields.io/badge/Graphics-Direct3D%2011%20%7C%20Direct2D-1F6FEB?style=flat-square)](#technology-stack)
[![Version](https://img.shields.io/badge/Release-v1.0.0-2EA043?style=flat-square)](#releases)
[![License](https://img.shields.io/badge/License-MIT-blue?style=flat-square)](LICENSE)

[Installation](#installation) · [Features](#features) · [Screenshots](#screenshots--demonstrations) · [Architecture](#architecture) · [Documentation](#documentation) · [Releases](#releases)

<br />

<img src="assets/branding/prism-banner.png" alt="PRISM Crystal Glass Desktop Hero Banner" width="100%" />

</div>

---

## Introduction & Why PRISM Exists

Desktop personalization tools often force a trade-off: install heavy WebView/Electron wrappers that consume hundreds of megabytes of RAM in the background, or juggle separate utilities for live wallpapers, media flyouts, lock-key OSDs, and desktop widgets.

**PRISM** unifies both worlds inside a lean, multi-process native Windows Rust architecture (`PRISM.exe`, `PRISM_Runtime.exe`, `PRISM_Media.exe`). Inspired cleanly by the lightweight multi-process philosophy of *Lite Wallpaper* and the native Windows media UX of *FluentFlyout*—built from scratch with zero copied source code—PRISM targets integrated GPUs such as Intel HD Graphics 4600 while keeping idle background CPU near zero.

---

## Features

### Live Wallpaper Engine
- **Multi-Format Playback:** Static images (`PNG`, `JPG`, `JPEG`, `BMP`, `WEBP` via WIC), animated `GIF`, and hardware-accelerated video (`MP4`, `M4V`, `MOV`, `MKV`, `WEBM`, `AVI`, `WMV` via Windows Media Foundation + DXVA).
- **Display Topologies:** `Per Monitor`, `Duplicate`, and `Span` layouts with `Fill`, `Fit`, `Stretch`, and `Center` framing.
- **GPU Visual Adjustments:** Real-time Brightness, Contrast, Saturation, Hue, and Sharpness controls plus instant reset.
- **Playback & Playlists:** Custom FPS limiter (`Native`, `24`, `30`, `60`), speed control (`0.25x`–`2.0x`), per-wallpaper mute/volume, favorites, search, category filters, and timed rotation playlists (`10s` to `24h`).

### Media Center & Crystal Glass Flyouts
- **Windows GSMTC Sync:** Album artwork, track progress bar, Play/Pause, Next/Previous, Shuffle, Repeat All/One, active session switcher (Spotify, browsers, VLC, WMP), and Up Next track previews.
- **Six Independent Flyouts:** **Media**, **Up Next**, **Lock Keys** (Caps / Num / Scroll Lock), **System Volume** (with active audio endpoint device), **Brightness**, and **Wallpaper Controls**.
- **Pro Personalization Included Free:** Custom auto-hide durations (`ms`), manual pin/persist, per-corner or pixel-exact custom coordinates, taskbar avoidance, and **Always-on-Top** pinning for the main window, flyouts, and widgets.

### Desktop Widgets, Compact Bar & Automation
- **Four Glass Widgets:** **Media Player**, **Wallpaper Controller**, **System Status** (CPU, RAM, GPU, Battery), and **Glass Clock** (`12h`/`24h`), supporting drag, resize, opacity sliders, position lock, and Always-on-Desktop / Always-on-Top modes.
- **Compact Taskbar Media Bar:** Floating compact controls aligned cleanly beside the Windows taskbar without modifying or injecting into Explorer (`explorer.exe`).
- **Automation & Power Governor:** Automatic fullscreen application pause, custom per-game executable pause rules, Windows Battery Saver pause, Windows Light/Dark theme sync, and four Crystal Glass presets (`Crystal`, `Frosted`, `Deep Glass`, `Ultra Clear`).

---

## Screenshots & Demonstrations

### Live Walkthroughs

| Control Center Walkthrough | Crystal Glass Flyouts Showcase |
| :---: | :---: |
| ![PRISM Control Center Walkthrough](assets/demonstrations/prism-walkthrough.gif) | ![PRISM Flyouts Showcase](assets/demonstrations/flyouts-showcase.gif) |

### Application & Flyout Previews

| Dashboard & Quick Controls | Live Wallpaper Library |
| :---: | :---: |
| ![PRISM Dashboard](assets/screenshots/dashboard.png) | ![PRISM Wallpapers](assets/screenshots/wallpapers.png) |

| Media Center & Active Sessions | Flyout Customization |
| :---: | :---: |
| ![PRISM Media Center](assets/screenshots/media-center.png) | ![PRISM Flyouts Settings](assets/screenshots/flyouts-settings.png) |

| Media & Volume Glass Flyouts | Live Desktop Widgets |
| :---: | :---: |
| ![PRISM Media Flyout](assets/screenshots/flyout-media.png)<br><br>![PRISM Volume Mixer Flyout](assets/screenshots/flyout-volume-mixer.png) | ![PRISM Desktop Widgets Live](assets/screenshots/desktop-widgets-live.png) |

| Widget Settings | Telemetry & Performance |
| :---: | :---: |
| ![PRISM Widgets Settings](assets/screenshots/widgets-settings.png) | ![PRISM Performance](assets/screenshots/performance.png) |

---

## System Requirements

| Component | Minimum | Recommended |
| --- | --- | --- |
| **OS** | Windows 10 x64 (Version 1903+) | Windows 11 x64 |
| **CPU / RAM** | x86_64 CPU, 4 GB RAM | Dual/Quad-core x86_64, 8+ GB RAM |
| **GPU** | Direct3D 11 / Direct2D capable (WARP software fallback supported) | DX11 Hardware + DXVA decoder (tested on Intel HD Graphics 4600+) |
| **Permissions** | Standard user account (no Administrator elevation required) | Standard user account |

---

## Installation

Choose the distribution package that fits your workflow from the latest release:

1. **Per-User Windows Installer (`PRISM-1.0.0-Setup.exe`)**
   - Installs cleanly into `%LOCALAPPDATA%\Programs\PRISM` without Administrator elevation.
   - Adds a Start Menu shortcut, optional Desktop shortcut, optional autostart toggle, and standard Windows **Apps & Features** uninstaller.
   - Preserves user configs in `%LOCALAPPDATA%\PRISM`.
2. **Portable Mode (`PRISM-1.0.0-windows-x64-portable.zip`)**
   - Extract anywhere and run `PRISM.exe`.
   - Includes a `portable.mode` marker so settings and logs remain isolated inside `.\data\` alongside the executable.
3. **Verify Integrity (Recommended):**
   ```powershell
   Get-FileHash .\PRISM-1.0.0-Setup.exe -Algorithm SHA256
   ```
   Compare the hash against `SHA256SUMS.txt`. See [`docs/installation.md`](docs/installation.md) for silent CLI flags and Windows SmartScreen verification notes.

---

## Technology Stack

- **Language:** Rust (`1.100.1`, Edition 2021) with zero non-system DLL dependencies
- **UI & Typography:** Win32 windowing, Direct2D, DirectWrite, DWM Acrylic / Mica
- **Wallpaper Graphics:** Direct3D 11, DXGI, HLSL / color-matrix passes, WARP fallback
- **Media & Audio:** Windows Media Foundation, Windows Imaging Component (WIC), WASAPI, Global System Media Transport Controls (GSMTC)
- **IPC & Persistence:** Versioned JSON over Windows Named Pipes (per-user SID SDDL ACL) + atomic JSON configuration with `.bak` recovery

---

## Architecture

PRISM isolates heavy graphics and background listeners from the configuration window so you can close `PRISM.exe` at any time without stopping live wallpapers, flyouts, or widgets.

```mermaid
flowchart LR
    UI["PRISM.exe (Direct2D Control Center UI)"] <-->|Named Pipe JSON IPC + User SID ACL| RT["PRISM_Runtime.exe (Background Engine)"]
    RT -->|On-Demand Subprocess| MW["PRISM_Media.exe (Probe & Thumbnails)"]
    RT --> WP["prism-wallpaper / D3D11 + Media Foundation"]
    RT --> FL["prism-flyouts / Glass OSD & Lock Keys"]
    RT --> WG["prism-widgets / Desktop Widgets & Compact Bar"]
    RT --> AU["prism-audio / GSMTC & WASAPI"]
    RT --> AM["prism-automation / Fullscreen & Power Rules"]
    UI --> CFG["prism-config (Atomic JSON + .bak)"]
    RT --> CFG
```

- Detailed crate breakdown and visual system specification: [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md)
- Building and contributor internals: [`docs/development.md`](docs/development.md)

---

## Usage & Configuration

1. Launch **`PRISM.exe`** to open the Control Center, which automatically ensures **`PRISM_Runtime.exe`** is active in the system tray.
2. Import images, GIFs, or videos in **Wallpapers** and click **Apply** (choose `Per Monitor`, `Duplicate`, or `Span`).
3. Customize **Media**, **Lock Keys**, **Volume**, **Brightness**, and **Wallpaper** overlays under **Flyouts**—set custom timeout durations in milliseconds or toggle **Always-on-Top**.
4. Enable floating desktop **Widgets** or the compact taskbar media bar under **Widgets**.
5. Close the Control Center window cleanly—wallpapers, flyouts, and tray controls continue running in `PRISM_Runtime.exe`.

All settings are stored in human-readable JSON files (`settings.json`, `wallpapers.json`, `playlists.json`, `widgets.json`, `automation.json`). See [`docs/configuration.md`](docs/configuration.md) for the complete schema reference.

---

## Performance & Compatibility

Measured on actual baseline target hardware (**Windows 10 Pro `10.0.19045`**, **Intel Core i5-4570T @ 2.90 GHz**, **16 GB DDR3**, **Intel HD Graphics 4600**):

| Metric | Measured Result |
| --- | --- |
| **`PRISM_Runtime.exe` Idle Working Set** | `22.53 MB` |
| **`PRISM_Runtime.exe` Idle CPU Usage (3s window)** | `0.0%` (`0s` CPU time delta when paused) |
| **`PRISM_Runtime.exe` Cold Start to IPC Ready** | `1,356 ms` (D3D11 FL 11.1 HW + DXVA + Direct2D + GSMTC) |
| **`PRISM_Media.exe --probe` (1080p PNG + thumbnail)** | `214 ms` |
| **Non-System DLL Dependencies** | `0` (`PRISM.exe`, `PRISM_Runtime.exe`, `PRISM_Media.exe`) |

Hardware fallbacks automatically cap FPS (`24`/`30`/`60`), disable blur via **Appearance -> Accessibility**, and fall back to Direct3D WARP if no hardware adapter is available. Full methodology and documented test scope (single-display session vs. untested multi-monitor hot-plug) are recorded in [`docs/TESTING_AND_PERFORMANCE_REPORT.md`](docs/TESTING_AND_PERFORMANCE_REPORT.md).

---

## Documentation

- [Installation Guide](docs/installation.md) — Installer, portable mode, SmartScreen verification, and uninstalling
- [Developer Guide](docs/development.md) — Workspace crate map, running locally, debugging Named Pipes & logs
- [Build & Packaging](docs/BUILD.md) — Rust build order and `package-release.ps1` instructions
- [Architecture Specification](docs/ARCHITECTURE.md) — Multi-process model, design tokens, and module design
- [Configuration Reference](docs/configuration.md) — Complete schema for `settings.json`, `widgets.json`, and `automation.json`
- [Troubleshooting](docs/troubleshooting.md) — Fixing display reconnection, media sessions, and runtime connection issues
- [FAQ](docs/faq.md) — Offline privacy, Explorer safety, and licensing answers
- [Testing & Performance Report](docs/TESTING_AND_PERFORMANCE_REPORT.md) — Verified test output and hardware benchmarks
- [Project Audit Report](docs/PROJECT_AUDIT_REPORT.md) — Pre-release crate license & security review

---

## Releases

Latest release: **`v1.0.0`** — see full release notes in [`docs/RELEASE_NOTES_v1.0.0.md`](docs/RELEASE_NOTES_v1.0.0.md) and version history in [`CHANGELOG.md`](CHANGELOG.md).

| Artifact | Type | SHA-256 |
| --- | --- | --- |
| `PRISM-1.0.0-Setup.exe` | Windows x64 Installer & Uninstaller | `68ae8fab28b07f893cd8770d9531a379d662fef3f2116212c47a218c8a88cf84` |
| `PRISM-1.0.0-windows-x64-portable.zip` | Portable ZIP (`portable.mode`) | `11de090fd1b8a868d550538a8bbdea23ba2a743acc0981ca7618419e8332aa70` |
| `PRISM-1.0.0-windows-x64-installer.zip` | PowerShell Installer Bundle | `cde64360b93667dc540ad654ad0a78cd1ac6bc82c21cc80de096f8c7ba5c3579` |
| `PRISM.exe` | Standalone Control Center Executable | `9c91444b2c2460ef508c17305f617ef37034927b3b7c0dabb49387e83ffdd8f4` |

---

## Roadmap & Contributing

- Planned improvements (`Shader / Procedural Wallpapers`, `WASAPI Visualizer`, `Localization`, `ARM64` support) live in [`ROADMAP.md`](ROADMAP.md).
- Contributions are welcome! Read [`CONTRIBUTING.md`](CONTRIBUTING.md) before opening a pull request, and observe our [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md).

---

## Third-Party Credits & License

- **Dependencies & Clean-Room Notices:** Audited across all 27 external Rust crates (`MIT`, `MIT OR Apache-2.0`, `Unlicense OR MIT`, Unicode-3.0) with zero GPL/AGPL code reused; see [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).
- **License:** Distributed under the [MIT License](LICENSE).

---

## Support & Security

- Need help? Check [`SUPPORT.md`](SUPPORT.md) or browse [`docs/troubleshooting.md`](docs/troubleshooting.md).
- Found a security vulnerability (for example, in Named Pipe ACLs or path sanitization)? Follow private disclosure instructions in [`SECURITY.md`](SECURITY.md).
