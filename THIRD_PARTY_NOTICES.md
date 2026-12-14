# Third-Party Notices — PRISM Crystal Glass Desktop

PRISM is an independent native Windows Rust implementation. No source code, branding, shaders, or proprietary assets are copied from external wallpaper or flyout projects.

## Rust Crates (Direct & Transitive via `Cargo.lock`)

All 27 external crate dependencies use permissive OSI-approved licenses with zero copyleft (GPL/LGPL/AGPL) or commercial obligations:

| Crate | Version | License | Source Repository |
| --- | --- | --- | --- |
| `itoa` | `1.0.19` | `MIT OR Apache-2.0` | <https://github.com/dtolnay/itoa> |
| `memchr` | `2.8.4` | `Unlicense OR MIT` | <https://github.com/BurntSushi/memchr> |
| `proc-macro2` | `1.0.107` | `MIT OR Apache-2.0` | <https://github.com/dtolnay/proc-macro2> |
| `quote` | `1.0.47` | `MIT OR Apache-2.0` | <https://github.com/dtolnay/quote> |
| `serde` | `1.0.230` | `MIT OR Apache-2.0` | <https://github.com/serde-rs/serde> |
| `serde_core` | `1.0.230` | `MIT OR Apache-2.0` | <https://github.com/serde-rs/serde> |
| `serde_derive` | `1.0.230` | `MIT OR Apache-2.0` | <https://github.com/serde-rs/serde> |
| `serde_json` | `1.0.157` | `MIT OR Apache-2.0` | <https://github.com/serde-rs/json> |
| `syn` | `2.0.119` | `MIT OR Apache-2.0` | <https://github.com/dtolnay/syn> |
| `syn` | `3.0.10` | `MIT OR Apache-2.0` | <https://github.com/dtolnay/syn> |
| `unicode-ident` | `1.0.27` | `(MIT OR Apache-2.0) AND Unicode-3.0` | <https://github.com/dtolnay/unicode-ident> |
| `windows` | `0.58.0` | `MIT OR Apache-2.0` | <https://github.com/microsoft/windows-rs> |
| `windows-core` | `0.58.0` | `MIT OR Apache-2.0` | <https://github.com/microsoft/windows-rs> |
| `windows-implement` | `0.58.0` | `MIT OR Apache-2.0` | <https://github.com/microsoft/windows-rs> |
| `windows-interface` | `0.58.0` | `MIT OR Apache-2.0` | <https://github.com/microsoft/windows-rs> |
| `windows-result` | `0.2.0` | `MIT OR Apache-2.0` | <https://github.com/microsoft/windows-rs> |
| `windows-strings` | `0.1.0` | `MIT OR Apache-2.0` | <https://github.com/microsoft/windows-rs> |
| `windows-targets` | `0.52.6` | `MIT OR Apache-2.0` | <https://github.com/microsoft/windows-rs> |
| `windows_aarch64_gnullvm` | `0.52.6` | `MIT OR Apache-2.0` | <https://github.com/microsoft/windows-rs> |
| `windows_aarch64_msvc` | `0.52.6` | `MIT OR Apache-2.0` | <https://github.com/microsoft/windows-rs> |
| `windows_i686_gnu` | `0.52.6` | `MIT OR Apache-2.0` | <https://github.com/microsoft/windows-rs> |
| `windows_i686_gnullvm` | `0.52.6` | `MIT OR Apache-2.0` | <https://github.com/microsoft/windows-rs> |
| `windows_i686_msvc` | `0.52.6` | `MIT OR Apache-2.0` | <https://github.com/microsoft/windows-rs> |
| `windows_x86_64_gnu` | `0.52.6` | `MIT OR Apache-2.0` | <https://github.com/microsoft/windows-rs> |
| `windows_x86_64_gnullvm` | `0.52.6` | `MIT OR Apache-2.0` | <https://github.com/microsoft/windows-rs> |
| `windows_x86_64_msvc` | `0.52.6` | `MIT OR Apache-2.0` | <https://github.com/microsoft/windows-rs> |
| `zmij` | `1.0.23` | `MIT` | <https://github.com/dtolnay/zmij> |

## Operating System APIs & Typography

PRISM invokes standard Windows operating-system components dynamically provided by Windows 10/11 (`Win32`, `Direct3D 11`, `Direct2D`, `DirectWrite`, `DXGI`, `DWM`, `Windows Media Foundation`, `Windows Imaging Component`, `WASAPI`, and `Windows Global System Media Transport Controls`), plus system-installed `Segoe UI Variable` / `Segoe UI` fonts. These system components remain subject to Microsoft Windows license terms.

## Reference Studies (Clean-Room Non-Copy)

- **Lite Wallpaper** (<https://github.com/HM-dev3/lite-wallpaper.git>): Studied solely for publicly documented architectural concepts (multi-process separation, D3D11 + Media Foundation video pipeline, DXGI occlusion handling). Because no OSI license is selected in that repository, **zero code or assets were copied**.
- **FluentFlyout** (<https://github.com/unchihugo/FluentFlyout.git>): Studied solely for publicly documented feature ideas (GSMTC media flyout, Up Next, Lock Keys OSD, compact media bar). Because FluentFlyout is licensed under GPL-3.0, **zero code or assets were copied**.
