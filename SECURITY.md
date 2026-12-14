# Security Policy

## Supported Versions

| Version | Supported |
| --- | --- |
| `1.0.x` | Yes |

## Security Architecture Highlights

- **Local-First & Zero Telemetry:** PRISM does not collect analytics, user files, or background telemetry.
- **No Unprivileged Elevation:** Runs entirely as `asInvoker` per-user without administrator rights or kernel drivers.
- **Scoped Named Pipe IPC:** `\\.\pipe\PRISM.Runtime.v1.<user>` restricts access using a Windows SDDL ACL (`SY`, `IU`, `CO`) and validates protocol versions and maximum payload bounds (`512 KiB`).
- **Safe Media & Config Handling:** Imported media paths are never executed; configuration writes are atomic with corruption quarantine and relative path-traversal checks (`safe_join`).

## Reporting a Vulnerability

Please **do not** open a public GitHub issue for security vulnerabilities.

1. Use **GitHub Private Vulnerability Reporting** (`Security` tab -> `Report a vulnerability`) when available on the repository.
2. Include steps to reproduce, affected Windows build/architecture, and any relevant logs from `%LOCALAPPDATA%\PRISM\logs` (redact personal usernames or file paths if desired).
3. Maintainers aim to acknowledge reports within **72 hours** and provide a remediation plan or patch once verified.
