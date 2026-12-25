# Evanone Connect

把 API Key 一键接入本机 AI 编程工具的 Windows 桌面应用（Tauri 2 + Rust + 原生前端）。
支持**登录 evanone 本站账号**、**手动粘贴 Key（可接任意中转站 / OpenAI 兼容服务商）**、**第三方站点（20 套常见官方供应商与聚合模板，参考 CC Switch / Codex++）** 三种凭证来源；按**厂商 / 开源组**拆分为 **44 张独立版本卡片**（CLI、原生 CLI、桌面版、VS Code 插件、Visual Studio 插件、国际版、国内版各自独立），提供**安装、更新、卸载、打开本地路径**；可从接口**自动拉取模型列表并勾选启用 / 停用**；写入前自动备份，可一键回滚。

> 仓库：http://127.0.0.1:3000/lxy798132784/evanone-connect

## 能力一览

### 0. 界面布局（参考 cc-switch / Codex++）
- **左侧固定步骤栏 + 右侧单工作区 + 底部固定操作栏**：依次分为「连接与 Key」「模型列表」「目标应用」「高级设置」「导入记录」五个面板，同一时间只展示一个任务，不再上下堆叠长页；「预览并导入」常驻窗口底部，随时可点。
- **44 张独立版本卡片与厂商分组**：拆分为 Anthropic、OpenAI、Google、Moonshot AI（Kimi）、腾讯、阿里巴巴（Qoder / Qwen）、DeepSeek、MiniMax、智谱（Z.ai）、xAI、GitHub 与最后的「开源组」共 12 个分组；CLI、原生 CLI、桌面版、编辑器插件、Qoder 国际 CLI / 国内 CLI 各自成卡、独立配置。支持「全部 / 已安装 / 已选」筛选、厂商分组下拉筛选、搜索、「全选本组 / 取消本组」，长描述与写入路径收进卡片悬停提示；每张卡片右上角有「编辑」铅笔按钮（仅官方账号的 `codebuddy_vs`、`grok_bot` 卡无第三方 Key 规则，不开放编辑）。
- **官网一键跳转（推广 evanone 中转站）**：顶栏常驻 `evanone.com ↗` 胶囊按钮、左侧栏底部 `evanone 中转站` 推广卡（「访问 evanone.com」）、「连接与 Key」页内的「打开官网 / 注册领取 Key」入口；点击后由 Rust 调用系统默认浏览器打开当前站点地址（仅允许 http/https），不在应用内 WebView 跳转，也不影响已选应用。
- **模型列表工具条**：支持按名称搜索、「只看已启用」、「全部启用 / 全部停用」。
- **双主题**：默认 Dark Lab 深色，左侧栏底部按钮可切换 Warm Paper 浅色并记忆；窗口默认 `1180×820`（最小 `980×700`），窄屏自动折叠为图标栏或顶部横向标签。

### 1. 连接方式
- **账号登录本站**：填站点地址（默认 `https://evanone.com`）、账号、密码 → 调 New API / One API 体系的 `POST /api/user/login`，再读 `GET /api/user/self` 与 `GET /api/token/`，展示用户名、余额、账号下的 API Key 列表（打码展示 `sk-e••••9f2c`），选中即用。密码不保存，Access Token 只在内存中。登录后出现「退出登录」按钮（登录按钮变为「重新登录」）：点击退出会立即清空内存中的 Access Token 与全部明文 Key、隐藏账号与 Key 面板，可重新登录或切回手动粘贴 Key。
- **手动粘贴 Key（支持其他中转站 / 服务商）**：可直接修改 **OpenAI 兼容接口地址** 与 **Anthropic 接口地址**，支持「按 OpenAI 地址推导 Anthropic」与一键「恢复本站默认（evanone）」；地址与高级设置双向同步，拉取模型与导入预览/写入都使用新地址；勾选「记住 Key」才会明文落盘。
- **第三方站点（新增独立页签）**：内置 **20 套模板**，分「官方供应商」（OpenAI、Anthropic、Google Gemini、xAI、Groq）、「国内厂商」（DeepSeek、Kimi、Kimi For Coding、智谱 GLM、Z.ai 国际版、阿里云百炼、MiniMax、火山方舟、阶跃星辰）、「聚合与中转」（SiliconFlow、OpenRouter、ModelScope、AiHubMix）与「自定义」（自定义中转站、其他 OpenAI 兼容）四类。点击模板自动填入供应商显示名、OpenAI / Anthropic 接口地址、模型列表接口地址、Codex `wire_api`（`responses` / `chat`）与预置常用模型；模板说明区提供「获取 Key / 官网 ↗」跳转与协议风险提示（Codex 26.901+ 已移除 `chat`）。第三方 Key 独立保存在 `thirdparty_key`（同样遵循「记住 Key」开关），填入 Key 后支持自动防抖拉取模型。

### 2. 模型列表（自动获取 + 勾选启用）
- 点「获取模型列表」（或第三方页「拉取模型列表」）：优先请求显式配置的「模型列表接口地址」，再依次尝试 OpenAI 风格候选地址（Bearer）与 Anthropic 候选地址（`x-api-key` / Bearer）；当 `api_format = gemini`（如 Google Gemini 官方模板）时走原生 `/v1beta/models` 并使用 `x-goog-api-key` 请求头（Key 不出现在 URL 中）。所有请求复用系统代理与超时配置；Key 长度 ≥ 12 时支持 1.5s 防抖自动拉取。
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
- **自定义写入内容（JSON / TOML / YAML / 文本）**：默认预填内置适配器生成的完整目标内容（已包含原文件原有配置），可切换「整文件写入」或「片段合并」（合并到原文件，保留其余字段与 TOML 注释；合并模式下字段设为 `null` 表示删除该字段，`.env`/文本按 `KEY=VALUE` 行合并）。支持多文件条目（添加/移除文件），以及点击插入 `{{key}}`、`{{base_anthropic}}`、`{{base_openai}}`、`{{codex_wire_api}}`、`{{model}}`、`{{models_json}}` 等占位变量（每张卡片的自定义规则以卡片 ID 独立存储，CLI 与桌面版互不覆盖）。
- **实时写入预览**：编辑后自动在右侧生成预览（也可点「刷新预览」），展示写入前/后切换、完整合并后的文件内容（Key 自动打码）与字段级变更表；JSON/TOML/YAML 语法错误或未选择合法路径时显示具体报错并阻止保存，避免写入损坏配置。
- **与导入/备份/回滚完全打通**：规则保存在本机 `settings.json` 的 `target_overrides`；全局「预览并导入」与「确认写入」自动应用已启用的自定义规则，同样走原子写、自动备份事务与「导入记录」一键回滚。卡片会显示「自定义」徽标，可随时在弹窗左下角「恢复默认适配器」。


