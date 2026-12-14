# PRISM Crystal Glass Desktop v1.0.0

**Release Date:** 2026-12-14  
**Release Type:** Stable `v1.0.0` (Initial Public Release)  
**Target Platform:** Windows 10 x64 (Version 1903+) & Windows 11 x64 (`x86_64`)  

PRISM combines a lightweight Direct3D 11 live wallpaper engine with Windows GSMTC media controls, independent Crystal Glass OSD flyouts, always-on-desktop glass widgets, and fullscreen/game automation rules—written 100% in native Rust with zero Chromium, Electron, or WebView2 runtime dependencies.

---

## What's New in `v1.0.0`

- **Live Wallpaper Engine:** Hardware-accelerated video playback (`MP4`, `M4V`, `MOV`, `MKV`, `WEBM`, `AVI`, `WMV`), animated `GIF`, and `WIC` static images (`PNG`, `JPG`, `JPEG`, `BMP`, `WEBP`), with per-monitor/duplicate/span display layouts, FPS limiter (`Native`, `24`, `30`, `60`), speed slider (`0.25x`–`2.0x`), real-time color adjustments, and timed playlists.
- **Media Center & Floating Glass Flyouts:** Windows GSMTC session sync (album art, progress bar, shuffle, repeat, session switching, Up Next) plus independent **Media**, **Up Next**, **Lock Keys**, **Volume**, **Brightness**, and **Wallpaper** flyouts supporting custom auto-hide duration and **Always-on-Top**.
- **Desktop Widgets & Compact Taskbar Bar:** Draggable/resizable **Clock (12h/24h)**, **Media Player**, **Wallpaper Controller**, and **System Status** widgets alongside a floating taskbar media bar (no Explorer injection).
- **Resource & Automation Governor:** Automatic pause on fullscreen apps, user-defined game rules, Windows Battery Saver pause, and Windows Light/Dark theme sync (`22.53 MB` working set / `~0%` CPU idle measured on Windows 10 Intel Core i5-4570T / HD 4600).
- **Security & Packaging:** Per-user SID SDDL Named Pipe IPC ACLs, atomic config writes with `.bak` recovery, standalone `PRISM-1.0.0-Setup.exe` (zero admin rights), and portable ZIP mode.

---

## Supported Platforms & Known Limitations

- **Supported:** Windows 10 x64 (`1903+`) and Windows 11 x64 (`x86_64`).
- **Known Limitations:**
  - Release executables are **unsigned** (`asInvoker` manifest). Always verify SHA-256 hashes below before launching.
  - Benchmarked and verified live in a single-monitor 1080p Windows 10 session (Intel i5-4570T / HD 4600); multi-monitor hot-plug and Windows 11 24H2 hardware runs are tracked for post-1.0 verification.

---

## Downloadable Release Assets & SHA-256 Checksums

| Asset | Purpose | Size | SHA-256 |
| --- | --- | --- | --- |
| `PRISM-1.0.0-Setup.exe` | Standalone per-user GUI/CLI installer & uninstaller | 4.48 MB | `68ae8fab28b07f893cd8770d9531a379d662fef3f2116212c47a218c8a88cf84` |
| `PRISM-1.0.0-windows-x64-portable.zip` | Portable ZIP with `portable.mode` + default configs | 1.45 MB | `11de090fd1b8a868d550538a8bbdea23ba2a743acc0981ca7618419e8332aa70` |
| `PRISM-1.0.0-windows-x64-installer.zip` | Scripted PowerShell installer bundle (`Install.ps1` / `Install.cmd`) | 1.45 MB | `cde64360b93667dc540ad654ad0a78cd1ac6bc82c21cc80de096f8c7ba5c3579` |
| `PRISM.exe` | Standalone Control Center UI binary | 1.22 MB | `9c91444b2c2460ef508c17305f617ef37034927b3b7c0dabb49387e83ffdd8f4` |
| `SHA256SUMS.txt` | Signed-off SHA-256 manifest for all release binaries | 378 B | — |

Verify integrity in PowerShell:
```powershell
Get-FileHash .\PRISM-1.0.0-Setup.exe -Algorithm SHA256
```

## Documentation & Changelog

- Installation & SmartScreen notes: [`docs/installation.md`](installation.md)
- Full change list: [`CHANGELOG.md`](../CHANGELOG.md)
