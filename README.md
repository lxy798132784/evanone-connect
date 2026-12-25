<div align="center">
  <img src="src-tauri/icons/128x128.png" alt="Evanone Connect logo" width="84" />
  <h1>Evanone Connect</h1>
  <p><strong>Install, update, launch and configure 44 AI coding tools from one Windows app.</strong></p>
  <p>Version-aware lifecycle management for local AI developer tools — plus precise, reversible API key, endpoint and model setup.</p>
  <p><a href="#quick-start">Quick Start</a> · <a href="docs/SUPPORTED-TOOLS.md">Supported Tools</a> · <a href="docs/GUIDE.zh-CN.md">详细文档（中文）</a> · <a href="README.zh-CN.md">简体中文</a></p>
  <p>
    <img src="https://img.shields.io/badge/version-0.8.6-blue" alt="Version 0.8.6" />
    <img src="https://img.shields.io/badge/platform-Windows%20x64-0078D6" alt="Windows x64" />
    <img src="https://img.shields.io/badge/stack-Tauri%202%20%7C%20Rust%20%7C%20Vanilla%20JS-dea584" alt="Tauri 2, Rust, Vanilla JS" />
    <img src="https://img.shields.io/badge/license-MIT-green" alt="MIT License" />
  </p>
</div>

**Install &amp; Update** · **Launch &amp; Restart** · **Real Installed Version vs. Latest** · **Safe Uninstall** · **Preview / Backup / Rollback**

**Keys stay on your machine.** Every import is previewed, backed up and one click away from rollback.

![Evanone Connect target applications dashboard with installed versions and per-card actions](docs/screenshots/targets-dark.png)

## Contents