### 2.6 独立版本管理：安装 / 更新 / 卸载 / 打开本地路径（v0.8）
- **一个卡片只对应一个独立版本**：44 张卡片与后端 `(app_id, edition_id)` 一一对应（如 `codex` = Codex CLI、`codex_desktop` = Codex 桌面版；`qoder` = Qoder CLI 国际版、`qoder_cn` = Qoder CLI 国内版、`qoder_desktop` = Qoder IDE 国际桌面版、`qoder_cn_desktop` = Qoder CN IDE 国内桌面版）。安装/更新弹窗只列出当前卡片这一个版本（查询传入 `editionId`），不会把不同版本放在一起切换或互相覆盖。
- **四按钮状态矩阵（启用 / 禁用 / 真实隐藏）**：
  - 未安装且无运行任务：`安装` 显示可用、`更新` 隐藏、`卸载` 显示禁用、`打开本地路径` 显示禁用；
  - 已安装且无运行任务：`安装` 隐藏、`更新` 显示可用、`卸载` 显示可用、`打开本地路径` 显示可用；
  - 任务运行中：未安装时 `安装` 显示禁用，已安装时 `安装` 隐藏但 `更新` 显示禁用；`卸载` 与 `打开本地路径` 均禁用；卡片额外显示实时进度条与「查看进度」按钮。
- **自定义安装目录与镜像加速**：支持输入绝对路径或「浏览…」选择目录、`~` / `%LOCALAPPDATA%` 环境变量、中文与空格；MSIX 版本（Claude 桌面版、Codex 桌面版）与编辑器插件（VS Code / Visual Studio）明确提示由系统或宿主编辑器目录托管、不支持自定义目录；弹窗保留「国内镜像加速（npmmirror）」开关（插件自动隐藏）。
- **v0.8 特殊版本与编辑器插件能力差异**：
  - **6 张 VS Code 插件卡**（CodeBuddy、Claude Code、Codex / ChatGPT、Gemini CLI Companion、Kimi Code、OpenCode）：通过官方 Visual Studio Marketplace 查询最新版本并下载 VSIX 直链（识别 `Microsoft.VisualStudio.Services.VSIXPackage` 资源，兼容 gzip 包），调用编辑器自带 `code --install-extension` / `--uninstall-extension` 安装与卸载；纯文件系统扫描 `~/.vscode/extensions/<id>-*`（含 `VSCODE_EXTENSIONS`，排除 `.obsolete` 并读取 `package.json` 最高版本），不依赖 PATH；找不到 `code` CLI 时禁用开始按钮并给出提示。插件 Key 写入对应 CLI 的既有配置文件，导入后可独立勾选管理。
  - **CodeBuddy Visual Studio 插件卡（`codebuddy_vs`）**：官方 VSIX 仅兼容 **Visual Studio 2022（17.x，`[17.0, 18.0)`），不支持 Visual Studio 2026（18.x）**。安装弹窗用 `vswhere` 列出本机全部 VS 实例并禁用不兼容项；安装/卸载前检测 `devenv.exe`，Visual Studio 运行中时拒绝执行并提示关闭（卸载只卸载该扩展，绝不动 VS 本体）。**该插件只支持官方账号登录、不支持写第三方中转 Key**：卡片不提供铅笔编辑，「全选本组 / 勾选已安装 / 安装完成自动勾选」都会跳过它；若手动勾选并导入，适配器返回空文件计划（0 写入）并提示「仅支持官方账号登录」，绝不污染配置。
  - **CodeBuddy CLI 原生版（`codebuddy_native`）**：直接从官方 COS 下载原生 `codebuddy.exe`（校验 `checksums.txt` SHA256）到独立目录 `%LOCALAPPDATA%\codebuddy\bin` 并写入标记文件；探测与卸载只查记录/默认目录，不走 PATH 查找 npm 版，npm 卡也不会把原生 `.exe` 误判为 npm 包。
  - **OpenCode 桌面版（`opencode_desktop`）与 Qoder CN IDE 国内桌面版（`qoder_cn_desktop`）**：前者从官方更新接口重定向解析版本并静默安装（`--silent`），后者从阿里云 OSS 下载 `QoderCNIDEUserSetup-x64.exe` 走 Inno `/VERYSILENT` 安装；国内/国际 Qoder 通过注册表 DisplayName（`Qoder CN` 互斥）与配置目录（`~/.qoder-cn` / `~/.qoder`）严格隔离。
- **全程无感静默与后台任务**：原生二进制（SHA256/SHA512 校验）、npm（内置便携 Node 22 兜底 + 双源回退）、NSIS `/S` / Inno `/VERYSILENT` / MSIX / VSIX 静默安装；关闭弹窗后台继续，卡片与任务严格按 `(app_id, edition_id)` 匹配（Codex 桌面版安装不会影响 Codex CLI 卡片按钮）；完成后自动重新检测并更新安装位置与版本号（可安全导入的卡自动勾选对应卡片，纯账号卡不自动勾选），失败给出原因并支持重试。卸载成功的卡片自动取消勾选。
- **安全卸载（参考 cc-switch）**：**只移除程序本体、插件、启动器与本工具安装记录，绝不删除用户配置目录与 API 配置**（弹窗明确列出将保留的配置路径）。MSIX 走 `Remove-AppxPackage`；MSI 走 `msiexec /x {GUID} /qn /norestart`；NSIS/Inno 补静默参数并轮询等待注册表卸载项消失；VS Code 插件调用 `code --uninstall-extension` 并仅清理属于该扩展 ID 的残留目录；VS 插件调用 `VSIXInstaller.exe /quiet /uninstall:<id>`；npm 优先用已有 Node 执行 `npm uninstall -g --prefix <目录> --ignore-scripts`，再精确清理属于该包的包目录与 shim（绝不整删共享 prefix，也不为卸载下载新 Node）；原生单文件只删对应 `.exe` 与 `.evanone-bak-*` 残留。仅当目录清空且归属本工具时才移除目录并精确清理用户 PATH 对应项（严格保护盘符根目录、Windows、Program Files、通用 `tools`/`bin` 等路径，并广播 `WM_SETTINGCHANGE`）。
- **打开本地路径**：优先打开程序安装位置（MSIX 取系统包 `InstallLocation`、桌面版取注册表/安装记录目录、插件取扩展安装目录），没有则回退打开配置目录（不存在时自动创建），通过系统资源管理器 `explorer.exe` 打开。

