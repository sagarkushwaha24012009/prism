# Configuration Guide

PRISM stores all configuration as human-readable JSON with atomic writes (`.tmp` + replace) and automatic `.bak` backup creation.

## Configuration Storage Location

- **Standard Install:** `%LOCALAPPDATA%\PRISM\config\`
- **Portable Mode** (when `portable.mode` exists beside `PRISM.exe` or `"portable_mode": true`): `.\data\config\` (seeded from bundled `.\config\`)

Five JSON files control PRISM:

1. `settings.json` — Theme, glass styling, wallpaper playback, flyouts, Always-on-Top, performance, privacy
2. `wallpapers.json` — Imported wallpaper library metadata, categories, favorites, per-monitor assignments
3. `playlists.json` — Playlists, ordering, shuffle/repeat, rotation interval
4. `widgets.json` — Per-widget visibility, size, coordinates, opacity, 24-hour clock format, lock state
5. `automation.json` — Fullscreen pause rules, per-application pause rules, battery saver, scheduled wallpapers

---

## `settings.json` Reference

Default template shipped in [`config/settings.json`](../config/settings.json):

| Key | Default | Allowed Values / Range | Description |
| --- | --- | --- | --- |
| `theme` | `"system"` | `"system"`, `"dark"`, `"light"` | UI and flyout theme mode |
| `glass_preset` | `"crystal"` | `"crystal"`, `"frosted"`, `"deep_glass"`, `"ultra_clear"` | Crystal Glass blur & opacity preset |
| `transparency` | `75` | `0` – `100` | Surface opacity/transparency percentage |
| `blur` | `25` | `0` – `100` | Backdrop blur intensity |
| `animations` | `true` | `true` / `false` | Enable smooth interruptible glass transitions |
| `animation_preset` | `"glass_reveal"` | `"fade"`, `"slide"`, `"scale"`, `"blur_transition"`, `"glass_reveal"`, `"minimal"` | Flyout and panel entrance animation |
| `reduce_motion` | `false` | `true` / `false` | Accessibility: disables transition motion |
| `wallpaper_fps` | `30` | `24`, `30`, `60`, or native | Target video/GIF frame pacing cap |
| `playback_speed` | `1.0` | `0.25` – `2.0` | Video wallpaper playback speed |
| `display_mode` | `"per_monitor"` | `"per_monitor"`, `"duplicate"`, `"span"` | Multi-monitor wallpaper layout |
| `framing_mode` | `"fill"` | `"fill"`, `"fit"`, `"stretch"`, `"center"` | Aspect-ratio scaling behavior |
| `performance_mode` | `"balanced"` | `"ultra_saver"`, `"balanced"`, `"performance"`, `"custom"` | Global resource policy profile |
| `pause_in_fullscreen` | `true` | `true` / `false` | Automatically pause wallpaper behind fullscreen windows |
| `pause_on_battery_saver` | `true` | `true` / `false` | Pause animated wallpaper when Windows Battery Saver is active |
| `flyout_position` | `"top_right"` | `"top_left"`, `"top_center"`, `"top_right"`, `"bottom_left"`, `"bottom_center"`, `"bottom_right"`, `"custom"` | Anchor slot for floating flyouts |
| `flyout_timeout_ms` | `4500` | Custom milliseconds (e.g. `1500` – `30000`) | Auto-hide duration for transient flyouts |
| `flyout_persistent` | `false` | `true` / `false` | Pin flyouts until manually dismissed |
| `main_window_always_on_top` | `false` | `true` / `false` | Keep the PRISM control window above normal windows |
| `flyouts_always_on_top` | `true` | `true` / `false` | Keep active flyouts (`HWND_TOPMOST`) above standard apps |
| `widgets_always_on_top` | `false` | `true` / `false` | Float desktop widgets above all windows instead of desktop-level |
| `media_flyout_layout` | `"visualizer"` | `"compact"`, `"card"`, `"visualizer"` | Visual layout preset for the Media Flyout |
| `telemetry_enabled` | `false` | `true` / `false` | Always off by default (PRISM has zero background telemetry) |
| `automatic_updates` | `false` | `true` / `false` | Always off by default (no silent background network requests) |

---

## `widgets.json` & `automation.json`

- **`widgets.json`** stores per-widget records (`clock_widget`, `media_widget`, `wallpaper_widget`, `system_status_widget`) including `enabled`, `x`, `y`, `width`, `height`, `opacity`, `locked`, `always_on_desktop`, `always_on_top`, and `clock_24h`.
- **`automation.json`** configures `fullscreen_pause`, `pause_on_battery`, `sync_windows_theme`, `scheduled_change_enabled`, and custom `app_rules` matching executable names (for games or heavy creative software).

---

## Corrupt Config Recovery

If any `.json` file becomes truncated due to unexpected power loss:
1. PRISM automatically moves the malformed file to `*.corrupt.<timestamp>.json`.
2. If a `.bak` sibling exists, PRISM restores from backup; otherwise it safely falls back to defaults without crashing.
