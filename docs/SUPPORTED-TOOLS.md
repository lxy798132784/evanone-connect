# Supported Tools (44 Cards)

Every row is an independent `(app_id, edition_id)` card with its own detection state, install/update/uninstall task, preview, custom write rules and action buttons. This table is generated from `CATALOG` in `src-tauri/src/adapters/mod.rs`.

## Card Matrix

| # | Card ID | Name | Edition | Config path | Group |
|---:|---|---|---|---|---|
| 1 | `claude` (`claude_code:cli`) | Claude Code CLI | CLI | `~/.claude/settings.json` | Anthropic |
| 2 | `claude_code_vscode` (`claude_code:vscode_ext`) | Claude Code VS Code 插件 | VS Code 插件 | `~/.claude/settings.json` | Anthropic |
| 3 | `claude_desktop` (`claude_desktop:desktop`) | Claude 桌面版 | 桌面版 | `%LOCALAPPDATA%\\Claude-3p\\configLibrary` | Anthropic |
| 4 | `codex` (`codex:cli`) | Codex CLI | CLI | `~/.codex/config.toml` | OpenAI |
| 5 | `codex_desktop` (`codex:desktop`) | Codex 桌面版 | 桌面版 | `~/.codex/config.toml` | OpenAI |
| 6 | `codex_plus` (`codex_plus:desktop`) | Codex++ | 桌面版 · Codex++ | `~/.codex/config.toml` | OpenAI |
| 7 | `codex_vscode` (`codex:vscode_ext`) | Codex VS Code 插件 | VS Code 插件 | `~/.codex/config.toml` | OpenAI |
| 8 | `gemini_cli` (`gemini_cli:cli`) | Gemini CLI | CLI | `~/.gemini/.env` | Google |
| 9 | `gemini_cli_vscode` (`gemini_cli:vscode_ext`) | Gemini CLI Companion 插件 | VS Code 插件 | `~/.gemini/.env` | Google |
| 10 | `agy` (`agy:cli`) | Antigravity CLI | CLI | `~/.gemini/config/config.json` | Google |
| 11 | `agy_desktop` (`agy:desktop`) | Antigravity 桌面版 | 桌面版 | `~/.gemini/config/config.json` | Google |
| 12 | `kimi` (`kimi:cli`) | Kimi Code CLI | CLI | `~/.kimi-code/config.toml` | Moonshot AI（Kimi） |
| 13 | `kimi_desktop` (`kimi:desktop`) | Kimi Code 桌面版 | 桌面版 | `~/.kimi-code/config.toml` | Moonshot AI（Kimi） |
| 14 | `kimi_vscode` (`kimi:vscode_ext`) | Kimi Code VS Code 插件 | VS Code 插件 | `~/.kimi-code/config.toml` | Moonshot AI（Kimi） |
| 15 | `codebuddy` (`codebuddy:cli`) | CodeBuddy CLI | CLI | `~/.codebuddy/models.json` | 腾讯（Tencent） |
| 16 | `codebuddy_native` (`codebuddy:cli_native`) | CodeBuddy CLI 原生版 | CLI · 原生 | `~/.codebuddy/models.json` | 腾讯（Tencent） |
| 17 | `codebuddy_desktop` (`codebuddy:desktop`) | CodeBuddy 桌面版 | 桌面版 | `~/.codebuddy/models.json` | 腾讯（Tencent） |
| 18 | `codebuddy_vscode` (`codebuddy:vscode_ext`) | CodeBuddy VS Code 插件 | VS Code 插件 | `~/.codebuddy/models.json` | 腾讯（Tencent） |
| 19 | `codebuddy_vs` (`codebuddy:vs_ext`) | CodeBuddy Visual Studio 插件 | VS 插件 · 仅账号 | `%LOCALAPPDATA%\\Microsoft\\VisualStudio` | 腾讯（Tencent） |
| 20 | `workbuddy` (`workbuddy:desktop`) | WorkBuddy 桌面版 | 桌面版 | `~/.workbuddy/models.json` | 腾讯（Tencent） |
| 21 | `qoder` (`qoder:cli`) | Qoder CLI 国际版 | CLI · 国际版 | `~/.qoder/settings.json` | 阿里巴巴 |
| 22 | `qoder_cn` (`qoder:cli_cn`) | Qoder CLI 国内版 | CLI · 国内版 | `~/.qoder-cn/settings.json` | 阿里巴巴 |
| 23 | `qoder_desktop` (`qoder:desktop`) | Qoder IDE 桌面版 | 桌面版 | `~/.qoder/settings.json` | 阿里巴巴 |
| 24 | `qoder_cn_desktop` (`qoder:desktop_cn`) | Qoder CN IDE 国内桌面版 | 桌面版 · 国内 | `~/.qoder-cn/settings.json` | 阿里巴巴 |
| 25 | `qwen_code` (`qwen_code:cli`) | Qwen Code CLI | CLI · 通义千问 | `~/.qwen/settings.json` | 阿里巴巴 |
| 26 | `qwen_code_vscode` (`qwen_code:vscode_ext`) | Qwen Code VS Code 插件 | VS Code 插件 · 通义千问 | `~/.qwen/settings.json` | 阿里巴巴 |
| 27 | `dsh` (`dsh:cli`) | DeepSeek Harness (DSH) CLI | CLI | `~/.dsh/.credentials.yaml + cordis.patch.yml` | DeepSeek（深度求索） |
| 28 | `dsh_next` (`dsh:next`) | DeepSeek Harness NEXT 桌面版 | 桌面版 · NEXT | `~/.dsh/.credentials.yaml + cordis.patch.yml` | DeepSeek（深度求索） |
| 29 | `dsh_desktop` (`dsh:desktop`) | DeepSeek Harness Desktop 桌面版 | 桌面版 · 原版 | `~/.dsh/.credentials.yaml + cordis.patch.yml` | DeepSeek（深度求索） |
| 30 | `mcode` (`mcode:cli`) | MiniMax MCode CLI | CLI | `~/.minimax/config.yaml` | MiniMax |
| 31 | `zcode` (`zcode:desktop`) | ZCode 桌面版 | 桌面版 | `~/.zcode/v2/provider_config.json` | 智谱（Z.ai） |
| 32 | `grok_build` (`grok_build:cli`) | Grok Build CLI | CLI | `~/.grok/config.toml` | xAI |
| 33 | `grok_bot` (`grok_bot:desktop`) | Grok Bot 桌面版 | 桌面版 · 仅账号 | `%LOCALAPPDATA%\\Programs\\Grok Bot` | xAI |
| 34 | `copilot_cli` (`copilot_cli:cli`) | GitHub Copilot CLI | CLI | `~/.copilot/providers.json` | GitHub |
| 35 | `opencode` (`opencode:cli`) | OpenCode CLI | CLI · 开源 | `~/.config/opencode/opencode.json` | 开源组（社区开源项目） |
| 36 | `opencode_desktop` (`opencode:desktop`) | OpenCode 桌面版 | 桌面版 · 开源 | `~/.config/opencode/opencode.json` | 开源组（社区开源项目） |
| 37 | `opencode_vscode` (`opencode:vscode_ext`) | OpenCode VS Code 插件 | VS Code 插件 · 开源 | `~/.config/opencode/opencode.json` | 开源组（社区开源项目） |
| 38 | `openclaw` (`openclaw:cli`) | OpenClaw CLI | CLI · 开源 | `~/.openclaw/openclaw.json` | 开源组（社区开源项目） |
| 39 | `pi` (`pi:cli`) | Pi Coding Agent CLI | CLI · 开源 | `~/.pi/agent/models.json` | 开源组（社区开源项目） |
| 40 | `omp` (`omp:cli`) | OMP (Oh My Pi) CLI | CLI · 开源 | `~/.omp/agent/models.yml` | 开源组（社区开源项目） |
| 41 | `hermes` (`hermes:cli`) | Hermes Agent CLI | CLI · 开源 | `%LOCALAPPDATA%\\hermes\\config.yaml` | 开源组（社区开源项目） |
| 42 | `ccswitch` (`ccswitch:desktop`) | CC Switch 桌面版 | 桌面版 · 开源 | `~/.cc-switch/cc-switch.db` | 开源组（社区开源项目） |
| 43 | `iflow` (`iflow:cli`) | iFlow CLI（心流） | CLI · 开源 | `~/.iflow/settings.json` | 开源组（社区开源项目） |
| 44 | `crush` (`crush:cli`) | Crush CLI | CLI · 开源 | `~/.config/crush/crush.json` | 开源组（社区开源项目） |

