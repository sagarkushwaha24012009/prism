# PRISM 1.0.0 — Testing & Performance Report

## 1. Test Environment (Actual Measured Hardware)
- **OS:** Microsoft Windows 10 Pro (Version 10.0.19045)
- **CPU:** Intel(R) Core(TM) i5-4570T CPU @ 2.90GHz
- **RAM:** 16,305 MB total (~16 GB DDR3)
- **GPU:** Intel(R) HD Graphics 4600
- **Toolchain:** `rustc 1.100.1` (`stable-x86_64-pc-windows-gnu`, static linking `-C link-arg=-static`)

---

## 2. Automated Workspace Tests (`cargo test --workspace`)

All 16 tests compiled and passed (`0 failed`, `0 ignored`):

- **`prism-core` (`tests/core_tests.rs`, 6/6 passed):**
  - `settings_sanitize_clamps_bounds`
  - `playlist_advance_and_retreat`
  - `wallpaper_library_filters_and_dedupes`
  - `policy_governor_handles_fullscreen_rules_and_battery`
  - `schedule_and_flyout_state_machine`
  - `theme_and_recovery_ladder`
- **`prism-config` (`tests/config_tests.rs`, 2/2 passed):**
  - `safe_join_rejects_traversal`
  - `atomic_save_and_corrupt_recovery`
- **`prism-ipc` (`tests/ipc_tests.rs`, 2/2 passed):**
  - `protocol_roundtrip_and_version_guard`
  - `named_pipe_client_server_roundtrip`
- **`prism-monitor` (`tests/monitor_tests.rs`, 2/2 passed):**
  - `framing_fill_and_fit_math`
  - `display_topology_span_and_enumerate`
- **`prism-renderer` (`tests/renderer_tests.rs`, 1/1 passed):**
  - `d3d11_and_d2d_initialize_on_host_gpu` (verified `Initialized D3D11 on 'Intel(R) HD Graphics 4600' (FL 11.1, warp=false, video_proc=true)`)
- **`prism-media` (`tests/media_tests.rs`, 1/1 passed):**
  - `wic_png_roundtrip_and_scaling`
- **`prism-flyouts` (`tests/flyout_tests.rs`, 1/1 passed):**
  - `flyout_positioning_avoids_taskbar`
- **`prism-system` (`tests/system_tests.rs`, 1/1 passed):**
  - `system_icon_and_telemetry_work`

---

## 3. Release Binaries & Dependency Audit

| Artifact | Size (Bytes) | Size (MB) | Non-System DLLs |
| --- | --- | --- | --- |
| `PRISM.exe` | 1,184,157 | 1.13 MB | None (`[]`) |
| `PRISM.Runtime.exe` | 1,440,478 | 1.37 MB | None (`[]`) |
| `PRISM.Media.exe` | 537,796 | 0.51 MB | None (`[]`) |
| `PRISM-1.0.0-windows-x64-portable.zip` | 1,287,038 | 1.23 MB | Portable ZIP |
| `PRISM-1.0.0-windows-x64-installer.zip` | 1,288,952 | 1.23 MB | Per-user installer + uninstaller |

---

## 4. Live Runtime & Media Worker Measurements

Executed against the packaged release binaries in portable mode:
- **`PRISM.Media.exe --probe` (1920×1080 PNG + thumbnail generation):** `214 ms`, exit code `0`.
- **`PRISM.Runtime.exe` startup to Named Pipe IPC readiness:** `1,356 ms` (initialized D3D11 Hardware + DXVA on `Intel(R) HD Graphics 4600`, Direct2D, tray icon, hotkeys, and GSMTC).
- **Runtime Idle Working Set:** `22.53 MB` (`21.64 MB` reported inside `GetStatus` snapshot).
- **Runtime Idle CPU Delta (3-second window):** `0s` (`0.0%`).
- **Live IPC Command Verification:** `get_status`, `pause_wallpaper`, `show_flyout("lock_keys")`, `resume_wallpaper`, and `shutdown` all returned `"ok":true`, and `PRISM.Runtime.exe` exited cleanly.

---

## 5. Documented Scope & Limitations

- Live video decoding (`H.264`/`HEVC`/`AV1` via Media Foundation DXVA), live animated GIF wallpaper playback, interactive `PRISM.exe` window clicks, multi-monitor hot-plug, S3 sleep/resume, and WASAPI audio playback were implemented against native Windows APIs and compiled, but were **not** exercised with real media/audio playback or multi-monitor hardware in this automated run (single 1080p display session).
- Installer/uninstaller PowerShell scripts (`packaging/Install.ps1`, `packaging/Uninstall.ps1`) were syntax-validated rather than executed against `%LOCALAPPDATA%\Programs` to avoid modifying the host user environment.
- `PRISM.exe` / `PRISM.Runtime.exe` / `PRISM.Media.exe` target Windows 10 1903+ and Windows 11 x64 (`x86_64`); builds are unsigned (`asInvoker` manifest, SHA-256 checksums provided in `dist/SHA256SUMS.txt`).
