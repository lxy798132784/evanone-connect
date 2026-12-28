<div align="center">
  <img src="src-tauri/icons/128x128.png" alt="Evanone Connect 图标" width="84" />
  <h1>Evanone Connect</h1>
  <p><strong>一个 Windows 桌面应用，统一安装、更新、启动与配置 44 款本地 AI 应用与开发工具。</strong></p>
  <p>覆盖 CLI、桌面客户端与编辑器插件的全生命周期管理，并提供精准、可回滚的 API Key、接口地址与模型配置。</p>
  <p><a href="README.en.md">English</a> · <a href="#快速开始">快速开始</a> · <a href="docs/SUPPORTED-TOOLS.md">支持的工具</a> · <a href="docs/GUIDE.zh-CN.md">详细指南</a></p>
  <p>
    <img src="https://img.shields.io/badge/版本-0.9.1-blue" alt="版本 0.9.1" />
    <img src="https://img.shields.io/badge/平台-Windows%20x64-0078D6" alt="Windows x64" />
    <img src="https://img.shields.io/badge/技术栈-Tauri%202%20%7C%20Rust%20%7C%20原生%20JS-dea584" alt="Tauri 2 + Rust + 原生 JS" />
    <img src="https://img.shields.io/badge/许可证-MIT-green" alt="MIT 许可证" />
    <a href="https://evanone.com"><img src="https://img.shields.io/badge/default%20endpoint-evanone.com-5F64E8" alt="默认接口：evanone.com" /></a>
  </p>
</div>

**一键安装 / 更新** · **启动 / 重启** · **真实已装版本 vs 官方最新版** · **安全卸载** · **先预览、有备份、可回滚**

**密钥只留在本机。** 每次导入都会先预览字段差异、自动备份，并支持一键回滚。

## 关于 EvanOne

