# Evanone Connect 风格统一改造记录

- 备份绝对路径：`C:/Users/19635/WorkBuddy/spaces/2026_12_25_00-39-07/evanone-connect-backup-20261225-055311`
  - 校验结果：源目录与备份目录均为 108 个文件（排除 `.git`/`node_modules`/`dist`/`build`/`src-tauri/target`/`dev/refs`），`diff -rq` 无差异；`ui/`、`src-tauri/`、`Cargo.toml`、`package.json` 均已复制。
- 基线 commit：`16aa4bd9134b057c46f1ad0af56a912441112c28`（`main`）
- 改造分支：`style/linear-darklab`
- 改造开始时间：2026-12-25 05:53:11 (+08:00)
- 改造范围（白名单）：仅 `ui/style.css`、`ui/index.html`、`ui/app.js` 中的 `data-theme` 主题属性与纯样式 className 调整，以及本记录文件与预览截图。严禁触碰 Rust 业务逻辑、接口、状态、DOM 语义、无障碍属性与测试断言。

## 2. 盘点结果（改造前）

- 样式文件：仅 `ui/style.css`（314 行）；`ui/index.html`（126 行，无内联样式、无色值）；`ui/app.js`（605 行，无内联样式、无色值，仅切换 `.on/.off/.err` 等状态 class）。
- `style.css` 硬编码统计：
  - 十六进制色值 25 处（`#070b1e` 底、`#0a1130` 输入底、`#19e6ff` 霓虹青、`#2e6bff` 蓝、`#8b5cf6` 紫、`#e14bff` 品红、`#04122b` 深字等）。
  - `rgb()/rgba()` 68 处（青紫发光边框/背景、厚重投影）。
  - `border-radius` 32 处（`18px/14px/12px/10px/9px/8px/7px/6px/4px/999px` 混杂）。
  - `box-shadow` 9 处（含 `0 14px 34px -22px rgba(25,230,255,.65)`、`0 16px 36px -16px rgba(46,107,255,.85)` 彩色发光阴影）。
  - `transition` 12 处（散写 `0.15s`/`0.12s`、缺统一 `cubic-bezier`，含 `transition: all`）。
  - `font-size` 62 处（`10px–21px` 共 14 种值，缺 `tabular-nums`、缺 `:focus-visible`、无 `prefers-reduced-motion`）。
- 现有主题机制：无。只有单一深色 `:root` 变量集（`--bg/--card/--field/--line/--cyan/--blue/--violet/--magenta/--grad`），无 `data-theme` 属性或切换逻辑；无多套冲突变量。`index.html` 入口未设置主题属性。

## 逐文件映射表（原值 → 目标 token → 动作）

| 原值/选择器 | 目标 token | 改造动作 |
| --- | --- | --- |
| `#070b1e` 页面底 + 三团青紫品红径向光 | `var(--bg)` + 低透明网格 `var(--grid-a)/var(--grid-b)`（mask 淡出） | 替换底色，移除霓虹光斑，网格浅色减半 |
| `rgba(19,27,62,.86)` 渐变卡片 / `--card` | `var(--surface)` | 改为实色暖白/深空卡片，阴影改 `var(--shadow-sm)`（含 `inset-hi`） |
| `--field: #0a1130` 输入框/分段器底 | `var(--bg)` / `var(--surface-2)` | 输入框用 `var(--bg)`，分段器底用 `var(--surface-2)` |
| `rgba(10,17,48,.72)` 目标卡/模型胶囊/计划块 | `var(--surface)` / `var(--surface-2)` | 统一实色面板与细线边框 |
| `rgba(140,160,255,.14)` 等边框 | `var(--line)` / `var(--line-strong)` | 全部结构细线 `1px solid var(--line)`，hover 用 `var(--line-strong)` |
| `--text: #f3f7ff` / `--muted: #8e9ac4` / `--dim: #5e6a93` | `var(--text)` / `var(--text-muted)` / `var(--text-weak)`（仅 meta） | 提示与正文辅助统一 `--text-muted` 保对比度；`--text-weak` 仅用于主目录、编号、时间戳 |
| `--cyan: #19e6ff`（文字/边框/圆点） | 图形/圆点 `var(--accent-2)`；小字 `var(--accent-2-text)` | 模型圆点、装饰点用 `--accent-2`；新值列与标签文字用 `--accent-2-text` 保证浅色对比度 |
| `--blue/--violet/--magenta` 与 `--grad` 四色渐变 | `--accent` / `--gradient` | 主按钮与选中态改实色 `var(--accent)`（文字 `var(--on-accent)`），`--gradient` 仅用于标题高亮装饰 |
| `--ok #39d98a` / `--warn #ffc14d` / `--danger #ff6b81` | `var(--success)` / `var(--warning)` / `var(--error)`（软底用同色低透明语义变量） | 状态徽章/提示条/危险按钮统一语义色 |
| `border-radius: 18/14/12/10/9/7/6/4px` | `--radius-xl/--radius-lg`（卡片/弹层）、`--radius-md`（按钮/输入框/标签）、`--radius-sm`（小标签）、`999px`（徽章/开关胶囊） | 全部收敛到 token |
| 彩色发光 `box-shadow`、logo `drop-shadow` | `var(--shadow-sm)` / `var(--shadow-md)`，聚焦环 `var(--ring)` | 删除所有彩色外发光与厚重投影 |
| 散写 `0.15s`/`0.12s` transition | `var(--dur) var(--ease)` / `var(--dur-slow) var(--ease)` | 统一缓动与时长，hover 仅 `translateY(-1px)` 或细线提亮；补 `prefers-reduced-motion` 与入场 6px 淡入（40ms 阶梯） |
| 14 种字号、无 `tabular-nums` | 正文 14px/1.6、区块标题 20px/650、辅助 11–13px、meta 10.5–11.5px | 收敛字号；编号/时间/表格/路径/指标启用 `tabular-nums`；补 `:focus-visible` `2px solid var(--accent-hover)` |

