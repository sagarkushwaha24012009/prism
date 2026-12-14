# Changelog

All notable changes to **PRISM — Crystal Glass Desktop** are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.0.0] - 2026-12-14

### Added
- **Multi-process Native Rust Architecture (`apps/` + `crates/`):**
  - `PRISM.exe` (`prism-ui`): On-demand Direct2D + DirectWrite Crystal Clear Glass control center with custom frameless titlebar, DWM Acrylic/Mica support, keyboard navigation, and 10 full sections (Dashboard, Wallpapers, Playlists, Media, Flyouts, Widgets, Automation, Appearance, Performance, Settings).
  - `PRISM_Runtime.exe` (`prism-runtime`): Lightweight background daemon handling live wallpapers, tray icon menu, global hotkeys, automation rules, GSMTC media polling/events, floating flyouts, and desktop widgets.
  - `PRISM_Media.exe` (`prism-media-worker`): On-demand worker for media probing, thumbnail extraction, and optional optimization.
  - `PRISM_Setup.exe` (`prism-setup`): Self-contained Windows x64 GUI/CLI installer and uninstaller embedding release binaries without admin elevation required.
- **Direct3D 11 & Media Engine (`prism-wallpaper`, `prism-renderer`, `prism-media`, `prism-monitor`):**
  - Static images (PNG, JPG, JPEG, BMP, WEBP via WIC), animated GIFs, and video wallpapers (MP4, M4V, MOV, MKV, WEBM, AVI, WMV via Windows Media Foundation).
  - Real-time GPU color/image adjustments (brightness, contrast, saturation, hue, sharpness), FPS limiter (`Native`, `24`, `30`, `60`), speed control (`0.25x`–`2.0x`), per-monitor/duplicate/span display modes, and Fill/Fit/Stretch/Center framing.
  - Playlists with configurable timed rotation, shuffle, repeat, favorites, category filters, and search.
- **Media Center & Floating Glass Flyouts (`prism-audio`, `prism-flyouts`):**
  - Windows Global System Media Transport Controls (GSMTC) integration with album artwork, progress bar, multi-session switching, shuffle/repeat, and Up Next metadata.
  - 6 independent flyouts (Media, Up Next, Lock Keys for Caps/Num/Scroll Lock, System Volume & audio endpoint device info, Brightness, and Wallpaper quick controls) with custom display duration, configurable positioning across monitors, and optional Always-on-Top pin.
- **Desktop Widgets & Taskbar Controls (`prism-widgets`):**
  - Always-on-desktop glass widgets (Media Player, Wallpaper Controller, System Status for CPU/Memory/GPU/Battery, and 12h/24h Glass Clock) with drag, resize, opacity, lock position, and Always-on-Top support.
  - Floating compact taskbar media/wallpaper bar fallback without injecting into protected Explorer shell processes.
- **Automation & Resource Efficiency (`prism-automation`, `prism-config`, `prism-ipc`):**
  - Fullscreen application detection, game/app-specific pause rules, battery-saver mode, Windows light/dark theme synchronization, and scheduled playlists.
  - Versioned Windows Named Pipes JSON IPC restricted by user SID/SDDL permissions.
  - Atomic JSON configuration writes with automatic `.bak` backup and corruption recovery.
- **Open-Source Infrastructure & Documentation:**
  - Crystal Clear Glass brand identity (`assets/branding/`), verified live application screenshots (`assets/screenshots/`), and animated GIF walkthroughs (`assets/demonstrations/`).
  - Full CI/CD workflows (`.github/workflows/ci.yml`, `release.yml`), developer guides (`docs/`), community templates (`.github/`), dependency license audit, and SHA-256 release manifests (`tools/package-release.ps1`).
