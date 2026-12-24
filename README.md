# Evanone Connect

把 evanone 的 API Key 一键接入本机 AI 编程工具的 Windows 桌面应用（Tauri 2 + Rust + 原生前端）。
支持**登录 evanone 本站账号**自动取 Key，也支持**手动粘贴第三方 Key**；自动识别 **CLI 与桌面版** 并写入各自配置文件；可从接口**自动拉取模型列表并勾选启用 / 停用**；写入前自动备份，可一键回滚。

> 仓库：http://127.0.0.1:3000/lxy798132784/evanone-connect

## 能力一览

### 0. 界面布局（参考 cc-switch / Codex++）
- **左侧固定步骤栏 + 右侧单工作区 + 底部固定操作栏**：依次分为「连接与 Key」「模型列表」「目标应用」「高级设置」「导入记录」五个面板，同一时间只展示一个任务，不再上下堆叠长页；「预览并导入」常驻窗口底部，随时可点。
- **目标应用紧凑卡片**：默认展示「已安装」应用（可切「全部 / 已选」），带各品牌官方 Logo（本地内置 SVG/PNG，离线可用）、CLI / 桌面版形态标签；支持按名称搜索、「勾选已安装 / 清空」，长描述与写入路径收进卡片悬停提示；每张卡片右上角有「编辑」铅笔按钮。
- **官网一键跳转（推广 evanone 中转站）**：顶栏常驻 `evanone.com ↗` 胶囊按钮、左侧栏底部 `evanone 中转站` 推广卡（「访问 evanone.com」）、「连接与 Key」页内的「打开官网 / 注册领取 Key」入口；点击后由 Rust 调用系统默认浏览器打开当前站点地址（仅允许 http/https），不在应用内 WebView 跳转，也不影响已选应用。
- **模型列表工具条**：支持按名称搜索、「只看已启用」、「全部启用 / 全部停用」。
- **双主题**：默认 Dark Lab 深色，左侧栏底部按钮可切换 Warm Paper 浅色并记忆；窗口默认 `1180×820`（最小 `980×700`），窄屏自动折叠为图标栏或顶部横向标签。

### 1. 连接方式
- **账号登录本站**：填站点地址（默认 `https://evanone.com`）、账号、密码 → 调 New API / One API 体系的 `POST /api/user/login`，再读 `GET /api/user/self` 与 `GET /api/token/`，展示用户名、余额、账号下的 API Key 列表（打码展示 `sk-e••••9f2c`），选中即用。密码不保存，Access Token 只在内存中。登录后出现「退出登录」按钮（登录按钮变为「重新登录」）：点击退出会立即清空内存中的 Access Token 与全部明文 Key、隐藏账号与 Key 面板，可重新登录或切回手动粘贴 Key。
- **手动粘贴 Key**：第三方 Key + 自定义 Anthropic / OpenAI 接口地址，和 v0.1 一样可用；勾选「记住 Key」才会明文落盘。
- 登录成功后自动拉取一次模型列表；站点接口异常时会给出明确提示并建议改用手动模式。

### 2. 模型列表（自动获取 + 勾选启用）
- 点「获取模型列表」：先请求 `GET {OpenAI 地址}/models`（Bearer），失败再回退 `GET {Anthropic 地址}/v1/models`（同时带 `x-api-key` 与 Bearer）。
- 模型以胶囊展示，点一下停用（划掉）/再点启用；停用集合保存在本机设置里。
- 启用结果会被各适配器消费：
  - **OpenCode**：`providers.evanone.models` 只写入启用的模型，并设 `model = evanone/<首个启用模型>`；
  - **Claude 桌面版**：`inferenceModels` 只写入启用的模型；
  - **Claude Code**：高级设置里的模型映射输入框带下拉候选（来自启用模型），可一键填入；
  - **Codex**：`model` 自动对齐启用模型（优先使用你填的 `codex_model`，否则取首个启用模型）；按启用模型克隆 Codex 原生 Responses 模板生成 `~/.codex/evanone-model-catalog.json`（含 Codex 必需的 `base_instructions`、`shell_type = "shell_command"`、`supported_reasoning_levels` 等），并在 `config.toml` 写 `model_catalog_json = "evanone-model-catalog.json"`；若 `model_catalog_json` 已指向你的自定义目录则保持不动并提示；
  - **CC Switch**：Claude / Codex 两行供应商的模型配置跟随当前选择。

