# Building & Packaging PRISM

## Prerequisites
- Windows 10 x64 (1903+) or Windows 11 x64
- Rust toolchain (pinned via `rust-toolchain.toml` to `1.100.1`; works with `x86_64-pc-windows-msvc` or `x86_64-pc-windows-gnu`)
- No Node.js, Electron, WebView2, or external C++ frameworks required

## Build Commands

```powershell
# Run all unit and integration tests
cargo test --workspace

# Run Clippy lints
cargo clippy --workspace --all-targets

# Build release binaries (PRISM.exe, PRISM_Runtime.exe, PRISM_Media.exe)
# Note: Build core binaries before prism-setup, which embeds them at compile time
cargo build --release --workspace --exclude prism-setup
cargo build --release -p prism-setup
```

## Packaging (Portable ZIP & Per-User Installer)

```powershell
powershell -ExecutionPolicy Bypass -File .\tools\package-release.ps1
```

Outputs in `dist\`:
- `PRISM-1.0.0-windows-x64-portable.zip` (portable mode with `portable.mode` flag & default `config\`)
- `PRISM-1.0.0-Setup.exe` / `PRISM-1.0.0-Installer` (self-contained native Windows setup script + uninstaller requiring no administrator privileges)
- `SHA256SUMS.txt`
