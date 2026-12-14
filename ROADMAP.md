# PRISM Roadmap

This roadmap tracks implemented capabilities in **v1.0.0**, active stabilization work, and planned future enhancements.

## Completed (v1.0.0)

- [x] Modular Rust workspace (`12` core crates, `4` application binaries, zero WebView/Electron/Chromium)
- [x] Direct2D + DirectWrite Crystal Clear Glass UI with DWM Acrylic/Mica integration
- [x] Static image, animated GIF, and Media Foundation video wallpaper engine on Direct3D 11
- [x] Multi-monitor support (`Per Monitor`, `Duplicate`, `Span`) with Fill/Fit/Stretch/Center framing
- [x] Real-time visual adjustments (Brightness, Contrast, Saturation, Hue, Sharpness) & FPS limiter
- [x] Wallpaper playlists, shuffle/repeat, search, category filters, and timed rotation
- [x] Windows GSMTC Media Center with album art, multi-session switching, and Up Next
- [x] Six customizable Crystal Glass flyouts (Media, Up Next, Lock Keys, Volume, Brightness, Wallpaper) with custom durations and Always-on-Top support
- [x] Desktop glass widgets (Clock, Media Player, Wallpaper Controller, System Status) + compact taskbar bar
- [x] Fullscreen pause, application rules, battery-saver mode, and Windows Light/Dark theme sync
- [x] Security-hardened user-SID Named Pipes IPC, atomic config backups, and standalone `PRISM_Setup.exe` + portable ZIP packaging

## In Progress (Post-v1.0.0 Stabilization)

- [ ] Extended hardware validation matrix across Windows 11 24H2 multi-DPI mixed-refresh-rate setups
- [ ] Expanded H.264 / HEVC hardware decode fallback telemetry surfaced cleanly in `Performance` tab
- [ ] Optional GitHub Releases checksummed update notification dialog (strictly user-initiated, disabled by default)
- [ ] Accessibility audit for Narrator / UI Automation properties across custom Direct2D controls

## Planned (v1.1.0 – v1.2.0)

- [ ] **Shader / Procedural Wallpapers:** Built-in low-power HLSL Crystal Glass & Aurora shader presets
- [ ] **Audio-Reactive Visualizer:** Opt-in WASAPI loopback spectrum mode for desktop widgets and wallpapers
- [ ] **Multi-Language Localization:** Community-contributed JSON string tables for the UI & tray menus
- [ ] **Profile Export / Import:** Single-archive backup and restore for playlists, widget layouts, and visual presets
- [ ] **Command-Line Automation Hook (`prism-cli`):** Scriptable wallpaper/profile switching via Named Pipes

## Future Exploration

- [ ] ARM64 Windows native builds (`aarch64-pc-windows-msvc`)
- [ ] Winget package manifest submission for `PRISM Crystal Glass Desktop`
- [ ] Signed Authenticode release binaries once a community code-signing certificate is provisioned