### 2.5 自定义写入位置与内容（每应用「编辑」+ JSON 实时预览）
- 每张目标卡片右上角的铅笔按钮打开「编辑写入规则」弹窗（点击编辑不会勾选/取消勾选卡片）。
- **自定义写入位置**：可直接修改目标文件路径，支持 `~`、`%LOCALAPPDATA%` 等环境变量与相对路径（相对主目录解析）；CC Switch 支持自定义 SQLite 数据库路径。
- **自定义写入内容（JSON / TOML / YAML / 文本）**：默认预填内置适配器生成的完整目标内容（已包含原文件原有配置），可切换「整文件写入」或「片段合并」（合并到原文件，保留其余字段与 TOML 注释；合并模式下字段设为 `null` 表示删除该字段，`.env`/文本按 `KEY=VALUE` 行合并）。支持多文件条目（添加/移除文件），以及点击插入 `{{key}}`、`{{base_anthropic}}`、`{{base_openai}}`、`{{model}}`、`{{models_json}}` 等占位变量。
- **实时写入预览**：编辑后自动在右侧生成预览（也可点「刷新预览」），展示写入前/后切换、完整合并后的文件内容（Key 自动打码）与字段级变更表；JSON/TOML/YAML 语法错误或未选择合法路径时显示具体报错并阻止保存，避免写入损坏配置。
- **与导入/备份/回滚完全打通**：规则保存在本机 `settings.json` 的 `target_overrides`；全局「预览并导入」与「确认写入」自动应用已启用的自定义规则，同样走原子写、自动备份事务与「导入记录」一键回滚。卡片会显示「自定义」徽标，可随时在弹窗左下角「恢复默认适配器」。


### 2.6 一键安装与无感更新（Desktop / CLI 区分 + 自定义目录）
- **卡片入口**：每张目标卡片新增「安装」按钮；已安装的应用额外提供主色「更新」按钮（已装 CLI 还想装桌面版时也可继续点「安装」选择其它端）。点击按钮不会切换卡片勾选状态，也不受「尚未填写 Key」限制。
- **区分版本形态**：当应用同时有 CLI 与 Desktop（Codex、CodeBuddy、Antigravity、Kimi Code 等），或存在国际/国内双 CLI（Qoder）时，弹窗会列出每个版本形态（带 `CLI` / `桌面版` 徽标）、本机已装版本、最新版本与「有新版本」标记；已安装项默认预填检测到的实际安装位置，方便原地覆盖更新。独立成卡的产品（Claude Code CLI 与 Claude 桌面版）各自在自己卡片内安装/更新。
- **自定义安装目录与浏览选择**：支持直接输入绝对路径（支持 `~`、`%LOCALAPPDATA%`、中文与空格）或点「浏览…」弹出系统文件夹选择窗口；MSIX 应用（Claude 桌面版、Codex 桌面版）由 Windows 统一托管到系统目录，界面会明确说明不支持自定义路径。
- **默认最新版 + 全程无感静默**：默认解析并安装各官方源最新稳定版，全程隐藏窗口/静默参数执行，不弹安装向导：
  - 原生二进制直装（免 Node、支持任意目录、SHA256/SHA512 校验）：Claude Code、Codex CLI、OpenCode、Kimi Code CLI、Antigravity CLI；
  - 官方脚本静默模式：MCode（`MCODE_INSTALL_DIR` + npmmirror 选项）、Hermes（`install.ps1 -NonInteractive -NoGatewayService -SkipBrowser`，不装后台常驻服务与浏览器）、OMP（`install.ps1 -Binary`）；
  - npm 官方包（内置便携 Node 22 LTS 兜底，无需用户本机预装 Node）：Gemini CLI、OpenClaw、DSH、Copilot CLI、Pi、Grok Build、CodeBuddy CLI、Qoder CLI 国际/国内版；优先 `registry.npmjs.org` 与勾选后的 `registry.npmmirror.com` 双向自动回退重试；
  - Desktop 桌面版：winget 官方清单元数据解析直链（本机无 `winget.exe` 也可安装，HTML 目录 + raw YAML 解析，不受 GitHub API 匿名限流影响）+ NSIS `/S /currentuser /D=`、Inno `/VERYSILENT`、MSIX `Add-AppxPackage -ForceApplicationShutdown`；CC Switch 使用官方便携 ZIP 原地覆盖；Antigravity / ZCode 从官方下载页实时解析最新安装包。