[![Evanone Connect × EvanOne 推广横幅](assets/banners/evanone-connect/gradient-1500x500.png)](https://evanone.com)

**默认内置接口：** [EvanOne](https://evanone.com) 是统一 AI API 网关与管理后台。在「连接与 Key」登录 EvanOne 站点，即可拉取模型列表，并把 Key 一次性导入所有勾选的工具；也支持填入任意 OpenAI / Anthropic 兼容中转或官方端点，不绑定单一服务。

<p align="center"><a href="https://evanone.com"><strong>访问 evanone.com →</strong></a></p>

![目标应用面板：44 张独立卡片、本机版本号与启动重启操作](docs/screenshots/targets-dark.png)

## 目录

- [关于 EvanOne](#关于-evanone)
- [解决什么问题](#解决什么问题)
- [核心能力](#核心能力)
- [界面预览](#界面预览)
- [快速开始](#快速开始)
- [支持的工具](#支持的工具)
- [工作原理](#工作原理)
- [Star History](#star-history)
- [安全与隐私](#安全与隐私)
- [文档](#文档)
- [本地开发与构建](#本地开发与构建)
- [已知限制](#已知限制)
- [参与贡献](#参与贡献)
- [许可证](#许可证)

## 解决什么问题

不同 AI 编程 CLI、桌面应用与编辑器插件把供应商配置写在完全不同的位置：`settings.json`、`config.toml`、`.env`、YAML、JSON5，甚至 SQLite 数据库。换一个中转站或模型，往往要手工改十几个文件。

Evanone Connect 不只是配置编辑器，而是管理每个版本的**完整生命周期**：安装、更新、启动、重启、版本检查与安全卸载，再把 API 访问配置安全地写进去。

每个版本都是一张独立的**卡片**：自动探测本机真实安装的客户端，拉取接口提供的模型列表，预览每张卡片的具体改动，只写自己负责的字段，并为每次导入保留备份与撤销记录。默认提供 `evanone.com` 地址，也支持填入任意 OpenAI / Anthropic 兼容中转站或官方服务商。

## 核心能力

- **按卡片管理完整生命周期**：静默安装 / 更新 / 卸载（npm、NSIS、Inno、MSIX、VSIX、原生单文件与 SHA256 校验下载），以及一键「启动 / 重启」；卸载只移除程序本体，绝不删除配置目录与凭据。
- **本机版本与可用更新精准识别**：从注册表、MSIX 包、npm 全局包、编辑器插件与带版本号的目录读取真实已装版本（多副本取最高有效版本），并行比对官方最新版（10 分钟缓存），显示「有新版本 x.y.z」徽标并支持手动刷新。
- **44 张独立版本卡片**：CLI、原生 CLI、桌面版、VS Code 插件、Visual Studio 插件、国际版、国内版各自成卡，安装状态、写入规则与操作按钮互不干扰。
- **三种凭证来源**：登录 New API / One API 体系站点（Access Token 仅存内存）、手动粘贴 Key 并自定义接口地址、或选用内置 20 套服务商模板。
- **先预览、有备份、可回滚**：字段级差异展示且 Key 打码，原子写 + SQLite 快照备份 + 事务记录，「导入记录」一键回滚。
- **每卡可自定义写入规则**：修改目标路径、整文件写入或片段合并、插入 `{{key}}` / `{{base_openai}}` / `{{models_json}}` 等占位符，并实时校验预览。
- **软件自身一键更新**：左下角显示当前版本号并自动检查新版本，更新弹窗内展示完整更新内容，由你选择立即更新或暂不更新；确认后自动下载（带 SHA256 校验）、静默覆盖安装并自动重启。
- **错误明确可见**：运行失败弹出置顶详情窗，附带原因、建议、相关日志与一键复制，不静默失败。

## 界面预览

| | |
|---|---|
| ![浅色主题：凭证来源与接口地址配置](docs/screenshots/connect-light.png) | ![模型列表与启用停用开关](docs/screenshots/models-dark.png) |
| ![已安装版本号与新版本提示徽标](docs/screenshots/versions-dark.png) | ![自定义写入规则与实时差异预览](docs/screenshots/custom-rules-dark.png) |

## 快速开始

**环境要求**：Windows 10/11 x64。安装包已内嵌 WebView2 引导器，无需额外运行时；只有从源码构建才需要 Rust 1.88+ 与 Node.js/npm。

1. **安装**：从 [GitHub Releases](https://github.com/lxy798132784/evanone-connect/releases/latest) 下载 [Evanone.Connect_0.9.1_x64-setup.exe](https://github.com/lxy798132784/evanone-connect/releases/download/v0.9.1/Evanone.Connect_0.9.1_x64-setup.exe) 并运行，默认按当前用户安装到 `%LOCALAPPDATA%\Evanone Connect\`。*安装包暂未代码签名，首次运行可能出现 SmartScreen 提示。*
2. **填入凭证**：在「连接与 Key」登录站点、手动粘贴 Key，或选择服务商模板；勾选「记住 Key」才会明文落盘，否则仅保存在内存。
3. **获取模型**：点「获取模型列表」，点击胶囊启用 / 停用模型；未启用的模型不会写入目标客户端。
4. **选择并导入**：进入「目标应用」，勾选已安装的卡片，点「预览并导入」确认差异后写入；「导入记录」可随时回滚。

启动后若「目标应用」中已安装卡片直接显示本机版本号，即表示探测正常。

## 支持的工具

共 44 张卡片、12 个分组；完整卡片 ID、配置路径与写入格式见 [支持工具明细](docs/SUPPORTED-TOOLS.md)。

| 分组 | 卡片数 | 示例 |
|---|---:|---|
| Anthropic | 3 | Claude Code CLI / VS Code 插件、Claude 桌面版 (3p) |
| OpenAI | 4 | Codex CLI / 桌面版、Codex++、Codex VS Code 插件 |
| Google | 4 | Gemini CLI / Companion 插件、Antigravity CLI / 桌面版 |
| Moonshot AI（Kimi） | 3 | Kimi Code CLI / 桌面版 / VS Code 插件 |
| 腾讯 | 6 | CodeBuddy CLI / 原生版 / 桌面版 / VS Code / VS 插件、WorkBuddy |
| 阿里巴巴 | 6 | Qoder CLI / 桌面版（国际 / 国内）、Qwen Code CLI / VS Code 插件 |
| DeepSeek | 3 | DSH CLI、DSH NEXT 桌面版、原版 DSH Desktop |
| MiniMax | 1 | MCode CLI |
| 智谱（Z.ai） | 1 | ZCode 桌面版 |
| xAI | 2 | Grok Build CLI、Grok Bot 桌面版 |
| GitHub | 1 | GitHub Copilot CLI（BYOK） |
| 开源组 | 10 | OpenCode（CLI/桌面/插件）、OpenClaw、Pi、OMP、Hermes、CC Switch、iFlow、Crush |

其中 **CodeBuddy Visual Studio 插件** 与 **Grok Bot 桌面版** 为**仅官方账号**产品：上游把凭据放在云端，本地不接受第三方 Key / Base URL。这两张卡仍可安装、启动、重启、检查更新与卸载，但导入配置会安全跳过（0 文件写入）。

## 工作原理

![Evanone Connect 全生命周期总览：连接、识别 44 张版本卡片、安装更新、启动重启、配置、回滚与安全卸载](docs/assets/lifecycle.svg)

**Tauri 2** 桌面外壳 + **Rust** 后端（探测、网络、安装器、配置写入）+ **原生 HTML/CSS/JS** 前端，无前端框架与打包器。

| 模块 | 职责 |
|---|---|
| `src-tauri/src/adapters/` | 44 卡注册表、各客户端配置适配器、自定义规则覆盖 |
| `src-tauri/src/toolmgr/` | 安装/更新/卸载计划、启动与重启、版本探测、插件与 MSIX 支持、安全卸载 |
| `src-tauri/src/lib.rs` | Tauri 命令、导入事务、回滚与历史 |
| `src-tauri/src/net.rs` | 站点登录、Key 与模型列表（复用系统代理） |
| `src-tauri/src/fsutil.rs` | 原子写、备份、密钥打码、JSONC 解析 |
| `ui/` | 五步工作区界面、深浅主题、统一错误弹窗 |

设置、备份与事务记录位于 `%APPDATA%\com.evanone.connect\`（不可写时依次回退到 `%LOCALAPPDATA%\com.evanone.connect`、`~/.evanone-connect`、临时目录）。

## Star History

[![Star History Chart](https://api.star-history.com/svg?repos=lxy798132784/evanone-connect&type=Date)](https://star-history.com/#lxy798132784/evanone-connect&Date)

## 安全与隐私

- **本地优先**：凭证仅用于本机配置写入与模型列表请求，不上传遥测服务，也不写入应用日志。
- **最小改动**：只写自己负责的字段并合并进既有 JSON / TOML / YAML / SQLite 配置；目标文件损坏时拒绝写入。
- **默认打码**：预览、错误详情与复制内容包括长 `sk-` 密钥时自动脱敏；密码不落盘，站点 Access Token 仅存内存。
- **卸载不删配置**：移除程序本体时保留用户配置目录与 API 凭据。
- **错误可见**：运行失败弹出置顶详情窗，附带原因、建议、相关日志与一键复制。

漏洞报告方式见 [SECURITY.md](SECURITY.md)。

## 文档

- [支持工具与配置路径](docs/SUPPORTED-TOOLS.md) — 44 张卡片完整对照与探测口径
- [详细使用与实现指南](docs/GUIDE.zh-CN.md) — 连接方式、模型勾选、自定义规则、安装与版本探测细节
- [更新日志 CHANGELOG.md](CHANGELOG.md) — 各版本更新内容（软件内更新弹窗同步读取）
- [CONTRIBUTING.md](CONTRIBUTING.md) — 提 Issue 与 PR 的约定

## 本地开发与构建

```bash
# 环境要求：Rust 1.88+、Node.js 18+、npm
npm install
cd src-tauri && cargo test        # 单元与集成测试
cd ..
python dev/gen_preview.py         # 重新生成界面预览与截图
npm run tauri build -- --bundles nsis
```

NSIS 安装包输出到 `src-tauri/target/release/bundle/nsis/` 并复制到 `dist/`；`dev/` 中另有 5 套浏览器界面验证脚本（`verify_*.py`）。

## 已知限制

- 仅支持 Windows x64；不支持 Linux/macOS，也不处理 WSL 内部配置。
- Claude 桌面版仅适配 Windows 的 `Claude-3p` 第三方推理布局，不含 1p 账号模式。
- Codex 默认写 `wire_api = "responses"`；Codex 26.901+ 已移除 `chat` 支持。
- Codex 仅在启动时读取一次模型目录，需完全退出 Codex / Codex++ 再重开才能刷新模型列表。
- 安装包未签名，首次运行可能出现 SmartScreen 提示。

## 参与贡献

欢迎提交 Issue、新客户端适配建议与 PR。提交 PR 前请先阅读 [CONTRIBUTING.md](CONTRIBUTING.md)；新增适配请先开 Issue 以便核对官方配置 schema。

## 许可证

[MIT](LICENSE) © 2026 Evanone。

各产品名称与商标归其各自所有者所有；Evanone Connect 与这些厂商无隶属或背书关系。
