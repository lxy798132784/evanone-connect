# Evanone Connect

把 evanone 的 API Key 一键接入本机 AI 编程工具的 Windows 桌面应用（Tauri 2 + Rust + 原生前端）。
用户在应用里粘贴一次 Key，勾选要接入的客户端，确认后自动写入各客户端自己的配置文件；写入前自动备份，可一键回滚。

## 当前支持的客户端

| 客户端 | 写入位置 | 写入内容 |
|---|---|---|
| Claude Code | `~/.claude/settings.json` | `env.ANTHROPIC_BASE_URL`、`env.ANTHROPIC_AUTH_TOKEN`，可选 `ANTHROPIC_MODEL` / `ANTHROPIC_DEFAULT_{OPUS,SONNET,HAIKU}_MODEL`；会移除冲突的 `ANTHROPIC_API_KEY` |
| Codex | `~/.codex/config.toml` + `~/.codex/auth.json` | 顶层 `model_provider = "evanone"`、`[model_providers.evanone]`（`base_url` / `wire_api = "responses"` / `requires_openai_auth = true`），`auth.json` 的 `OPENAI_API_KEY` |
| OpenCode | `~/.config/opencode/opencode.json`（或已有 `.jsonc`） | v2：`providers.evanone`（`@opencode/ai/providers/anthropic-compatible`、`settings.baseURL`、`settings.apiKey`、`models`）+ 顶层 `model`；检测到 v1 时改用 `provider` + `npm` 结构 |
| CC Switch | `~/.cc-switch/cc-switch.db`（SQLite） | `providers` 表新增/更新 `evanone-claude`、`evanone-codex` 两行（`is_current` 保持 0，不抢当前供应商），在 CC Switch 里点启用即可 |

规划中（界面已列出，暂不可勾选）：OpenClaw、Hermes、pi、WorkBuddy、CodeBuddy、Gemini CLI、Codex++。

## 安全与不破坏原配置的设计

- **先预览再写入**：`preview_import` 只计算变更，弹窗里按「字段 / 原值 / 新值」展示，Key 一律打码（如 `sk-e••••9f2c`），确认后才落盘。
- **合并而非覆盖**：Claude Code 只改 `env` 里相关键，`permissions` / `hooks` / MCP 保留；Codex 用 `toml_edit` 就地改，注释、MCP、项目信任列表等原样保留；OpenCode 只替换 `providers.evanone`。
- **损坏即跳过**：目标文件不是合法 JSON/TOML 时返回错误、不写任何内容。
- **原子写入**：同目录临时文件 + rename。
- **事务与回滚**：每次导入生成一个事务（`%APPDATA%\com.evanone.connect\transactions\<tx>.json`），原文件备份在同级 `backups\<tx>\`；回滚时恢复文件、删除本次新建的文件、按 SQL undo 撤销 CC Switch 的增改（新建的行删除、改过的行恢复旧值）。
- **CC Switch 结构校验**：写库前校验 `providers` 表字段是否齐全，缺字段直接报错跳过，避免版本升级后写坏数据；写入前用 `VACUUM INTO` 做一份数据库快照。
- **Key 只在本机**：不上传、不写日志；设置里「记住 Key」默认关闭，开启后明文存在本机 `settings.json`，不勾选则只保存在内存。

## 目录结构

```
evanone-connect/
├─ ui/                     前端（原生 HTML/CSS/JS，经 withGlobalTauri 调用后端）
│  ├─ index.html  style.css  app.js
│  ├─ assets/symbol.svg    品牌符号
│  └─ fonts/SpaceGrotesk.ttf
├─ src-tauri/
│  ├─ tauri.conf.json      窗口与打包配置（NSIS + WebView2 引导器）
│  ├─ src/
│  │  ├─ lib.rs            Tauri 命令、导入事务、回滚、历史
│  │  ├─ model.rs          前后端数据结构与 Settings
│  │  ├─ fsutil.rs         原子写、备份、打码、JSONC 去注释
│  │  ├─ adapters/         mod.rs（注册表/检测） claude.rs codex.rs opencode.rs ccswitch.rs
│  │  └─ tests.rs          15 项单元/端到端测试
│  └─ icons/               由 evanone/final/icons/evanone-app-icon-512.png 生成
├─ dev/                    界面预览页（模拟数据，仅供开发查看）
└─ package.json
```

## 开发与构建

本机 Rust 工具链装在 `D:\Rust`（`RUSTUP_HOME=D:\Rust\rustup`，`CARGO_HOME=D:\Rust\cargo`），crates 镜像写在 `D:\Rust\cargo\config.toml`（rsproxy sparse）。

```bash
export PATH="/d/Rust/cargo/bin:$PATH" RUSTUP_HOME='D:/Rust/rustup' CARGO_HOME='D:/Rust/cargo'
cd evanone-connect
npm install
cd src-tauri && cargo test           # 15 项测试
cd .. && npx tauri build --bundles nsis   # 产出安装包
```

产物：`src-tauri/target/release/bundle/nsis/Evanone Connect_0.1.0_x64-setup.exe`（约 3.6 MB，currentUser 安装，NSIS）。
已复制一份到 `dist/Evanone-Connect_0.1.0_x64-setup.exe`。

- 安装包内嵌 **WebView2 引导器**（`embedBootstrapper`）：目标机器没有 WebView2 运行时会自动联网安装（约 2 MB，只需一次）。Win11 基本自带 WebView2，正常不会触发。
- 需要完全离线安装可把 `tauri.conf.json` 的 `webviewInstallMode` 改成 `offlineInstaller`（安装包会增大到约 130 MB，需能访问微软下载源）。
- 安装位置：`%LOCALAPPDATA%\Evanone Connect\evanone-connect.exe`；设置与备份在 `%APPDATA%\com.evanone.connect\`。
- 打包时若 `github.com` 下载 NSIS 插件失败（当前网络环境会 502），可用 `ghproxy.net` 等镜像手动下载 `nsis_tauri_utils-v0.6.1.zip` 解压到 Tauri 缓存（`%LOCALAPPDATA%\tauri`）后再打包。

## 已知限制 / 下一步

- **默认接口地址**：`https://api.evanone.com`（Anthropic）与 `https://api.evanone.com/v1`（OpenAI），在应用「接入地址与模型」里可改；模型名默认为空/可填，请按 evanone 控制台实际模型填写。
- **WSL**：Windows 与 WSL 里的 `~/.claude` 是两份配置，应用只写 Windows 侧；WSL 内需单独配置。
- **CC Switch 运行中**：检测到进程会提示重启 CC Switch 才会显示新供应商。
- **环境变量覆盖**：若 shell 里 export 过 `ANTHROPIC_BASE_URL` 等，会覆盖配置文件，预览时会给出警告。
- **代码签名**：尚未签名，首次运行可能出现 SmartScreen 提示，正式分发需 OV/EV 证书。
- **待适配**：OpenClaw、Hermes、pi、WorkBuddy、CodeBuddy、Gemini CLI、Codex++ 需要逐一定装抓真实配置后补适配器。
- **可热更新的适配规则**：后续可把每个客户端的写入规则抽成 JSON manifest 并支持云端下发，新增客户端不必发版。