- **国内镜像加速开关**：弹窗内可勾选镜像加速（npm 与便携 Node 优先 npmmirror），官方源失败时也会自动回退重试；下载与执行自动继承 Windows 系统代理（无需手动配置环境变量）。
- **后台任务与进度体验**：安装任务在 Rust 后台线程执行，弹窗实时显示进度条、下载体积与滚动日志；关闭弹窗不会中断任务，卡片上显示安装中状态并可随时「查看进度」。完成后自动重新探测并勾选该应用（可直接点「立即去导入配置」），失败给出错误原因与日志尾部并支持「返回修改 / 重试」。
- **安装记录持久化**：独立记录在应用数据目录 `tool_installs.json`（与 `settings.json` 分离，前端保存设置不会覆盖），用于自定义目录的后续识别与原地更新。
- **兼容性提示**：Kimi Code 桌面版 / Qoder IDE 桌面版安装弹窗内会注明「本工具的配置写入面向 CLI 配置文件」，避免误以为 IDE 桌面端配置路径与 CLI 相同。

### 3. 支持的客户端（自动探测 → 自动写入，无需手动找路径）

本机已支持 **20 个**：

| 应用 | 形态 | 写入位置 | 写入内容 |
|---|---|---|---|
| Claude Code | CLI | `~/.claude/settings.json` | `env.ANTHROPIC_BASE_URL` / `ANTHROPIC_AUTH_TOKEN` + 可选模型映射；移除冲突的 `ANTHROPIC_API_KEY`；保留 `permissions`/`hooks`/MCP |
| Claude 桌面版 | 桌面版（3p 第三方推理） | `%LOCALAPPDATA%\Claude-3p\claude_desktop_config.json`、`configLibrary\<id>.json`、`_meta.json` | 确保 `deploymentMode = "3p"`；新增/更新名为 `Evanone` 的 gateway 配置（`inferenceGatewayBaseUrl` / `inferenceGatewayApiKey` / `inferenceModels` = 启用模型）；`_meta.json` 登记并指向它，保留其它条目 |
| Codex | CLI / 桌面版 / Codex++（共用） | `~/.codex/config.toml` + `auth.json` + `evanone-model-catalog.json` | `model_provider = "evanone"`、`model`、`model_catalog_json`、`[model_providers.evanone]`（`base_url` / `wire_api = "responses"` / `requires_openai_auth = true`）；`auth.json` 的 `OPENAI_API_KEY`；按启用模型生成完整目录（含 `base_instructions`）；`toml_edit` 就地改，注释与 MCP 保留 |
| OpenCode | CLI | `~/.config/opencode/opencode.json(c)` | v2 `providers.evanone`（`anthropic-compatible`、`settings.baseURL`、`settings.apiKey`、`models` = 启用模型）+ 顶层 `model`；v1 回退 `provider` + `npm` |
| CC Switch | 桌面版 | `~/.cc-switch/cc-switch.db`（SQLite） | 新增/更新 `evanone-claude`、`evanone-codex` 两行（`is_current` 保持 0）；表结构校验 + `VACUUM INTO` 快照 + SQL undo |
| Gemini CLI | CLI | `~/.gemini/.env` | `GEMINI_API_KEY`、`GOOGLE_GEMINI_BASE_URL`、`GEMINI_MODEL`（合并已有 `.env`，其余变量逐行保留） |
| WorkBuddy | 桌面版 | `~/.workbuddy/models.json`（可用 `WORKBUDDY_CONFIG_DIR` 覆盖） | 每个启用模型一条 `{id, name, vendor, url, apiKey, supportsToolCall, supportsImages, supportsReasoning, useCustomProtocol, ccSwitchProviderId}`；兼容顶层数组（本机实测格式）与 `{models, availableModels}` 对象两种形态；只动 `ccSwitchProviderId = "evanone"` 的条目 |
| CodeBuddy | 桌面版 / CLI | `~/.codebuddy/models.json`（可用 `CODEBUDDY_CONFIG_DIR` 覆盖） | 同上；`url` 写 `{base_openai}/chat/completions`；`availableModels` 非空时自动追加 |
| OpenClaw | CLI | `~/.openclaw/openclaw.json`（JSON5） | `models.providers.evanone`（`baseUrl` / `apiKey` / `api = "openai-completions"` / `models`）+ `agents.defaults.model.primary = "evanone/<首个启用模型>"`；写回标准 JSON（注释丢失会提示并备份） |
| Hermes | CLI | `%LOCALAPPDATA%\hermes\config.yaml` | `model.provider = "evanone"`、`model.default`、`model.base_url`；`custom_providers` 新增/更新 `Evanone`（`base_url` / `api_key` / `model` / `models`）；保留其它 YAML 配置（注释丢失会提示并备份） |
| pi | CLI | `~/.pi/agent/models.json` | `providers.evanone`（`name` / `baseUrl` / `api = "openai-completions"` / `apiKey` / `models`）；只替换自己的 provider，`settings.json` 由 pi 自己管理 |
| Kimi Code | CLI | `~/.kimi-code/config.toml`（`KIMI_CODE_HOME`） | `[providers.evanone]`（`type = "openai"` / `base_url` / `api_key`）+ `[models."evanone/*"]` + `default_model`；`toml_edit` 就地改，保留其他表与注释 |
| ZCode | CLI / 桌面版 | `~/.zcode/v2/provider_config.json` | `providerConfigRules.providerRules` 中 `providerId = "evanone"` 的个人供应商规则（`access.apiKey`、`api.baseUrl`、`personalModelIds` / `modelOrder`）；不写 `providerOrder` 与 `defaultModelSelection` |
| Qoder | CLI（国际版 / 国内版） | `~/.qoder/settings.json` 与 `~/.qoder-cn/settings.json`（自动识别已装版本，可同时写） | `providers.evanone`（`openai-compatible` / `protocol = "openai"` / `authType = "bearer"` / `baseUrl` / `apiKey` / `models`）；不改用户已选的默认模型 |
| Grok Build | CLI | `~/.grok/config.toml` | `[models].default` + 每个启用模型一条 `[model."evanone/<模型>"]`（`model` / `base_url` / `name` / `api_key` / `api_backend = "responses"` / `context_window`） |
| DeepSeek Harness | CLI / 桌面版 | `~/.dsh/.credentials.yaml` + `profiles/*/cordis.patch.yml` | Key 存 `refs.EVANONE_CONNECT_API_KEY`，各 profile 的 `llm-pi-ai` 补丁新增 `providers.evanone`（只按变量名引用 Key）；遇到 YAML 锚点/标签会拒绝写入 |
| Antigravity | CLI / 桌面版 | `~/.gemini/config/config.json` | Enterprise Gateway：`gateway.enabled = true`、`url`（去掉 `/v1` 尾段）、`apiKey`、`wireProtocol = "openai"` 及 `models` 列表；启用第三方网关会提示可回滚 |
| Oh My Pi (omp) | CLI | `~/.omp/agent/models.yml`（兼容 `models.yaml`、`PI_CONFIG_DIR`） | `providers.evanone`（`baseUrl` / `api = "openai-completions"` / `apiKey` / `models`）；不动 `config.yml` 的 `modelRoles.default` |
| MCode | CLI | `~/.minimax/config.yaml` | `custom_provider.evanone`（`kind = "custom"` / `api = "openai-completions"` / `options.baseURL` / `apiKey` / `models`）；仅在未另设默认时写 `defaultModel` |
| GitHub Copilot CLI | CLI | `~/.copilot/providers.json`（`COPILOT_HOME` / `COPILOT_PROVIDERS_CONFIG`） | BYOK：`providers` 中 `name = "evanone"` 与 `models` 中 `provider = "evanone"` 条目；严格 JSON，含额外键的条目会被拒绝 |

