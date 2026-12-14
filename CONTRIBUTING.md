# Contributing to PRISM

Thank you for your interest in contributing to **PRISM — Crystal Glass Desktop**! Every bug report, documentation improvement, test case, and pull request helps make PRISM faster, cleaner, and more reliable for Windows users.

## Project Principles

1. **Zero Chromium / Zero Electron** — PRISM is built strictly in native Rust using Win32, Direct2D, DirectWrite, Direct3D 11, DXGI, Media Foundation, WIC, WASAPI, and Windows GSMTC.
2. **Low-End Hardware First** — Features must run smoothly on integrated GPUs (e.g., Intel HD Graphics 4600) with graceful fallbacks and near-zero background CPU when paused.
3. **Clean-Room Implementation** — Never copy source code, branding, shaders, or proprietary assets from external projects (especially GPL-3.0 or unlicensed repositories). Consult [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md) and keep all contributions original and license-compatible.
4. **No Fake Controls** — Every UI element exposed to the user must execute its real behavior cleanly.

## Prerequisites

- **OS:** Windows 10 (1903+) or Windows 11 (`x86_64`)
- **Rust:** Pinned via [`rust-toolchain.toml`](rust-toolchain.toml) (`1.100.1`, installed automatically by `rustup`)
- **Toolchain Target:**
  - `x86_64-pc-windows-msvc` (Visual Studio Build Tools + Windows 10/11 SDK) **or**
  - `x86_64-pc-windows-gnu` (MinGW-w64 / GCC toolchain)
- **PowerShell:** Windows PowerShell 5.1+ (for packaging scripts)

## Local Development Setup

```powershell
# 1. Clone the repository
git clone https://github.com/sagarkushwaha24012009/prism.git
cd prism

# 2. Check formatting, compile workspace crates, and run unit tests
cargo fmt --all -- --check
cargo test --workspace

# 3. Build release binaries (note: build workspace binaries before prism-setup)
cargo build --release --workspace --exclude prism-setup
cargo build --release -p prism-setup
```

See [`docs/development.md`](docs/development.md) and [`docs/BUILD.md`](docs/BUILD.md) for full debugging, architecture, and installer packaging steps.

## Branch & Commit Conventions

- **Default branch:** `main` (always keep green and releasable)
- **Feature / fix branches:** `feat/<short-name>`, `fix/<short-name>`, `docs/<short-name>`, `refactor/<short-name>`, `ci/<short-name>`
- **Commit style:** [Conventional Commits](https://www.conventionalcommits.org/):
  - `feat: add per-monitor GIF playback toggle`
  - `fix: guard DXGI output enumeration on display disconnect`
  - `docs: clarify portable ZIP installation directory`
  - `perf: skip D3D11 present when desktop is occluded`
  - `ci: cache Cargo registry in Windows workflow`

## Coding Standards

- Format all Rust code with `cargo fmt --all`.
- Keep modules focused inside their designated crate (`crates/prism-*` vs `apps/prism-*`).
- Avoid unsafe Win32 FFI outside `prism-system`, `prism-renderer`, `prism-wallpaper`, `prism-media`, `prism-monitor`, and `prism-flyouts` where Windows COM/HWND handles are strictly isolated and wrapped in safe RAII types.
- Preserve atomic writes and backup creation in `prism-config`.
- Add unit tests for all pure logic (config serialization, playlists, automation priority rules, IPC framing, and color/glass helpers).
- Document non-obvious Win32 invariants (DPI awareness, HWND lifetimes, SDDL ACL strings, COM threading models).

## Submitting a Pull Request

1. Fork the repository and create a branch from `main`.
2. Ensure `cargo fmt --all -- --check` and `cargo test --workspace` pass cleanly without warnings.
3. Verify no secrets, local user paths, or build outputs (`target/`, `dist/`, `*.log`) are tracked.
4. Fill out the [Pull Request Template](.github/PULL_REQUEST_TEMPLATE.md), including screenshots if you changed UI rendering or flyout layout.

## Need Help?

Check [`SUPPORT.md`](SUPPORT.md) or open a GitHub Discussion before starting large architectural changes so maintainers can align on design early.
