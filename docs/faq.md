# Frequently Asked Questions (FAQ)

### Is PRISM completely free and open source?
Yes. PRISM includes all features locally—playlists, custom flyout durations, Always-on-Top pinning, multi-monitor layouts, desktop glass widgets, and automation rules—with zero paywalls, accounts, ads, or telemetry.

### Does PRISM use Electron, WebView2, or Chromium?
No. Every UI window, glass flyout, widget, and D3D11 wallpaper surface is written in Rust against native Windows APIs (Win32, Direct2D, DirectWrite, Direct3D 11, DXGI, Media Foundation, WIC, WASAPI, GSMTC). Resulting binaries are ~1.2–1.5 MB each with zero non-system DLL dependencies.

### Does PRISM modify Windows Explorer or system DLLs?
No. PRISM never injects DLLs into `explorer.exe` and never patches protected Windows shell files. Taskbar controls run as an optional floating compact bar aligned cleanly beside the taskbar, and wallpapers render through standard desktop window layering.

### Will PRISM slow down games or drain my laptop battery?
No. When a fullscreen application covers the desktop or Windows enters Battery Saver mode, PRISM pauses wallpaper frame presentation to avoid spending CPU/GPU cycles unnecessarily. Verified idle measurement on Windows 10 (Intel Core i5-4570T / HD Graphics 4600) shows ~22.5 MB working set and ~0% CPU when paused.

### How can PRISM run on low-end or older PCs?
PRISM is tested against an Intel Core i5-4570T + Intel HD Graphics 4600 baseline. It probes Direct3D 11 feature levels and DXVA support at startup, caps FPS (`24`/`30`/`60`), falls back to WARP software rendering or static images when needed, and allows reducing blur/motion in **Appearance -> Accessibility**.

### Why does Windows SmartScreen warn when opening `PRISM-1.0.0-Setup.exe`?
Currently, `v1.0.0` binaries are unsigned because the project does not yet hold a commercial Authenticode code-signing certificate. Always verify the downloaded file's SHA-256 hash against `SHA256SUMS.txt` on the official release page, or compile directly from source with Cargo.

### Does PRISM send any data over the internet?
No. `telemetry_enabled` and `automatic_updates` are `false` by default. PRISM operates 100% locally offline.