### 2.7 运行错误弹窗与异常反馈（v0.8.1）

凡是运行操作出错，不再只依赖一闪而过的 toast 或隐藏日志，而是弹出**独立置顶的错误详情弹窗**（应用内 `#errorOverlay`，层级高于通用 `#overlay`）：

- **不吞掉底层窗口**：错误弹窗叠加在安装进度、导入预览/结果或规则编辑弹窗之上。点击「关闭 / 我知道了」、点击遮罩或按 `Esc` 只关闭错误弹窗本身（`Esc` 在捕获阶段拦截，即使正处于 `busy` 状态也不会误关底层进度窗口）。
- **弹窗内有什么**：
  - 出错对象与发生时间标签、完整错误详情（自动去掉多余 `Error:` 前缀，并对 `sk-` 长密钥自动打码防泄露）；
  - 按错误关键词智能匹配的**处理建议**（网络超时/代理、程序或编辑器占用锁定、权限不足/UAC、JSON/TOML/YAML 语法错误、路径无效或磁盘空间等）；
  - 任务类错误附带**可折叠的最近相关日志（最多 30 行）**；
  - **一键复制错误详情**（含对象、时间、详情、建议与日志，剪贴板不可用时自动回退兼容复制）与场景操作按钮（如「查看日志详情」「重试查询」「再试一次」「回滚本次导入」「我知道了」）。
- **覆盖哪些运行错误**：
  - **安装 / 更新 / 卸载**：查询版本或安装信息失败、创建任务失败（含 VS 实例不兼容、`devenv.exe` 运行中等）、执行阶段失败（网络超时、下载校验失败、权限被拒、卸载器异常等）；即使用户中途关闭了进度弹窗，**后台任务失败**也会被 2.5s 全局任务轮询捕获并弹出错误弹窗，点「查看日志详情」可直接打开该任务的结果与完整日志进行重试。失败任务的对应卡片下方还会显示「上次安装/更新/卸载失败 · 点击查看原因」入口（后续新任务成功后自动消失）。
  - **导入配置与回滚**：生成预览异常、目标文件损坏或自定义计划校验失败（`plan.ok = false`）、写入抛错中止、**部分应用写入失败 / 部分回滚失败**（结果弹窗照常展示各应用状态，上方错误弹窗列出失败应用与原因并提供「回滚本次导入」按钮）。
  - **连接与模型**：账号登录失败、手动点击「获取模型列表 / 拉取模型列表」失败。
  - **自定义写入规则**：点击「保存并启用自定义」时语法/路径校验未通过、保存失败、恢复默认适配器失败、载入/重载模板失败（编辑器内实时打字预览的语法提示仍保持内联红框，不边打字边弹窗）。
  - **本机与系统操作**：打开本地路径失败、选择安装目录失败、打开外部浏览器链接失败、启动读取设置失败（降级使用默认设置并明确告知）、本机应用检测失败、读取导入记录失败。
  - **程序级未预期异常**：全局 `error` 与 `unhandledrejection` 监听捕获前端未处理的脚本错误或异步 Promise 异常并弹窗提示（忽略浏览器常见的 `ResizeObserver loop` 噪声）。
- **队列与防轰炸去重**：相同「标题 + 出错对象 + 错误内容」在 **5 秒内自动去重**；当错误弹窗已打开时又有新的不同错误发生，会进入队列（最多 5 条）依次展示，不会互相覆盖丢失。
- **防打扰例外（仅 toast / 内联提示，不频繁弹模态框）**：输入 Key 过程中 1.5s 防抖触发的**自动拉取模型**失败（仅 toast，手动点按钮必弹窗）；后台自动保存设置失败（在连续失败期间只弹一次提示不会持久化，成功保存后重置标记，不会每次敲字都弹）；第三方模板预设列表加载失败（仅 toast）；单次任务状态轮询网络抖动（下一轮自动恢复）。
- **出错时的数据安全承诺**：卸载失败不会删除个人配置；导入写入异常会中止后续覆盖并保留自动备份与事务记录，可通过错误弹窗或「导入记录」一键回滚；`codebuddy_vs` 等纯账号版本仍保持零写入。

### 2.8 一键启动与重启（v0.8.3）

已安装的卡片上方新增「**启动** / **重启**」操作行，写入配置后可直接让目标程序加载新 Key、接口地址与模型目录，无需去桌面或开始菜单手动找入口：

- **桌面版应用**：自动从注册表卸载项（清理 `DisplayIcon` 的 `,0` 后缀、排除 `uninstall`/`unins`/`setup`/`update`/`卸载` 等辅助程序，并按应用关键字择优）、本工具安装记录与默认目录定位主 `.exe`；Claude 桌面版与 Codex 桌面版等 MSIX 应用解析 `AppxManifest.xml` 的 `Application Id` 与 PackageFamilyName 得到完整 AUMID，经 `explorer.exe shell:AppsFolder\<AUMID>` 启动。
  - **重启**会先弹出确认框，随后对相关进程先调用 `CloseMainWindow()` 正常关闭窗口（最多等待 6 秒），超时未退出的再强制结束；排除本工具自身 PID，关闭完成后自动重新拉起。原未运行时则直接启动并提示。
- **CLI 命令行工具**：在**新的终端窗口**中执行对应命令（将命中的 bin 目录临时置于子进程 PATH 首位，兼容自定义安装目录与 CodeBuddy 原生版）。
  - **CLI 重启**同样会弹确认框，语义为「新开一个干净会话」：直接打开新的交互终端窗口，**不强制结束你已有的终端窗口或标签页**（避免误关同一终端里的其他工作），旧会话确认后手动关闭即可。
- **VS Code 插件（6 张）与 CodeBuddy VS 插件**：「启动」打开宿主编辑器（定位 `Code.exe` 或 `code` 命令、按兼容版本选择 VS 2022 的 `devenv.exe`）；「重启」关闭并重新打开宿主编辑器以完整重载扩展。因会关闭所有编辑器窗口，确认框明确提醒先保存代码。
- **与安装/卸载任务及错误弹窗联动**：安装/更新/卸载任务运行期间「启动 / 重启」按钮禁用；启动或重启失败会走 v0.8.1 统一置顶错误弹窗（含密钥脱敏、原因与排查建议），不会只弹一闪而过的提示。

### 2.9 卡片版本号与可用更新提示（v0.8.4，参考 CC Switch）