- [Why](#why)
- [Features](#features)
- [Screenshots](#screenshots)
- [Quick Start](#quick-start)
- [Supported Tools](#supported-tools)
- [How It Works](#how-it-works)
- [EvanOne](#evanone)
- [Star History](#star-history)
- [Security & Privacy](#security--privacy)
- [Documentation](#documentation)
- [Development](#development)
- [Known Limitations](#known-limitations)
- [Contributing](#contributing)
- [License](#license)

## Why

Every AI coding CLI, desktop app and editor extension stores its provider settings in a different file: `settings.json`, `config.toml`, `.env`, YAML, JSON5, even a SQLite database. Switching endpoints or models usually means editing a dozen config files by hand and hoping none of them breaks.

Evanone Connect is more than a config editor: it manages the **whole lifecycle** of each installed edition — install, update, launch, restart, version check and clean uninstall — and then configures its API access safely.

Each edition is its own **card**. The app detects what is actually installed on your PC, fetches the models your endpoint exposes, previews the exact diff for each card, and writes only the keys it owns — with a backup and an undo entry for every import.

It works with the built-in `evanone.com` defaults **and** with any OpenAI-compatible / Anthropic-compatible relay or official provider you configure yourself.

## Features

- **Full lifecycle per card** — silent install / update / uninstall across npm, NSIS, Inno, MSIX, VSIX and SHA256-verified portable binaries; one-click **Launch** and **Restart** for installed tools. Uninstall removes the program only, never your config directory or credentials.
- **Accurate version & update detection** — reads real installed versions from Windows registry, MSIX packages, global npm packages, editor extensions and versioned install folders (multiple copies resolve to the highest valid version), compares them with official latest releases in parallel (10-minute cache), and shows an **"Update available x.y.z"** badge.
- **44 isolated edition cards** — CLI, native CLI, desktop app, VS Code extension, Visual Studio extension, international and China editions each have their own card, installation state, write rules and action buttons.
- **Three credential sources** — sign in to a New API / One API compatible site (access token kept in memory only), paste a key with custom OpenAI/Anthropic base URLs, or pick one of 20 provider templates.
- **Preview, backup, rollback** — field-level diff with masked keys before writing; atomic file replacement, SQLite snapshot backups and a transaction log with one-click undo.
- **Per-card custom write rules** — change target paths, switch between full-file and merge mode, use placeholders (`{{key}}`, `{{base_openai}}`, `{{models_json}}`, …), and validate syntax with a live preview.
- **Visible, actionable errors** — runtime failures open a top-most detail dialog with cause, hints, related logs and a copy button instead of failing silently.

## Screenshots

| | |
|---|---|
| ![Credential sources and endpoint configuration in light theme](docs/screenshots/connect-light.png) | ![Model picker with enable/disable toggles](docs/screenshots/models-dark.png) |
| ![Installed version and available update badges](docs/screenshots/versions-dark.png) | ![Per-card custom write rules with live diff preview](docs/screenshots/custom-rules-dark.png) |

## Quick Start

**Requirements:** Windows 10/11 x64. The installer embeds the WebView2 bootstrapper, so no extra runtime is required. Rust 1.88+ and Node.js/npm are only needed to build from source.

1. **Install** — download [Evanone-Connect_0.8.6_x64-setup.exe](dist/Evanone-Connect_0.8.6_x64-setup.exe) and run it. It installs per-user to `%LOCALAPPDATA%\Evanone Connect\`. *The binary is not code-signed yet, so Windows SmartScreen may show a warning on first run.*
2. **Provide credentials** — on **Connect & Key**, either sign in to your New API / One API site, paste an API key, or choose a provider template. Optionally enable **Remember key** to persist the key locally; otherwise it stays in memory.
3. **Fetch models** — click **Fetch Models** and toggle the models you want enabled. Disabled models are never written to target clients.
4. **Select targets & import** — open **Target Apps**, select the installed editions you want, click **Preview & Import**, review the diff, then confirm. Each write is backed up automatically; **Import History** lets you roll back.

To verify the installation, launch **Evanone Connect** from the Start menu — installed target cards should already show their local version numbers.

## Supported Tools

44 cards across 12 groups. See the [full supported-tools matrix](docs/SUPPORTED-TOOLS.md) for every card ID, config path and write format.

| Group | Cards | Examples |
|---|---:|---|
| Anthropic | 3 | Claude Code CLI, Claude Code VS Code, Claude Desktop (3p) |
| OpenAI | 4 | Codex CLI, Codex Desktop, Codex++, Codex VS Code |
| Google | 4 | Gemini CLI, Gemini Companion, Antigravity CLI / Desktop |
| Moonshot AI (Kimi) | 3 | Kimi Code CLI / Desktop / VS Code |
| Tencent | 6 | CodeBuddy CLI / native / Desktop / VS Code / VS, WorkBuddy |
| Alibaba | 6 | Qoder CLI / Desktop (international & China), Qwen Code CLI / VS Code |
| DeepSeek | 3 | DSH CLI, DSH NEXT Desktop, DSH Desktop |
| MiniMax | 1 | MCode CLI |
| Z.ai | 1 | ZCode Desktop |
| xAI | 2 | Grok Build CLI, Grok Bot Desktop |
| GitHub | 1 | GitHub Copilot CLI (BYOK) |
| Open Source | 10 | OpenCode (CLI/Desktop/VS Code), OpenClaw, Pi, OMP, Hermes, CC Switch, iFlow, Crush |

Two cards (**CodeBuddy Visual Studio extension** and **Grok Bot Desktop**) are **official-account only**: their upstream products run on vendor cloud credentials and do not accept local third-party API keys. They can still be installed, launched, restarted, version-checked and uninstalled, but configuration import safely skips them with zero file writes.

## How It Works

![Evanone Connect lifecycle overview: connect, detect 44 edition cards, install, update, launch, configure, rollback and safe uninstall](docs/assets/lifecycle.svg)

**Tauri 2** desktop shell, **Rust** backend for detection, networking, installers and config writers, and **vanilla HTML/CSS/JS** frontend (no frontend framework or bundler).

| Module | Responsibility |
|---|---|
| `src-tauri/src/adapters/` | 44-card catalog, per-client config adapters, custom write overrides |
| `src-tauri/src/toolmgr/` | Install/update/uninstall planners, launch & restart, version detection, plugin & MSIX helpers, safe uninstall |
| `src-tauri/src/lib.rs` | Tauri commands, import transactions, rollback and history |
| `src-tauri/src/net.rs` | Account login, key/model listing via system proxy |
| `src-tauri/src/fsutil.rs` | Atomic writes, backups, key redaction, JSONC parsing |
| `ui/` | Five-step workspace UI, dark/light themes, unified error modal |

App settings, backups and transaction history live under `%APPDATA%\com.evanone.connect\` (with automatic fallback to `%LOCALAPPDATA%\com.evanone.connect`, `~/.evanone-connect` or the temp directory).

## EvanOne

[EvanOne](https://evanone.com) (`evanone.com`) is a unified AI API gateway and admin dashboard, and the built-in default endpoint of Evanone Connect. Sign in from **Connect & Key** to fetch available models and import your key into every selected tool in one pass.

Prefer another provider? There is no lock-in: paste any OpenAI-compatible / Anthropic-compatible base URL and key, or pick one of the 20 built-in provider templates.

[![Evanone Connect × EvanOne banner](assets/banners/evanone-connect/gradient-1500x500.png)](https://evanone.com)

Shareable assets: [social header 1500×500](assets/banners/evanone-connect/gradient-1500x500.png) · [GitHub social preview 1280×640](assets/banners/evanone-connect/social-1280x640.png) · [中文宣传海报 1080×1080](assets/banners/evanone-connect/poster-1080x1080.png)

## Star History

![Star History chart awaiting GitHub release](docs/assets/star-history.svg)

Star history is sourced from GitHub. This repository currently lives on a self-hosted Gitea instance with 0 stars, so no synthetic curve is shown. Once published to GitHub, replace the image above with the live chart:

<!--
[![Star History Chart](https://api.star-history.com/svg?repos=lxy798132784/evanone-connect&type=Date)](https://star-history.com/#lxy798132784/evanone-connect&Date)
-->

Or open the [Star History Chart](https://star-history.com/#lxy798132784/evanone-connect&Date) directly.

## Security & Privacy

- **Local-first:** credentials are used for local configuration writes and model listing only; they are never uploaded to a telemetry service or written to app logs.
- **Least privilege:** writers touch only the keys they own and merge into existing JSON / TOML / YAML / SQLite configs; malformed targets are rejected without writing.
- **Redaction by default:** keys are masked in previews and in error dialogs (including copied error details). Passwords are never persisted; site access tokens live in memory only.
- **Non-destructive uninstall:** removing a tool never deletes your config directory or API credentials.
- **Explicit errors:** runtime failures show a top-most detail dialog with actionable hints, related logs and a copy button.

See [SECURITY.md](SECURITY.md) for the supported versions and vulnerability reporting process.

## Documentation

- [Supported Tools & config paths](docs/SUPPORTED-TOOLS.md) — complete 44-card reference and detection rules
- [详细使用与实现指南（中文）](docs/GUIDE.zh-CN.md) — 凭证来源、模型勾选、自定义规则、安装与版本探测细节
- [CONTRIBUTING.md](CONTRIBUTING.md) — how to file issues and submit pull requests

## Development

```bash
# Prerequisites: Rust 1.88+, Node.js 18+, npm
npm install
cd src-tauri && cargo test        # unit and integration tests
cd ..
python dev/gen_preview.py         # regenerate UI previews and screenshots
npm run tauri build -- --bundles nsis
```

The NSIS installer is written to `src-tauri/target/release/bundle/nsis/` and copied to `dist/`. `dev/` also contains five Playwright-based browser verification scripts (`verify_*.py`) for the UI.

## Known Limitations

- Windows x64 only; Linux/macOS and WSL-side configs are not supported.
- Claude Desktop support covers the Windows `Claude-3p` third-party inference layout only, not the 1p account mode.
- Codex defaults to `wire_api = "responses"`; Codex 26.901+ no longer supports `chat`.
- Codex reads its model catalog once at startup — fully exit Codex / Codex++ before relaunching to refresh the model list.
- Installers are unsigned, so SmartScreen may warn on first launch.

## Contributing

Bug reports, adapter proposals and pull requests are welcome. Please read [CONTRIBUTING.md](CONTRIBUTING.md) before opening a PR, and use the issue tracker for new client adapters so config schema details can be verified first.

## License

[MIT](LICENSE) © 2026 Evanone.

Product names and logos belong to their respective owners; Evanone Connect is not affiliated with or endorsed by those vendors.