## Groups

| Group | Cards |
|---|---:|
| Anthropic | 3 |
| OpenAI | 4 |
| Google | 4 |
| Moonshot AI（Kimi） | 3 |
| 腾讯（Tencent） | 6 |
| 阿里巴巴 | 6 |
| DeepSeek（深度求索） | 3 |
| MiniMax | 1 |
| 智谱（Z.ai） | 1 |
| xAI | 2 |
| GitHub | 1 |
| 开源组（社区开源项目） | 10 |

## Official-account-only cards

- `codebuddy_vs` (CodeBuddy Visual Studio extension, VS 2022 17.x only) and `grok_bot` (Grok Bot Desktop) authenticate against vendor cloud accounts and do not accept local third-party API keys.
- Import safely skips them with zero file writes, bulk selection skips them automatically, and the pencil rule editor is disabled. Install, update, uninstall, Launch, Restart and version badges still work.

## How installation is detected

A card is **Installed** only when a real program, package or extension exists — never merely because a config folder exists:

- **CLI cards:** find the executable / shim on the process PATH, user registry PATH, recorded directories and card default directories. npm editions require a `.cmd/.bat/.ps1` shim or a matching `node_modules/<pkg>` directory so native binaries with the same name are not mistaken for npm packages.
- **Desktop cards:** match Windows Uninstall registry entries (`DisplayName` + uninstall string, distinguishing CN/ international and NEXT/stable editions) or MSIX packages (`WindowsApps` / `Packages`, excluding `*PrimaryRuntime` packages). Version and install directory come from the registry or package manifest.
- **Extension cards:** scan VS Code extension directories (respecting `VSCODE_EXTENSIONS`, ignoring `.obsolete`) or `extension.vsixmanifest` under every Visual Studio instance.