参考 **CC Switch（Apps 页）** 的版本展示方式（`当前版本号` + 下方/旁边的 `有新版本 x.y.z`），目标应用卡片现在直接标明本机版本与可用更新：

- **已安装卡片**：状态行下方以等宽字体显示当前已安装版本号（如 `v2.9.15`、`v5.12.2`），版本号来自注册表 `DisplayVersion`、AppX 包版本、扩展 `package.json`/`vsixmanifest` 或程序 `--version`（npm 包直接读 `package.json` 秒回），与安装弹窗内的「本机版本」口径一致。
- **有更新时同时展示新版本号**：当官方最新版本高于本机版本时，在版本号旁显示暖色徽标 `有新版本 vX.Y.Z`，同时下方「**更新**」按钮变为高亮琥珀色并附带目标版本提示（悬停可见 `当前 → 新版本`），底部统计行同步汇总「N 个有新版本可更新」。
- **已是最新 / 版本未知 / 未安装**：
  - 本机版本已不低于官方版本：只显示当前版本号，不显示多余的新版本行（MSIX 应用沿用主版本一致保护，避免不同编号体系误报更新）。
  - 个别工具未公开本地版本号（如部分绿色版）：回退为「版本号暂未获取」/已安装状态，不会误报有更新。
  - **未安装卡片不显示版本行**，也不为未安装卡片发起最新版网络查询，保持卡片紧凑。
- **性能与刷新机制**：后端 `toolmgr/versions.rs` 使用最多 6 个并行工作线程批量探测，仅对**已安装**卡片联网查询官方最新版本（npm、winget-pkgs 清单、GitHub Release 重定向、扩展市场等），并对最新版本结果做 **10 分钟内存缓存**；前端通过局部 DOM 更新填充版本号，不会整屏重排或打断勾选。
- **自动与手动刷新**：启动初始化后自动后台探测一次，切回「目标应用」页超过 5 分钟自动重查；安装/更新/卸载任务完成后自动重查本机版本。工具栏新增「**刷新版本**」按钮可随时手动强制重查官方最新版本；手动刷新失败弹出统一错误弹窗（带密钥脱敏与「重试检查」按钮），自动后台刷新失败静默降级、保留已显示的本机版本。

### 2.10 Grok Bot、DSH 三形态拆卡与新 CLI 工具（v0.8.5）

- **Grok Bot 桌面版（`grok_bot`）**：接入 xAI 官方 AI 队友客户端（winget `xAI.GrokBot` NSIS 包，支持自定义安装目录、静默安装/更新/卸载、启动/重启、当前版本与「有新版本」提示）。**注意产品形态差异**：Grok Bot 的 Bot 运行在**云端电脑**上，凭据保存在云端 Vault / Secrets，仅支持登录官方（Grok / xAI）账号，不支持本地写入第三方 API Key / Base URL。因此它与 CodeBuddy VS 插件一样按「仅官方账号」卡处理：批量「勾选已安装」与分组全选会自动跳过（避免误写无意义文件）、手动点击仍可勾选查看预览（0 处文件修改并提示原因）、铅笔按钮拦截；卸载只移除本机客户端，不影响云端 Bot、账号数据与云端 Vault。需要接第三方 OpenAI 接口时可用同组 `Grok Build CLI` 卡。
- **DSH 拆分为三张独立卡（NEXT / 普通 Desktop / CLI）**：`dsh`（命令行 npm `@deepseek-ai/dsh`）、`dsh_next`（DSH NEXT 新版桌面版）、`dsh_desktop`（官网原版 DSH Desktop）共用 `app_id = "dsh"`，通过独立 `edition_id`（`cli` / `next` / `desktop`）隔离任务与安装记录：
  - **版本解析走官网对应渠道**：只 GET 官网 `https://www.dshdesktop.cn/api/downloads/windows`（带 `fromweb=1`，NEXT 加 `&channel=next`，普通版不带 `channel`）的 `302 Location` 不跟随下载，解析真实包名与版本号（如 `DSH-NEXT-2.0.29-next-x64-Setup.exe` → `2.0.29-next`、`DSH-Desktop-2.0.18-x64-Setup.exe` → `2.0.18`），再拼 GitHub `anywhere-labs/dsh-desktop` 对应 tag（`v<版本>`）下载直链并读取同 Release 的 `SHA256SUMS.txt` 校验哈希。不能用 GitHub `/releases/latest` 推普通版（当前 latest 指向 NEXT），普通版兜底扫描 `releases.atom` 中纯 `x.y.z` 正式 tag。
  - **安装与注册表严格分开**：`DshNextSetup`（默认 `%LOCALAPPDATA%\Programs\DSH NEXT`，注册表匹配 `DSH NEXT*`）与 `DshDesktopSetup`（默认 `...\DSH Desktop`，只匹配 `DSH Desktop*` 且排除 `next`/`beta`）互不串卡；例如本机只装 NEXT 时只有 `dsh_next` 亮「已安装」并显示 `v2.0.29-next`。
  - **配置同源**：CLI、NEXT、普通 Desktop 官方均读取 `DSH_HOME`（默认 `~/.dsh`）的 `.credentials.yaml` 与 `profiles/*/cordis.patch.yml`，因此三张卡的「导入配置」复用同一套 DSH 写入逻辑（各自卡片 ID 预览与自定义规则独立）；桌面版同样支持启动/重启（按各自关键词定位 `DSH NEXT.exe` / `DSH Desktop.exe`，排除卸载器）与保留配置的官方卸载。