## 验证结果（改造后实测）

- **构建**：`npm run build`（`tauri build`）通过，生成 `src-tauri/target/release/bundle/nsis/Evanone Connect_0.5.0_x64-setup.exe`（3.79 MiB）；唯一 warning 为改造前已有的 `models_json.rs` `Spec.desc` dead_code（未触碰）。`cargo test --offline`：43 passed / 0 failed。
- **Diff 禁区审查**：业务代码零改动（`git diff src-tauri/` 为空）；`ui/app.js` 仅在末尾追加独立的 `initTheme` IIFE；`ui/index.html` 仅增加 `<html data-theme="dark">` 与顶栏 `.top-tools` / `#themeToggle` 按钮，所有既有 id、label 关联、`role="dialog"`、`aria-modal` 均未改动。排除目录零改动。
- **残留检查**：token 变量块之外 `rgba()` 为 0、`transition` 散写时长为 0、圆角除 `var(--radius-*)` 外仅剩规范允许的 `999px` 状态徽章；仅存的 `#000` 用于 `mask-image` 遮罩透明渐变（非可见颜色）。
- **双主题与对比度**（CDP 实测计算后颜色并合成半透明背景）：Dark Lab 正文/卡片描述/提示 17.72:1 / 6.47:1 / 7.30:1，浅色系 Warm Paper 对应 14.64:1 / 5.03:1 / 5.42:1；均 ≥ 4.5:1。默认 `data-theme="dark"`，点击顶栏按钮可切换并记忆。
- **响应式**：`preview-home / preview-account / preview-modal` × `dark / light` × `1440 / 980 / 640px` 共 18 组横向溢出检查 18/18 通过。
- **视觉回归截图**：`dev/shot-dark-home.png`、`shot-light-home.png`、`shot-dark-account.png`、`shot-light-account.png`、`shot-dark-modal.png`、`shot-light-modal.png` 已人工核对。未做真实 WebView2 窗口截图（从工具 shell 启动 Tauri WebView2 会触发已知的渲染上下文白屏问题，改用同源无头 Edge 验证同一套 HTML/CSS/JS）。

## 回滚方法

1. 仅回滚样式（保留分支外提交）：`git checkout main`（切回 `style/linear-darklab` 之前的 `16aa4bd` 状态），或 `git branch -D style/linear-darklab`。
2. 物理备份整包回滚（在项目根执行）：`cp -R "../evanone-connect-backup-20261225-055311"/. ./`（备份绝对路径：`C:/Users/19635/WorkBuddy/spaces/2026_12_25_00-39-07/evanone-connect-backup-20261225-055311`）。
3. 本机已安装程序回滚：回滚源码后重跑 `npm run build` 并用新安装包覆盖安装即可恢复旧样式。
