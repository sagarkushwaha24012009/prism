# Installing PRISM

PRISM is distributed as a pure-native Windows x64 application with zero external runtimes (no WebView2, Node.js, or .NET required).

## System Requirements

| Requirement | Minimum Supported | Recommended |
| --- | --- | --- |
| **Operating System** | Windows 10 x64 (Version 1903+) | Windows 11 x64 |
| **Architecture** | `x86_64` | `x86_64` |
| **Graphics** | Direct3D 11 / Direct2D capable GPU (WARP software fallback supported) | Hardware DXGI + DXVA video decode (Intel HD 4600 or newer) |
| **Privileges** | Standard user account (no Administrator elevation required) | Standard user account |

---

## Option 1: Standalone Setup Executable (Recommended)

1. Download **`PRISM-1.0.0-Setup.exe`** from the [Releases page](https://github.com/sagarkushwaha24012009/prism/releases).
2. Verify its SHA-256 hash against `SHA256SUMS.txt`:
   ```powershell
   Get-FileHash .\PRISM-1.0.0-Setup.exe -Algorithm SHA256
   ```
3. Run `PRISM-1.0.0-Setup.exe`.
   - Installs into `%LOCALAPPDATA%\Programs\PRISM` by default.
   - Creates a Start Menu shortcut (plus optional Desktop shortcut and Windows Startup registration).
   - Preserves existing configuration files under `%LOCALAPPDATA%\PRISM`.
   - Registers a standard per-user entry in **Settings -> Apps -> Installed apps**.

### Silent / CLI Installer Flags
`PRISM-1.0.0-Setup.exe` and `packaging/Install.ps1` support unattended options:
```powershell
.\PRISM-1.0.0-Setup.exe --silent
# Or via PowerShell script bundle:
.\Install.ps1 -InstallDir "$env:LOCALAPPDATA\Programs\PRISM" -CreateDesktopShortcut -StartWithWindows
```

---

## Option 2: Portable ZIP

1. Download **`PRISM-1.0.0-windows-x64-portable.zip`**.
2. Verify checksum against `SHA256SUMS.txt`.
3. Extract anywhere (for example, `D:\Tools\PRISM` or a USB drive).
4. Launch `PRISM.exe`.

Because the archive ships with a `portable.mode` marker file, configuration and logs stay inside the extracted directory (`data\` and `config\`) rather than `%LOCALAPPDATA%\PRISM`.

---

## Option 3: Windows SmartScreen Note

Release executables in `v1.0.0` are currently **unsigned** (no Authenticode certificate yet). Windows SmartScreen may display *"Windows protected your PC"*.

- Verify the SHA-256 checksum matches `SHA256SUMS.txt` on the official GitHub Release, or build directly from source using [`BUILD.md`](BUILD.md).
- Click **More info -> Run anyway** only after verifying the checksum.

---

## Uninstalling

- **Installed via Setup / `Install.ps1`:** Open **Windows Settings -> Apps**, search for **PRISM Crystal Glass Desktop**, and click **Uninstall** (or run `%LOCALAPPDATA%\Programs\PRISM\Uninstall.ps1`). User configuration in `%LOCALAPPDATA%\PRISM` can be preserved or removed during uninstall.
- **Portable ZIP:** Stop PRISM from the system tray menu (`Exit`) and delete the extracted folder.