## Multi-copy and multi-version resolution

- **Desktop registry:** all matching uninstall entries are compared by effective version; card state and version probe share the same highest-version entry so the displayed directory matches the displayed version.
- **CLI:** candidates from recorded directories, default directory, all effective PATH directories and `%APPDATA%\npm` are deduplicated by install root. npm versions are read from `package.json`; native CLIs run `--version` (capped at 16 probes). The highest non-empty version wins; pre/post-install version checks are scoped to the target install directory so another copy on the machine cannot overwrite the record.
- **MSIX / VS Code / VS extensions / portable tools (CC Switch, CodeBuddy native, OpenCode Desktop):** highest version across all valid roots and instances.
- **WorkBuddy:** versioned hot-update layout (`versions\<version>\WorkBuddy-app.exe`) is scanned so a stale root launcher / registry `DisplayVersion` cannot report an old version.

## Install channels

- **npm CLIs:** official npm package with a portable Node 22 fallback and dual registry (npmjs / npmmirror) support.
- **Windows installers:** NSIS (`/S /currentuser`), Inno Setup (`/VERYSILENT`), MSIX and winget NSIS packages, with SHA256/SHA512 verification from upstream `SHA256SUMS.txt` or `checksums.txt` where published.
- **Editor extensions:** Visual Studio Marketplace VSIX download installed via `code --install-extension` or `VSIXInstaller.exe`.
- **DSH editions:** `dsh_next` uses the official site `channel=next` redirect and `dsh_desktop` uses the default stable redirect, then downloads the matching GitHub `anywhere-labs/dsh-desktop` release asset with `SHA256SUMS.txt` verification. All three DSH cards share `~/.dsh` config but have isolated registry matching and install directories.
- **Uninstall:** removes only the program / extension and this app's install record; never deletes your config directory or API credentials.

For detailed Chinese write-format notes per adapter, see [详细指南（中文）](GUIDE.zh-CN.md).
