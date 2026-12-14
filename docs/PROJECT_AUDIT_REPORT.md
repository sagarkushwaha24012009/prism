# PRISM Crystal Glass Desktop — Pre-Release Project Audit Report

**Audit Date:** 2026-12-14  
**Project Version:** `1.0.0`  
**Workspace Root:** `x:\prism`  

---

## 1. Purpose & Functional Scope

PRISM combines a hardware-accelerated live wallpaper engine with Windows Global System Media Transport Controls (GSMTC) flyouts, lock/volume/brightness overlays, floating desktop glass widgets, and fullscreen/game automation rules into one zero-Electron native Rust desktop suite.

### Audited Implemented Features
- **Control Center UI (`PRISM.exe`):** Frameless Direct2D/DirectWrite Crystal Clear Glass UI with 10 navigation pages (`Dashboard`, `Wallpapers`, `Playlists`, `Media`, `Flyouts`, `Widgets`, `Automation`, `Appearance`, `Performance`, `Settings`), live theme/glass preset switching, and custom titlebar controls.
- **Background Engine (`PRISM_Runtime.exe`):** Desktop wallpaper surface integration, tray menu controller, global hotkeys, GSMTC media monitor, audio/lock-key flyout host, desktop widget host, compact taskbar bar, and automation governor.
- **On-Demand Media Worker (`PRISM_Media.exe`):** Isolated probe and thumbnail helper (`--probe` verified at `214 ms` on `1920x1080` PNG).
- **Standalone Setup & Packaging (`PRISM_Setup.exe`, `packaging/`, `tools/package-release.ps1`):** Per-user install/uninstall flow without Administrator rights, portable ZIP with `portable.mode`, and SHA-256 checksums.

### Documented Limitations & Untested Hardware Paths
Per [`TESTING_AND_PERFORMANCE_REPORT.md`](TESTING_AND_PERFORMANCE_REPORT.md):
- Verified on **Windows 10 Pro (10.0.19045)**, **Intel Core i5-4570T**, **16 GB RAM**, **Intel HD Graphics 4600** (single display).
- Automated workspace tests (`16+1` tests across 8 crates) pass, and idle runtime metrics (`22.53 MB` working set, `0.0%` CPU idle delta, `1,356 ms` cold start to IPC ready) were directly measured.
- Multi-monitor physical hot-plug, Windows 11 24H2 hardware testing, S3 sleep/resume, and long-running Media Foundation video/audio decode stress tests were compiled and code-reviewed, but not exercised against multi-display hardware in this automated environment.
- Release binaries are **unsigned** (`asInvoker` manifest).

---

## 2. Technology Stack & Workspace Structure

- **Language:** 100% Rust (`rustc 1.100.1`, Edition 2021), zero Chromium/WebView2/Node.js.
- **Graphics / UI:** Direct3D 11 (`FL 11.1` + WARP fallback), DXGI, Direct2D, DirectWrite, DWM Acrylic/Mica.
- **Media & System:** Windows Imaging Component (WIC), Windows Media Foundation, WASAPI, GSMTC, Win32 Named Pipes.
- **Workspace Members (16 total):**
  - **4 Binaries (`apps/`):** `prism-ui`, `prism-runtime`, `prism-media-worker`, `prism-setup`
  - **12 Crates (`crates/`):** `prism-audio`, `prism-automation`, `prism-config`, `prism-core`, `prism-flyouts`, `prism-ipc`, `prism-media`, `prism-monitor`, `prism-renderer`, `prism-system`, `prism-wallpaper`, `prism-widgets`

---

## 3. Dependency & License Audit (Phase 6)

Inspected via `cargo metadata` against `Cargo.lock` (**27 external packages**, zero binary blobs from third-party FOSS repos):

- **Count by License:**
  - `MIT OR Apache-2.0`: 24 packages (`windows*`, `serde*`, `syn`, `quote`, `proc-macro2`, `itoa`)
  - `Unlicense OR MIT`: 1 package (`memchr v2.8.4`)
  - `(MIT OR Apache-2.0) AND Unicode-3.0`: 1 package (`unicode-ident v1.0.27`)
  - `MIT`: 1 package (`zmij v1.0.23`)
- **Risk Assessment:** Zero GPL, LGPL, AGPL, SSPL, or commercial SDK dependencies detected.
- **Open-Source License Options for Owner Approval:**
  1. **MIT License *(Approved & Active in `LICENSE` & `Cargo.toml`)*:** Maximally permissive, simple single-file notice, fully compatible with every dependency and common across Rust desktop tools.
  2. **Dual `MIT OR Apache-2.0`:** Idiomatic Rust ecosystem standard adding Apache 2.0's explicit patent grant while staying MIT-compatible.
  3. **Apache License 2.0:** Strong explicit patent grant & contribution terms; requires retaining `NOTICE`.
  4. **GPL-3.0:** Copyleft — guarantees downstream derivatives remain open source, though less permissive for third-party crate reuse.

---

## 4. Security & Hygiene Audit (Phase 11)

- **Secret & PII Scan:** Zero API keys, tokens, passwords, private keys, or personal user home directory strings (`C:\Users\...`) found in source or configuration templates.
- **Git & Ignore Hygiene:** `.gitignore` properly excludes `/target/`, `/dist/`, `/data/`, `*.log`, `*.tmp`, `*.bak`, and `*.corrupt.*.json`.
- **IPC Hardening:** Named Pipe server uses per-user SID SDDL ACL (`crates/prism-ipc`) preventing cross-user local command injection.
- **Path Safety:** Config manager (`crates/prism-config`) rejects path traversal and recovers automatically from corrupt JSON.
- **Release Tooling:** Repository has `git init` on `main` with `0` commits, `0` remotes, and no `gh` CLI installed locally; publication waits for explicit owner approval.