**安装探测**：配置目录、`PATH` / `%APPDATA%\npm` / `~/.local/bin` 可执行文件、`WindowsApps` / `Packages` 的 MSIX 包（`OpenAI.Codex_*`、`AnthropicPBC.Claude_*`）、开始菜单快捷方式（`Codex++`、`CC Switch`、`WorkBuddy` 等），以及上表列出的环境变量与配置目录；找到的应用默认勾选。

## 安全与不破坏原配置

- **先预览再写入**：`preview_import` 按「字段 / 原值 / 新值」展示，Key 一律打码，确认后才落盘。
- **合并而非覆盖**：只改自己负责的键；Claude 桌面版只增改自己的 `configLibrary` 条目与 `appliedId`，不动别的条目。
- **损坏即跳过**：目标文件不是合法 JSON / TOML / SQLite 时返回错误、不写任何内容。
- **原子写入 + 事务回滚**：临时文件 + rename；每次导入记录在 `%APPDATA%\com.evanone.connect\transactions\<tx>.json`，备份在 `backups\<tx>\`；回滚恢复原文件、删除本次新建的文件、按 SQL undo 撤销 CC Switch 增改。
- **Key 只在本机**：不上传、不写日志；账号密码不落盘；Access Token 仅存内存。
- **数据目录兜底**：优先 `app_data_dir`（`%APPDATA%\com.evanone.connect`），不可写时依次退到 `%LOCALAPPDATA%\com.evanone.connect`、`~/.evanone-connect`、临时目录；设置保存失败会在界面提示一次，不再静默。

## 目录结构

```
evanone-connect/
├─ ui/                     前端（原生 HTML/CSS/JS，withGlobalTauri 调后端）
│  ├─ index.html  style.css  app.js
│  ├─ assets/symbol.svg  fonts/SpaceGrotesk.ttf
├─ src-tauri/
│  ├─ tauri.conf.json      窗口与打包配置（NSIS + WebView2 引导器）
│  ├─ src/
│  │  ├─ lib.rs            Tauri 命令、导入事务、回滚、历史
│  │  ├─ net.rs            站点登录 / Key 列表 / 模型列表拉取（ureq）
│  │  ├─ model.rs          数据结构与 Settings
│  │  ├─ fsutil.rs         原子写、备份、打码、JSONC 去注释
│  │  ├─ toolmgr/           一键安装/更新模块（mod.rs 任务调度与命令、plans.rs 各渠道静默安装器、runtime.rs 代理下载/哈希/ZIP/进程/PATH）
│  │  ├─ adapters/         mod.rs（注册表/探测） + 20 个客户端适配器（见上表）
│  │  ├─ resources/        codex_native_responses_template.json（Codex 目录模板）
│  │  └─ tests.rs          单元/端到端测试 + 4 项联网/本机探测快照（ignored）
│  └─ icons/
├─ dev/                    界面预览生成器（gen_preview.py，模拟后端）与截图
├─ dist/                   打包好的安装包
└─ README.md
```

## 开发与构建

本机 Rust 工具链在 `D:\Rust`（`RUSTUP_HOME=D:\Rust\rustup`，`CARGO_HOME=D:\Rust\cargo`），crates 镜像写在 `D:\Rust\cargo\config.toml`（rsproxy sparse）。

```bash
export PATH="/d/Rust/cargo/bin:$PATH" RUSTUP_HOME='D:/Rust/rustup' CARGO_HOME='D:/Rust/cargo'
cd evanone-connect
npm install
cd src-tauri && cargo test                        # 全部单元/端到端测试
cargo test detect_real_home -- --ignored --nocapture   # 打印本机真实探测结果
cd .. && python dev/gen_preview.py && npx tauri build --bundles nsis
```

产物：`src-tauri/target/release/bundle/nsis/Evanone Connect_0.6.0_x64-setup.exe`（currentUser 安装），并复制到 `dist/`。

- 安装包内嵌 **WebView2 引导器**：目标机器缺 WebView2 时自动联网安装一次（约 2 MB）；Win11 默认自带。要完全离线可把 `webviewInstallMode` 改成 `offlineInstaller`（安装包约 130 MB）。
- 安装位置：`%LOCALAPPDATA%\Evanone Connect\evanone-connect.exe`；设置、备份、记录在 `%APPDATA%\com.evanone.connect\`。
- 打包时若 `github.com` 下载 NSIS 插件失败（当前网络会 502），用 `ghproxy.net` 手动下载 `nsis_tauri_utils-v0.6.1.zip` 解压到 `%LOCALAPPDATA%\tauri` 后再打包。

## 已知限制 / 下一步

- **站点接口已核对（2026-12-25）**：`evanone.com` 为 New API（`v1.0.0-rc.53`），`/api/status` 显示 `server_address=https://api.evanone.com`、`quota_per_unit=500000`（余额换算与默认地址一致）、`password_login_encryption_enabled=false`。`POST /api/user/login` 错误密码返回 HTTP 200 + `{success:false,message}`，与解析逻辑一致；登录 / Key 列表 / 模型拉取同时用本地 Mock 服务器测过。登录成功后的真实返回（access_token 或 session cookie）待用有效账号再确认一次。
- **默认接口地址**：`https://api.evanone.com` 与 `https://api.evanone.com/v1` 为占位默认值，可在「接入地址与模型映射」修改。
- **Claude 桌面版**：只处理 Windows 的 `Claude-3p`（3p 第三方推理）目录；登录态/账号模式（1p）不在本工具范围内。
- **WSL**：只写 Windows 侧配置，WSL 里的 `~/.claude` 需单独配置。
- **代码签名**：尚未签名，首次运行可能出现 SmartScreen 提示。
- **待适配**：暂无；cc-switch 中已调研的 20 个客户端均已完成适配器。
- **Codex 模型目录（model_catalog_json）**：已按 cc-switch 与 Codex++ 做法基于原生 Responses 中性模板生成 `evanone-model-catalog.json`（含 `base_instructions` 等必填字段）；Codex 的 app-server 只在启动时读一次目录，必须完全退出 Codex / Codex++ 再重开才会刷新模型列表。
