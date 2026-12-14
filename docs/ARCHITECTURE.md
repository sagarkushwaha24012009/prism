# PRISM Crystal Glass Desktop — Technical Architecture

**Version:** 1.0.0  
**Target Platform:** Windows 10 x64 (1903+) / Windows 11 x64 (`x86_64`)  
**Primary Stack:** Pure Rust + Win32 + Direct3D 11 + Direct2D / DirectWrite + Media Foundation + WIC + WASAPI + Windows GSMTC  

---

## 1. Design Philosophy & License Boundaries

PRISM unifies a GPU-accelerated live wallpaper engine with native desktop media flyouts, lock-key OSDs, desktop widgets, taskbar integration, and system automation in a single lightweight native architecture—without Electron, Chromium, WebView2, or managed runtimes.

### Reference Study & Clean-Room Implementation Policy
- **Lite Wallpaper** (architecture study): Inspires the multi-process UI/runtime separation, Direct3D 11 + Media Foundation `NV12` zero-copy video pipeline, `D3D11_USAGE_DEFAULT` `BGRA` GPU texture retention, `DXGI_STATUS_OCCLUDED` pause/wake probing, `Progman`/`WorkerW` desktop attachment, WASAPI audio controls, and static-CRT portability. No OSI license was selected in the reference repository (`THIRD_PARTY_NOTICES.md`), so **zero source code or assets are copied**.
- **FluentFlyout** (feature & UX study): Inspires the GSMTC media flyout, Up Next indicator, Lock Keys OSD, taskbar media integration, system tray workflow, and multi-position flyouts. Licensed under **GPL-3.0**; therefore **zero source code or assets are copied** into PRISM.

All PRISM crates and executables are independently authored from scratch using official Microsoft Win32, COM, DirectX, and WinRT APIs via the `windows` crate.

---

## 2. Multi-Process Architecture

```
+-----------------------+       Named Pipe IPC        +-------------------------+
|       PRISM.exe       | <=========================> |    PRISM.Runtime.exe    |
|     (apps/prism-ui)   |   \\.\pipe\PRISM.Runtime    |  (apps/prism-runtime)   |
|                       |   Versioned JSON Protocol   |                         |
| - Direct2D/DWrite UI  |                             | - Progman/WorkerW Host  |
| - Crystal Glass Theme |                             | - D3D11 Video/GIF/Image |
| - Library & Playlists |                             | - GSMTC Media Monitor   |
| - Settings & Preview  |                             | - Flyouts & Widgets     |
| - Exits to 0 MB RAM   |                             | - Tray & Hotkeys        |
+-----------------------+                             | - Automation & Power    |
                                                      +-----------+-------------+
                                                                  |
                                                      On-Demand Spawn
                                                                  v
                                                      +-------------------------+
                                                      |     PRISM.Media.exe     |
                                                      | (apps/prism-media-worker)|
                                                      |                         |
                                                      | - Thumbnail Generation  |
                                                      | - Metadata Extraction   |
                                                      | - H.264 Optimization    |
                                                      +-------------------------+
```

### Process Lifecycle
1. **`PRISM.exe` (`apps/prism-ui`)**: Launched on demand by the user or tray icon. When closed (and minimize-to-tray is disabled or window exits), the UI process terminates cleanly so it consumes **0 MB** in the background.
2. **`PRISM.Runtime.exe` (`apps/prism-runtime`)**: Headless Win32 message-loop service running in user space (no admin required). Hosts live wallpaper swapchains, GSMTC media listener, independent glass flyout windows, optional desktop widgets, taskbar compact bar, system tray icon, global hotkeys, and automation rules.
3. **`PRISM.Media.exe` (`apps/prism-media-worker`)**: Short-lived worker invoked on demand for thumbnail decoding, media metadata probing, and non-destructive offline H.264 optimization so heavy decode/encode work stays isolated from the runtime.

---

## 3. Crate Dependency Graph

| Layer | Crates | Responsibilities |
| --- | --- | --- |
| **Foundation** | `prism-core`, `prism-config`, `prism-ipc` | Domain models, state machines, atomic JSON config + backups, versioned Named Pipe JSON IPC with user SID ACL |
| **OS & Graphics** | `prism-system`, `prism-monitor`, `prism-renderer` | Win32 desktop parenting, WinEvents, hotkeys, power/theme/lock keys, display topology, D3D11 VideoProcessor, D2D/DWrite Crystal Glass |
| **Media & Audio** | `prism-media`, `prism-audio` | MF DXVA NV12 decode + RGB32 fallback, WIC image/GIF decode, GSMTC media sessions, WASAPI audio + system volume + DDC/CI brightness |
| **Features** | `prism-wallpaper`, `prism-flyouts`, `prism-widgets`, `prism-automation` | Multi-monitor wallpaper & playlist engine, 6 independent glass flyouts, 4 desktop widgets + taskbar widget, rule/power/schedule automation |
| **Executables** | `prism-ui`, `prism-runtime`, `prism-media-worker` | `PRISM.exe`, `PRISM.Runtime.exe`, `PRISM.Media.exe` |

---

## 4. Crystal Clear Glass Design System

- **Dark Palette**: Background `#101820`, Glass Surface `#17232D`, Overlay `#FFFFFF12`, Primary Text `#F5FAFF`, Secondary `#AABAC8`, Border `#FFFFFF30`, Accent `#A9DFFF`, Highlight `#E8F7FF`.
- **Light Palette**: Background `#EAF1F6`, Glass Surface `#FFFFFF`, Overlay `#FFFFFF70`, Primary Text `#17232D`, Secondary `#667785`, Border `#FFFFFFA0`, Accent `#559BCB`, Highlight `#FFFFFF`.
- **Glass Presets**: `Crystal`, `Frosted`, `Deep Glass`, `Ultra Clear`.
- **Backdrops**: Windows 11 DWM Mica / Acrylic (`DwmSetWindowAttribute` `DWMWA_SYSTEMBACKDROP_TYPE`), Windows 10 `SetWindowCompositionAttribute` Acrylic blur fallback, and pure Direct2D layered translucent glass fallback on restricted or low-end adapters.
- **Accessibility**: Respects Windows Reduce Motion, High Contrast, full keyboard navigation, and MSAA/UI Automation labels.

---

## 5. Low-End Hardware & Resource Guarantees

Designed and tested for **Intel Core i5-4570T / Intel HD Graphics 4600** class hardware:
- Probes `D3D_FEATURE_LEVEL` (`11_1`, `11_0`, `10_1`, `10_0`) and falls back to WARP software rendering if hardware device creation fails.
- Zero CPU frame readbacks during video presentation (`NV12` -> `ID3D11VideoProcessor` -> `DXGI_SWAP_EFFECT_FLIP_DISCARD`), bounded frame queue (max 3 retained surfaces).
- Event-driven runtime (`WinEventHook`, `WM_POWERBROADCAST`, `WM_DISPLAYCHANGE`, `DXGI_STATUS_OCCLUDED` 500 ms probe only while occluded) with zero busy-wait polling.
- Performance modes (`Ultra Saver`, `Balanced`, `Performance`, `Custom`) and automatic fullscreen / battery-saver pause.