- **再调研并新接入 4 张高价值卡（累计 44 张）**：
  - **Qwen Code CLI（`qwen_code`）**：npm `@qwen-code/qwen-code`（命令 `qwen`）。写 `~/.qwen/settings.json` 官方现行 schema：`modelProviders.openai` **裸数组**（每项 `id` / `name` / `baseUrl` / `envKey: "EVANONE_CONNECT_API_KEY"` / `wireApi: "chat-completions"`）+ `env` 存放 Key + `security.auth.selectedType = "openai"` + `model.name` = 首个启用模型。只替换 `envKey` 为本工具环境变量的条目，保留用户其它 OpenAI 兼容模型条目；支持热加载。
  - **Qwen Code VS Code 插件（`qwen_code_vscode`）**：官方扩展 `qwenlm.qwen-code-vscode-ide-companion`，独立 MarketPlace 安装/卸载卡，配置共用 `~/.qwen/settings.json`。
  - **iFlow CLI（心流，`iflow`）**：npm `@iflow-ai/iflow-cli`（命令 `iflow`，官方要求 Node 22+，本工具便携 Node 22 自动兜底）。写 `~/.iflow/settings.json`：`selectedAuthType: "openai-compatible"`、`apiKey`、`baseUrl`、`modelName`（iFlow 启动时读取，导入后提示重启 CLI；OpenAI 兼容模式下官方云端 WebSearch/WebFetch 增强不可用已在提示中说明）。
  - **Crush CLI（Charm 开源，`crush`）**：npm `@charmland/crush`（postinstall 拉取官方预编译二进制）。写 `~/.config/crush/crush.json`（遵循 `XDG_CONFIG_HOME`）：`providers.evanone`（`type: "openai-compat"`、`base_url`、`api_key`、带 `context_window`/`default_max_tokens` 的 `models`）并设 `models.large/small` 默认模型指向。
  - **调研后暂不建议强行接入的方向**：Grok Build 桌面版（Agents Window）与 Trae 桌面 IDE 以各自官方账号生态为主、第三方 BYOK/自定义 Base URL 通道受限或与 CLI 配置链路不同；OpenAI 协议 BYOK 接入已由 Grok Build CLI、Qwen Code、iFlow、Crush 等明确支持自定义接口的工具覆盖。安装包与配置 schema 均已对照官方文档/源码确认后才落地。

### 2.11 本机版本号准确性校准（v0.8.6）

