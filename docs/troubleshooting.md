# Troubleshooting

## Live Wallpaper Issues

### Wallpaper does not appear behind desktop icons
- Verify Windows visual animations/desktop composition are enabled (**Windows Settings -> Accessibility -> Visual effects**).
- Try toggling **Pause** -> **Resume** in the PRISM system tray or Dashboard to re-bind the `WorkerW` / `Progman` desktop surface.
- Restart `PRISM_Runtime.exe` from the system tray (`Exit`, then reopen `PRISM.exe`).

### Video wallpaper stutters or drops frames on integrated graphics
1. Open **Performance** in PRISM and lower **Wallpaper FPS** from `60` to `30` or `24`.
2. Switch **Performance Mode** to `Balanced` or `Ultra Saver`.
3. Ensure the video file uses H.264/MP4 (supported natively by Intel HD 4600 DXVA hardware decoders via Media Foundation).

### Fullscreen game seems unaffected or still runs wallpaper
- Borderless windowed games sometimes behave differently from exclusive fullscreen depending on Windows Focus Assist / occlusion state.
- Add the game's executable name (e.g., `game.exe`) under **Automation -> Application Rules -> Pause Wallpaper** for guaranteed pausing whenever that process is active.

---

## Media Center & Flyouts Issues

### Media Flyout shows "No active media session"
- PRISM reads playback metadata from **Windows Global System Media Transport Controls (GSMTC)**.
- Confirm your media app (Spotify, Edge/Chrome YouTube Music, VLC 3/4 with SMTC enabled, Windows Media Player) is actively playing or paused in the same Windows session.
- Check **Media** tab -> **Blocked Media Apps** (default empty in `settings.json`) to ensure the app wasn't muted/filtered.

### Flyouts overlap the taskbar or appear off-screen after changing monitors
- PRISM automatically clamps flyout positions within `MONITORINFOF_WORK` (`avoid_taskbar_overlap`).
- If you dragged a widget or used `flyout_position: "custom"` on an external monitor that was later unplugged, reset coordinates in **Flyouts -> Position -> Reset to Top Right**.

---

## Connectivity & Startup Issues

### UI displays "Runtime Disconnected"
- Make sure `PRISM.Runtime.exe` (installed) or `PRISM_Runtime.exe` (target/debug) resides in the same folder as `PRISM.exe`.
- Verify both `PRISM.exe` and `PRISM.Runtime.exe` are running under the **same Windows user account** (the Named Pipe ACL rejects cross-user connections for security).
- Inspect `%LOCALAPPDATA%\PRISM\logs` (or `.\data\logs` in portable mode) for startup errors.

### Building fails when running `cargo build --release -p prism-setup`
- `prism-setup` embeds compiled release binaries (`PRISM.exe`, `PRISM_Runtime.exe`, `PRISM_Media.exe`). Build the rest of the workspace first:
  ```powershell
  cargo build --release --workspace --exclude prism-setup
  cargo build --release -p prism-setup
  ```
