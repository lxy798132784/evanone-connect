# Security Policy

## Supported versions

Security fixes are applied to the latest `0.8.x` release.

| Version | Supported |
|---|---|
| 0.8.x | Yes |
| < 0.8 | No |

## Data handling

- API keys are used on your machine for local config writes and model-list requests. They are not sent to any telemetry or analytics service.
- Passwords are never written to disk; site access tokens are held in memory only and cleared on logout.
- Keys are masked in previews and error dialogs (including copied error details).
- Every import creates a backup and a transaction record under `%APPDATA%\com.evanone.connect\` so changes can be reverted.
- Uninstalling a target removes only the program; your configuration directory and credentials are kept.

## Reporting a vulnerability

Please open a private security advisory on the repository (or contact the maintainer privately) rather than filing a public issue. Include reproduction steps, affected card IDs and the version number. Avoid pasting real API keys in reports.

We will acknowledge reports promptly and coordinate a fix before public disclosure.