- **修复 WorkBuddy 本机版本误读旧版（如实际 5.13.2 却显示 5.12.2）**：WorkBuddy 采用 `versions\<版本号>\WorkBuddy-app.exe` 版本子目录布局，原地热升级后根目录启动器 `WorkBuddy.exe`（如 5.12.2）与注册表 `DisplayVersion` 可能仍停留在旧值。现改为扫描安装根目录 `versions\` 下带 `WorkBuddy-app.exe`（及 `.<ver>.stub\WorkBuddy.exe`）的真实版本目录并取最高版本，与注册表 `DisplayVersion` 比较后取高者；不再误报「有新版本 5.13.2」。
- **MSIX 本机版本取最高包版本**：同一机器同时装有直装 MSIX 与 Store MSIX 时（如 Claude 的 `Claude_1.18xxx` 旧包与 `AnthropicPBC.Claude_19.x` 商店包），不再写死偏好某一包名，统一按 `version_cmp` 取最高版本，避免取到未再使用的旧包。
- **Antigravity 桌面版最新版本号去掉构建后缀**：官网下载链接目录段为 `2.43.1-4643048328658944`，安装时记录口径与程序版本均为 `2.43.1`，`fetch_latest_version` 同步截取 `-` 前的纯语义版本，卡片「有新版本」徽标不再显示超长构建串。
- **其它健壮性补齐**：`dir_from_reg_entry` 正确剥离 `DisplayIcon` 的 `,0` 图标索引后缀以定位安装目录；OpenCode 桌面版在目录兜底识别为已安装但注册表无版本号时，补读主程序 `ProductVersion`。
- **本机 8 个已安装项逐一核对口径**：Claude 桌面版取 MSIX 包版本（当前商店包 `19.56994.1.0` 新于直装渠道 `19.39161.7`，不误报降级更新）、Codex 桌面版取 `OpenAI.Codex` MSIX 包版本（排除 `OpenAI.CodexPrimaryRuntime` 运行时包）、Codex++ 与 DSH NEXT 取注册表 `DisplayVersion`（已与主程序 `FileVersion` 交叉核对一致）、CodeBuddy VS 插件取所有 VS 实例 `extension.vsixmanifest` 的最高版本、CC Switch 取主程序 `ProductVersion`、Antigravity 取注册表版本。

### 2.12 本机多版本/多副本并存探测规则（v0.8.6）

针对同一工具在本地装了多份（不同安装目录、每用户/全机器重复安装、多个 npm 前缀、便携版多副本、插件旧目录残留等）的情况，统一本地版本读取口径，避免「随便拿第一个命中项」导致的版本与目录错位：

- **注册表桌面软件（NSIS / Inno 等）**：收集所有匹配 `desktop_reg_matches` 的卸载项，按有效版本号取最高项（WorkBuddy 用 `versions\\` 目录修正后的版本比较），卡片状态 `desktop_reg_state` 与版本探测 `detect_local` 共用同一 `best_desktop_reg_entry`，保证显示的安装目录就是该版本所在目录；`DisplayIcon` 支持 `xxx.exe,0` 后缀解析。
- **CLI（npm 与原生二进制）**：候选目录覆盖全部记录目录、默认目录、合并后有效 PATH 的所有目录（npm 额外补 `%APPDATA%\\npm`）。按安装前缀去重，每个前缀只算一个副本；npm 包校验 `node_modules/<pkg>` 或 shim 内容指向目标包以防同名原生程序混入。优先读 `package.json`（npm）或执行 `--version`（上限 16 次防极端 PATH 卡慢），取**最高非空版本**及其 `install_dir`；版本均未知时回退目录优先级（记录 > 默认 > PATH）。卡片 `cli_state` 的 npm 安装目录同样按 `package.json` 最高版本选择，卡片「启动」打开的命令与徽标版本对应同一前缀。安装/更新前后的 `version_before` / 版本回写通过 `detect_local_scoped` **锁定本次目标安装目录**，不会被机器上另一份更高版本覆盖记录。
- **便携 / 特殊目录客户端**：CC Switch 对全部记录目录、注册表目录、默认目录与常见目录中的 `cc-switch.exe` 读取 `ProductVersion` 并取最高；CodeBuddy 原生 CLI 对多个候选目录的版本标记与 `--version` 取最高；OpenCode 桌面版注册表多卸载项取最高版本，无版本号时补读主程序 `ProductVersion`。
- **VS Code 插件**：过滤 `.obsolete` 已废弃目录并在目录内取最高版本（原有），进一步改为跨 `VSCODE_EXTENSIONS` 与默认 `~/.vscode/extensions` **所有扩展根目录**取最高版本（原先命中第一个非空根目录即返回）。VS 插件原本就是跨所有 VS 实例与配置目录的 `extension.vsixmanifest` 取最高版本。
- **MSIX 包**：排除 `PrimaryRuntime` 等运行时包后，同一产品多个包（如直装 `Claude` 与商店 `AnthropicPBC.Claude`）按 `Version` 取最高。

### 3. 支持的客户端（自动探测 → 自动写入，无需手动找路径）

本机共 **44 张独立版本卡片**（覆盖 25 个产品/项目的 44 个独立版本形态）：

| 应用 | 形态 | 写入位置 | 写入内容 |
|---|---|---|---|
| Claude Code | CLI | `~/.claude/settings.json` | `env.ANTHROPIC_BASE_URL` / `ANTHROPIC_AUTH_TOKEN` + 可选模型映射；移除冲突的 `ANTHROPIC_API_KEY`；保留 `permissions`/`hooks`/MCP |
| Claude 桌面版 | 桌面版（3p 第三方推理） | `%LOCALAPPDATA%\Claude-3p\claude_desktop_config.json`、`configLibrary\<id>.json`、`_meta.json` | 确保 `deploymentMode = "3p"`；新增/更新名为 `Evanone` 的 gateway 配置（`inferenceGatewayBaseUrl` / `inferenceGatewayApiKey` / `inferenceModels` = 启用模型）；`_meta.json` 登记并指向它，保留其它条目 |
| Codex CLI（卡片 `codex`） | CLI | `~/.codex/config.toml` + `auth.json` + `evanone-model-catalog.json` | `model_provider = "evanone"`、`model`、`model_catalog_json`、`[model_providers.evanone]`（`base_url` / `wire_api = "responses"` / `requires_openai_auth = true`）；`auth.json` 的 `OPENAI_API_KEY`；按启用模型生成完整目录（含 `base_instructions`）；`toml_edit` 就地改，注释与 MCP 保留 |
| Codex 桌面版（卡片 `codex_desktop`） | 桌面版 | `~/.codex/config.toml` 与模型目录（与 CLI 共用原生配置，可单独自定义规则） | 独立 MSIX 安装/卸载与四按钮状态；写入 `wire_api` 随 `codex_wire_api` 设置 |
| Codex++（卡片 `codex_plus`） | 桌面版 · 增强宿主 | `~/.codex/config.toml` + `auth.json`（与 Codex 共用） | BigPizzaV3/CodexPlusPlus 官方 GitHub NSIS 包安装/更新（读取 `SHA256SUMS.txt` 校验哈希）与 NSIS 安全卸载；按系统注册表 `Codex++` 安装项探测并读取实际安装目录与版本；卸载保留 `~/.codex` 全部配置 |
| OpenCode | CLI | `~/.config/opencode/opencode.json(c)` | v2 `providers.evanone`（`anthropic-compatible`、`settings.baseURL`、`settings.apiKey`、`models` = 启用模型）+ 顶层 `model`；v1 回退 `provider` + `npm` |
| CC Switch | 桌面版 | `~/.cc-switch/cc-switch.db`（SQLite） | 新增/更新 `evanone-claude`、`evanone-codex` 两行（`is_current` 保持 0）；表结构校验 + `VACUUM INTO` 快照 + SQL undo |
| Gemini CLI | CLI | `~/.gemini/.env` | `GEMINI_API_KEY`、`GOOGLE_GEMINI_BASE_URL`、`GEMINI_MODEL`（合并已有 `.env`，其余变量逐行保留） |
| WorkBuddy | 桌面版 | `~/.workbuddy/models.json`（可用 `WORKBUDDY_CONFIG_DIR` 覆盖） | 每个启用模型一条 `{id, name, vendor, url, apiKey, supportsToolCall, supportsImages, supportsReasoning, useCustomProtocol, ccSwitchProviderId}`；兼容顶层数组（本机实测格式）与 `{models, availableModels}` 对象两种形态；只动 `ccSwitchProviderId = "evanone"` 的条目 |
| CodeBuddy CLI（卡片 `codebuddy`） | CLI | `~/.codebuddy/models.json` | `url` 写 `{base_openai}/chat/completions`；`availableModels` 非空时自动追加 |
| CodeBuddy 桌面版（卡片 `codebuddy_desktop`） | 桌面版 | `~/.codebuddy/models.json`（独立卡片规则） | 同上，单独安装/更新（Inno 桌面 IDE）与四按钮状态 |
| OpenClaw | CLI | `~/.openclaw/openclaw.json`（JSON5） | `models.providers.evanone`（`baseUrl` / `apiKey` / `api = "openai-completions"` / `models`）+ `agents.defaults.model.primary = "evanone/<首个启用模型>"`；写回标准 JSON（注释丢失会提示并备份） |
| Hermes | CLI | `%LOCALAPPDATA%\hermes\config.yaml` | `model.provider = "evanone"`、`model.default`、`model.base_url`；`custom_providers` 新增/更新 `Evanone`（`base_url` / `api_key` / `model` / `models`）；保留其它 YAML 配置（注释丢失会提示并备份） |
| pi | CLI | `~/.pi/agent/models.json` | `providers.evanone`（`name` / `baseUrl` / `api = "openai-completions"` / `apiKey` / `models`）；只替换自己的 provider，`settings.json` 由 pi 自己管理 |
| Kimi Code CLI（卡片 `kimi`） | CLI | `~/.kimi-code/config.toml`（`KIMI_CODE_HOME`） | `[providers.evanone]`（`type = "openai"` / `base_url` / `api_key`）+ `[models."evanone/*"]` + `default_model`；`toml_edit` 就地改，保留其他表与注释 |
| Kimi Code 桌面版（卡片 `kimi_desktop`） | 桌面版 | `~/.kimi-code/config.toml` | 独立 NSIS 桌面版安装与卡片自定义规则 |
| ZCode | 桌面版 | `~/.zcode/v2/provider_config.json` | `providerConfigRules.providerRules` 中 `providerId = "evanone"` 的个人供应商规则（`access.apiKey`、`api.baseUrl`、`personalModelIds` / `modelOrder`）；不写 `providerOrder` 与 `defaultModelSelection` |
| Qoder CLI 国际版（卡片 `qoder`） | CLI · 国际版 | 只写 `~/.qoder/settings.json`（`QODER_CONFIG_DIR`） | `providers.evanone`；绝不碰国内版目录 |
| Qoder CLI 国内版（卡片 `qoder_cn`） | CLI · 国内版 | 只写 `~/.qoder-cn/settings.json`（`QODERCN_CONFIG_DIR`） | `providers.evanone`；绝不碰国际版目录 |
| Qoder IDE 桌面版（卡片 `qoder_desktop`） | 桌面版 | `~/.qoder/settings.json` | 独立 Inno 安装与卡片自定义规则 |
| Grok Build | CLI | `~/.grok/config.toml` | `[models].default` + 每个启用模型一条 `[model."evanone/<模型>"]`（`model` / `base_url` / `name` / `api_key` / `api_backend = "responses"` / `context_window`） |
| DeepSeek Harness (DSH) CLI（卡片 `dsh`） | CLI | `~/.dsh/.credentials.yaml` + `profiles/*/cordis.patch.yml` | Key 存 `refs.EVANONE_CONNECT_API_KEY`，各 profile 的 `llm-pi-ai` 补丁新增 `providers.evanone`（只按变量名引用 Key）；遇到 YAML 锚点/标签会拒绝写入；只匹配 PATH 上的 `dsh` 命令（npm 包 `@deepseek-ai/dsh`） |
| DeepSeek Harness NEXT 桌面版（卡片 `dsh_next`） | 桌面版 · NEXT | 同上（与 CLI / 原版桌面版共用 `~/.dsh`） | 官网 `channel=next` 渠道 302 解析最新版 + GitHub `anywhere-labs/dsh-desktop` 同 tag `SHA256SUMS.txt` 校验 NSIS 包静默安装/更新；按注册表 `DSH NEXT*` 独立识别并显示 `2.0.29-next` 等版本号；支持自定义目录、启动/重启与保留配置卸载 |
| DeepSeek Harness Desktop 桌面版（卡片 `dsh_desktop`） | 桌面版 · 原版 | 同上（与 CLI / NEXT 共用 `~/.dsh`） | 官网默认稳定渠道（原版 DSH Desktop，非 NEXT）302 解析 + GitHub 同 tag `SHA256SUMS.txt` 校验 NSIS 安装；注册表只匹配 `DSH Desktop*`（排除 next/beta），默认目录 `...\Programs\DSH Desktop` |
| Grok Bot 桌面版（卡片 `grok_bot`） | 桌面版 · **仅官方账号** | **不写入任何配置（0 文件）** | winget `xAI.GrokBot` NSIS 安装/更新/卸载与启动/重启；云端电脑 + 云端 Vault 产品形态，导入安全跳过；卸载不影响云端 Bot 与账号数据 |
| Qwen Code CLI（卡片 `qwen_code`） | CLI | `~/.qwen/settings.json` | `modelProviders.openai` 裸数组（`baseUrl` / `envKey` / `wireApi: "chat-completions"`）+ `env` 存 Key + `selectedType: "openai"` + `model.name`；保留其它 OpenAI 兼容模型条目，支持热加载；npm `@qwen-code/qwen-code` 安装 |
| Qwen Code VS Code 插件（卡片 `qwen_code_vscode`） | VS Code 插件（`qwenlm.qwen-code-vscode-ide-companion`） | `~/.qwen/settings.json`（与 Qwen Code CLI 共用） | Marketplace VSIX 安装/更新/卸载；模型与接口配置同 Qwen Code CLI |
| iFlow CLI（心流，卡片 `iflow`） | CLI | `~/.iflow/settings.json` | `selectedAuthType = "openai-compatible"` + `apiKey` + `baseUrl` + `modelName`；npm `@iflow-ai/iflow-cli`（Node 22 兜底）安装 |
| Crush CLI（卡片 `crush`） | CLI | `~/.config/crush/crush.json`（遵循 `XDG_CONFIG_HOME`） | `providers.evanone`（`type: "openai-compat"` / `base_url` / `api_key` / `models`）+ `models.large/small` 默认模型；npm `@charmland/crush` 安装 |
| Antigravity CLI（卡片 `agy`） | CLI | `~/.gemini/config/config.json` | Enterprise Gateway：`gateway.enabled = true`、`url`（去掉 `/v1` 尾段）、`apiKey`、`wireProtocol = "openai"` 及 `models` 列表；启用第三方网关会提示可回滚 |
| Antigravity 桌面版（卡片 `agy_desktop`） | 桌面版 | `~/.gemini/config/config.json` | 独立 NSIS 桌面版安装与卡片自定义规则 |
| Oh My Pi (omp) | CLI | `~/.omp/agent/models.yml`（兼容 `models.yaml`、`PI_CONFIG_DIR`） | `providers.evanone`（`baseUrl` / `api = "openai-completions"` / `apiKey` / `models`）；不动 `config.yml` 的 `modelRoles.default` |
| MCode | CLI | `~/.minimax/config.yaml` | `custom_provider.evanone`（`kind = "custom"` / `api = "openai-completions"` / `options.baseURL` / `apiKey` / `models`）；仅在未另设默认时写 `defaultModel` |
| GitHub Copilot CLI | CLI | `~/.copilot/providers.json`（`COPILOT_HOME` / `COPILOT_PROVIDERS_CONFIG`） | BYOK：`providers` 中 `name = "evanone"` 与 `models` 中 `provider = "evanone"` 条目；严格 JSON，含额外键的条目会被拒绝 |
| CodeBuddy VS Code 插件（卡片 `codebuddy_vscode`） | VS Code 插件（`Tencent-Cloud.coding-copilot`） | `~/.codebuddy/models.json`（独立卡片规则） | Marketplace VSIX 查询/下载 + `code` CLI 安装卸载；写入 CodeBuddy 模型配置 |
| CodeBuddy Visual Studio 插件（卡片 `codebuddy_vs`） | VS 2022 插件 · **仅官方账号** | **不写入任何配置（0 文件）** | 仅支持 VS 2022 17.x（不支持 VS 2026）；导入安全跳过并提示登录官方账号，无自定义规则 |
| CodeBuddy CLI 原生版（卡片 `codebuddy_native`） | 原生 CLI | `~/.codebuddy/models.json`（独立卡片规则） | 官方 COS 原生二进制 + SHA256 校验，独立目录 `%LOCALAPPDATA%\codebuddy\bin` |
| Claude Code VS Code 插件（卡片 `claude_code_vscode`） | VS Code 插件（`anthropic.claude-code`） | `~/.claude/settings.json`（独立卡片规则） | 同 Claude Code 配置结构，支持独立自定义规则 |
| Codex VS Code 插件（卡片 `codex_vscode`） | VS Code 插件（`openai.chatgpt`） | `~/.codex/config.toml` + `auth.json` | 同 Codex 原生 Responses 配置结构，支持独立自定义规则 |
| Gemini CLI Companion 插件（卡片 `gemini_cli_vscode`） | VS Code 插件（`Google.gemini-cli-vscode-ide-companion`） | `~/.gemini/.env`（独立卡片规则） | `GEMINI_API_KEY` / `GOOGLE_GEMINI_BASE_URL` / `GEMINI_MODEL` |
| Kimi Code VS Code 插件（卡片 `kimi_vscode`） | VS Code 插件（`moonshot-ai.kimi-code`） | `~/.kimi-code/config.toml`（独立卡片规则） | 同 Kimi Code CLI 的 TOML provider 结构 |
| OpenCode VS Code 插件（卡片 `opencode_vscode`） | VS Code 插件（`sst-dev.opencode`） | `~/.config/opencode/opencode.json`（独立卡片规则） | 同 OpenCode provider 配置结构 |
| OpenCode 桌面版（卡片 `opencode_desktop`） | 桌面版 · 开源 | `~/.config/opencode/opencode.json`（独立卡片规则） | 官方桌面安装包静默安装/卸载与注册表版本探测 |
| Qoder CN IDE 国内桌面版（卡片 `qoder_cn_desktop`） | 桌面版 · 国内 | `~/.qoder-cn/settings.json`（`qoder::build_single`） | 国内版 `providers.evanone` 配置；与国际桌面版配置、注册表、安装目录完全隔离 |

**安装探测口径（v0.7 起收紧，v0.8.2 补充）**：卡片上的「已安装」按**真实程序、安装项或扩展存在**判定，不再仅凭配置目录存在：
- **CLI 卡**：查找对应可执行文件 / shim（如 `claude.exe`/`claude.cmd`、`codex.exe`/`codex.cmd`、`dsh.cmd`），范围包括进程 PATH、用户注册表 PATH 与各卡默认/历史安装目录；npm 型 CLI 只认 `.cmd/.bat/.ps1` 或同级 `node_modules/<pkg>` 存在，避免原生 `.exe` 或同名文件被误判为 npm 版。
- **桌面版卡**：按系统注册表卸载项（`DisplayName` 与卸载串，区分国内/国际版）或 MSIX 包（`WindowsApps` / `Packages`，排除 `PrimaryRuntime`）判定，并从 `InstallLocation` / 卸载器路径解析真实安装位置与版本号。
- **插件卡**：VS Code 插件扫描扩展目录并排除 `.obsolete`；Visual Studio 插件扫描各 VS 实例扩展目录下的 `extension.vsixmanifest`。
- **为什么升级后「已安装」数量可能与老版本不同**：v0.6 及以前把「存在配置目录（如 `~/.claude`、`~/.gemini`、`~/.copilot`、`~/.dsh`）」也算作已安装，容易误报——例如 Antigravity 会创建 `~/.gemini`，VS Code Copilot 插件会创建 `~/.copilot/ide`，Claude 桌面版/运行时会留下 `~/.claude`，但它们并不代表 `gemini` / `copilot` / `claude` 命令行已安装；同时老版本把桌面应用、插件与 CLI 混在一张卡上，拆分后 CodeBuddy（实际是 VS 2022 插件）和 DSH NEXT 桌面版（不注入 PATH 的 `dsh` 命令）在旧 CLI 卡上就不亮了。收紧口径后误报不再出现，而 Codex++、DSH NEXT 桌面版（v0.8.5 起由专属 `dsh_next` 卡识别，`dsh_desktop` 只识别普通原版）等真实安装的客户端现已提供专属独立卡准确识别。

## 安全与不破坏原配置

- **先预览再写入**：`preview_import` 按「字段 / 原值 / 新值」展示，Key 一律打码，确认后才落盘。
- **合并而非覆盖**：只改自己负责的键；Claude 桌面版只增改自己的 `configLibrary` 条目与 `appliedId`，不动别的条目。
- **损坏即跳过**：目标文件不是合法 JSON / TOML / SQLite 时返回错误、不写任何内容。
- **原子写入 + 事务回滚**：临时文件 + rename；每次导入记录在 `%APPDATA%\com.evanone.connect\transactions\<tx>.json`，备份在 `backups\<tx>\`；回滚恢复原文件、删除本次新建的文件、按 SQL undo 撤销 CC Switch 增改。
- **Key 只在本机**：不上传、不写日志；账号密码不落盘；Access Token 仅存内存；错误弹窗展示与复制详情前会对 `sk-` 长密钥二次打码。
- **出错必见且不误伤**：安装/卸载/导入/登录等运行错误弹出置顶详情窗，关闭错误窗不影响底层进度弹窗；卸载失败不动个人配置，写入失败支持一键回滚（详见 2.7）。
- **数据目录兜底**：优先 `app_data_dir`（`%APPDATA%\com.evanone.connect`），不可写时依次退到 `%LOCALAPPDATA%\com.evanone.connect`、`~/.evanone-connect`、临时目录；设置保存失败会在界面提示一次，不再静默。

## 目录结构

```
evanone-connect/
├─ ui/                     前端（原生 HTML/CSS/JS，withGlobalTauri 调后端）
│  ├─ index.html  style.css  app.js（含独立置顶运行错误弹窗 #errorOverlay、任务后台失败监听与卡片失败快捷入口）
│  ├─ assets/symbol.svg  fonts/SpaceGrotesk.ttf
├─ src-tauri/
│  ├─ tauri.conf.json      窗口与打包配置（NSIS + WebView2 引导器）
│  ├─ src/
│  │  ├─ lib.rs            Tauri 命令、导入事务、回滚、历史
│  │  ├─ net.rs            站点登录 / Key 列表 / 模型列表拉取（ureq）
│  │  ├─ model.rs          数据结构与 Settings
│  │  ├─ fsutil.rs         原子写、备份、打码、JSONC 去注释
│  │  ├─ toolmgr/           一键安装/更新/卸载/启动模块（mod.rs 任务调度与命令、launch.rs 启动与重启、versions.rs 批量版本号与更新探测、plans.rs 各渠道静默安装器、plugins.rs VS Code/VS 插件与原生 CLI/特殊桌面、uninstall.rs 安全卸载、runtime.rs 代理下载/哈希/ZIP/进程/PATH）
│  │  ├─ adapters/         mod.rs（44 卡片注册表/分组/探测） + 多个客户端适配器（含 qwen_code.rs / iflow.rs / crush.rs 等）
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

产物：`src-tauri/target/release/bundle/nsis/Evanone Connect_0.8.6_x64-setup.exe`（currentUser 安装），并复制到 `dist/Evanone-Connect_0.8.6_x64-setup.exe`。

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
- **Codex `wire_api` 兼容**：默认写 `responses`；部分纯 Chat Completions 上游（如 Groq、百炼）模板会给 `chat`，但 Codex 26.901+ 官方已移除 `chat` 支持，界面会明确提示。
- **Codex 模型目录（model_catalog_json）**：已按 cc-switch 与 Codex++ 做法基于原生 Responses 中性模板生成 `evanone-model-catalog.json`（含 `base_instructions` 等必填字段）；Codex 的 app-server 只在启动时读一次目录，必须完全退出 Codex / Codex++ 再重开才会刷新模型列表。
