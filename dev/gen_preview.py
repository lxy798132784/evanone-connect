"""生成自包含的界面预览页（模拟 Tauri 后端），用于无头浏览器截图检查 UI。
直接从后端 CATALOG 与 presets.rs 解析 44 张卡片与 20 套供应商模板，保证 mock 与真实数据一致。
用法：python dev/gen_preview.py  → 产出 dev/preview-*.html
"""
import base64
import json
import pathlib
import re

ROOT = pathlib.Path(__file__).resolve().parent.parent
UI = ROOT / "ui"
SRC = ROOT / "src-tauri" / "src"
OUT = ROOT / "dev"

MODELS = [
    "claude-haiku-4-5", "claude-opus-4-6", "claude-sonnet-4-6",
    "deepseek-v3.2", "gemini-2.5-pro", "gemini-2.5-flash", "gpt-5.4-codex", "gpt-5.4-mini", "kimi-k2.5",
]


def split_args(s: str):
    args, buf = [], []
    depth = 0
    in_q = False
    esc = False
    for ch in s:
        if in_q:
            buf.append(ch)
            if esc:
                esc = False
            elif ch == "\\":
                esc = True
            elif ch == '"':
                in_q = False
        else:
            if ch == '"':
                in_q = True
                buf.append(ch)
            elif ch in "([{":
                depth += 1
                buf.append(ch)
            elif ch in ")]}":
                depth -= 1
                buf.append(ch)
            elif ch == "," and depth == 0:
                args.append("".join(buf).strip())
                buf = []
            else:
                buf.append(ch)
    tail = "".join(buf).strip()
    if tail:
        args.append(tail)
    return args


def parse_val(tok: str, id_map):
    tok = tok.strip()
    if tok.startswith("&"):
        tok = tok[1:].strip()
    if tok.startswith("["):
        inner = tok[1:-1]
        return [parse_val(x, id_map) for x in split_args(inner)] if inner.strip() else []
    if tok.startswith('"'):
        return json.loads(tok)
    if tok.lstrip("-").isdigit():
        return int(tok)
    if tok.endswith("::ID"):
        return id_map[tok.split("::")[0]]
    raise ValueError(f"unsupported rust token: {tok}")


def find_calls(text: str, fn_name: str):
    res = []
    for m in re.finditer(rf"(?<![\w]){re.escape(fn_name)}\(", text):
        start = m.end()
        i, depth, in_q, esc = start, 1, False, False
        while i < len(text) and depth > 0:
            ch = text[i]
            if in_q:
                if esc:
                    esc = False
                elif ch == "\\":
                    esc = True
                elif ch == '"':
                    in_q = False
            else:
                if ch == '"':
                    in_q = True
                elif ch == "(":
                    depth += 1
                elif ch == ")":
                    depth -= 1
            i += 1
        res.append(split_args(text[start:i - 1]))
    return res


def load_catalog():
    id_map = {}
    for f in (SRC / "adapters").glob("*.rs"):
        m = re.search(r'pub const ID: &str = "([^"]+)"', f.read_text(encoding="utf-8"))
        if m:
            id_map[f.stem] = m.group(1)
    mod_src = (SRC / "adapters" / "mod.rs").read_text(encoding="utf-8")
    block = mod_src.split("const CATALOG:")[1].split("pub fn display_name")[0]
    installed_ids = {
        "claude_code", "claude_desktop", "codex", "gemini_cli",
        "codebuddy", "kimi", "workbuddy", "ccswitch", "qoder",
    }
    out = []
    for raw in find_calls(block, "m"):
        vals = [parse_val(x, id_map) for x in raw]
        (tid, name, desc, path_hint, group, group_name, group_order,
         kind, badge, app_id, edition_id, logo) = vals
        inst = tid in installed_ids
        install_dir = "" if not inst else ("" if tid in ("claude_desktop",) else f"C:\\Tools\\{tid}")
        out.append({
            "id": tid, "name": name, "description": desc, "path_hint": path_hint,
            "installed": inst, "supported": True, "notes": [],
            "surfaces": [{"kind": kind, "name": badge, "installed": inst}],
            "group": group, "group_name": group_name, "group_order": group_order,
            "kind": kind, "badge": badge, "app_id": app_id, "edition_id": edition_id,
            "logo": logo, "install_dir": install_dir,
        })
    assert len(out) == 44, len(out)
    return out


def load_presets():
    id_map = {}
    src = (SRC / "presets.rs").read_text(encoding="utf-8")
    body = src.split("pub fn presets()")[1].split("pub fn list_provider_presets")[0]
    out = []
    for raw in find_calls(body, "p"):
        v = [parse_val(x, id_map) for x in raw]
        assert len(v) == 20, len(v)
        (pid, name, category, category_label, protocol, protocol_label, wire_api,
         base_openai, base_anthropic, models_url, api_format, model_list,
         claude_model, codex_model, gemini_model, website_url, api_key_url,
         key_placeholder, region_tag, note) = v
        out.append({
            "id": pid, "name": name, "category": category, "category_label": category_label,
            "protocol": protocol, "protocol_label": protocol_label, "wire_api": wire_api,
            "base_openai": base_openai, "base_anthropic": base_anthropic,
            "models_url": models_url, "api_format": api_format, "model_list": model_list,
            "claude_model": claude_model, "claude_sonnet": claude_model,
            "claude_haiku": "", "claude_opus": "", "codex_model": codex_model,
            "gemini_model": gemini_model, "website_url": website_url, "api_key_url": api_key_url,
            "key_placeholder": key_placeholder, "region_tag": region_tag, "note": note,
        })
    assert len(out) == 20, len(out)
    return out


# 与 toolmgr/plans.rs editions_for 对齐（只列前端需要的展示字段）
def e(id, label, kind, method_label, supports_custom_dir, default_dir, large_download, note):
    return dict(id=id, label=label, kind=kind, method_label=method_label,
                supports_custom_dir=supports_custom_dir, default_dir=default_dir,
                large_download=large_download, note=note)


PROG = "C:\\Users\\19635\\AppData\\Local\\Programs\\"
EDITION_SPECS = {
    "claude_code": [
        e("cli", "Claude Code CLI", "cli", "官方原生二进制（免 Node）", True, "C:\\Users\\19635\\.local\\bin", False, "直接下载官方 claude.exe，写入目录并加入用户 PATH。"),
        e("vscode_ext", "Claude Code VS Code 插件", "plugin", "VS Marketplace 官方扩展", False, "", False, "安装官方 anthropic.claude-code 扩展到 VS Code，与 CLI 共用 ~/.claude/settings.json。"),
    ],
    "claude_desktop": [e("desktop", "Claude 桌面版", "desktop", "官方 MSIX 包", False, "", False, "MSIX 由 Windows 统一安装到系统应用目录，不支持自定义目录。")],
    "codex": [
        e("cli", "Codex CLI（命令行）", "cli", "官方 GitHub 二进制包（免 Node）", True, PROG + "OpenAI\\Codex\\bin", False, "下载官方 codex.exe 压缩包并解压到所选目录，自动校验并加入 PATH。"),
        e("desktop", "Codex 桌面版（ChatGPT 应用）", "desktop", "官方 MSIX 包", False, "", True, "安装包约 850 MB，下载耗时较长；MSIX 安装到系统目录，不支持自定义目录。"),
        e("vscode_ext", "Codex VS Code 插件", "plugin", "VS Marketplace 官方扩展", False, "", False, "安装官方 openai.chatgpt 扩展，共用 ~/.codex/config.toml 与 auth.json。"),
    ],
    "codex_plus": [e("desktop", "Codex++ 桌面增强版", "desktop", "GitHub 官方 NSIS 安装包", True, PROG + "Codex++", False, "Codex++ 第三方增强宿主，共用 ~/.codex 配置，支持 GitHub 官方包静默安装并校验 SHA256。")],
    "gemini_cli": [
        e("cli", "Gemini CLI", "cli", "官方 npm 包", True, PROG + "Gemini CLI", False, "通过 npm 全局安装到所选目录；若电脑未装 Node，会自动准备内置便携 Node 22。"),
        e("vscode_ext", "Gemini CLI Companion 插件", "plugin", "VS Marketplace 官方扩展", False, "", False, "Gemini CLI 官方伴侣插件，配置走 ~/.gemini/.env。"),
    ],
    "agy": [
        e("cli", "Antigravity CLI（命令行）", "cli", "官方原生二进制（SHA512 校验）", True, "C:\\Users\\19635\\AppData\\Local\\agy\\bin", False, "从 Google 官方 manifest 下载 agy.exe 并校验 SHA512，写入所选目录。"),
        e("desktop", "Antigravity 桌面版", "desktop", "官方 NSIS 安装包", True, PROG + "antigravity", True, "Antigravity 桌面 IDE（安装包较大），NSIS 静默安装并支持自定义目录。"),
    ],
    "kimi": [
        e("cli", "Kimi Code CLI（命令行）", "cli", "官方原生二进制（免 Node）", True, "C:\\Users\\19635\\.kimi-code\\bin", False, "下载官方 kimi-code Windows 二进制并校验 SHA256。"),
        e("desktop", "Kimi Code 桌面版", "desktop", "官方 NSIS 安装包", True, PROG + "KimiCode桌面版", False, "Kimi Code 桌面 IDE（NSIS 静默安装）。"),
        e("vscode_ext", "Kimi Code VS Code 插件", "plugin", "VS Marketplace 官方扩展", False, "", False, "模型与接口地址由底层 kimi CLI 的 ~/.kimi-code/config.toml 提供。"),
    ],
    "codebuddy": [
        e("cli", "CodeBuddy CLI（命令行）", "cli", "官方 npm 包（内置 Node 兜底）", True, PROG + "CodeBuddy CLI", False, "安装 CodeBuddy Code 命令行（codebuddy / cbc）。"),
        e("desktop", "CodeBuddy 桌面 IDE", "desktop", "官方 Inno 安装包", True, PROG + "CodeBuddy桌面IDE", False, "Inno 完全静默安装（/VERYSILENT），支持自定义目录。"),
        e("vscode_ext", "CodeBuddy VS Code 插件", "plugin", "VS Marketplace 官方扩展", False, "", False, "安装官方 VS Code 扩展，写 ~/.codebuddy/models.json。"),
        e("vs_ext", "CodeBuddy Visual Studio 插件", "plugin", "VSIX 官方扩展（仅 VS 2022）", False, "", False, "仅支持 Visual Studio 2022（17.x），不支持 VS 2026。安装/卸载前请关闭 Visual Studio。仅支持插件内登录腾讯云官方账号。"),
        e("cli_native", "CodeBuddy CLI 原生版", "cli", "官方原生二进制（免 Node，Beta）", True, "C:\\Users\\19635\\AppData\\Local\\codebuddy\\bin", False, "免 Node 原生可执行文件，与 npm 版目录分开。"),
    ],
    "workbuddy": [e("desktop", "WorkBuddy 桌面版", "desktop", "官方 NSIS 安装包", True, PROG + "WorkBuddy桌面版", False, "NSIS 静默安装（/S），支持自定义目录。")],
    "qoder": [
        e("cli", "Qoder CLI 国际版", "cli", "官方 npm 包", True, PROG + "Qoder CLI", False, "国际版命令行（qodercli / qoder），读取 ~/.qoder 配置。"),
        e("cli_cn", "Qoder CLI 国内版", "cli", "官方 npm 包", True, PROG + "Qoder CN CLI", False, "国内版命令行（qoderclicn / qodercn），读取 ~/.qoder-cn 配置。"),
        e("desktop", "Qoder IDE 桌面版", "desktop", "官方 Inno 安装包", True, PROG + "QoderIDE桌面版", False, "Qoder IDE 图形桌面端（Inno 静默安装）。"),
        e("desktop_cn", "Qoder CN IDE 国内桌面版", "desktop", "官方 Inno 安装包（国内站）", True, PROG + "Qoder CN IDE", True, "Qoder CN IDE 国内桌面版，与国际版互不影响。"),
    ],
    "dsh": [
        e("cli", "DeepSeek DSH CLI", "cli", "官方 npm 包", True, PROG + "DSH CLI", False, "通过 npm 安装（命令行 dsh）。"),
        e("next", "DSH NEXT 桌面版", "desktop", "官网 NEXT 渠道 NSIS 安装包", True, PROG + "DSH NEXT", True, "DSH NEXT 新版桌面应用（官网 channel=next 渠道解析最新版并校验 GitHub SHA256，约 360 MB），与 CLI 共用 ~/.dsh 配置。"),
        e("desktop", "DSH Desktop 桌面版（原版）", "desktop", "官网原版渠道 NSIS 安装包", True, PROG + "DSH Desktop", True, "原版 DSH Desktop 桌面应用（官网默认稳定渠道，区别于 NEXT 新版），与 CLI / NEXT 共用 ~/.dsh 配置。"),
    ],
    "qwen_code": [
        e("cli", "Qwen Code CLI", "cli", "官方 npm 包", True, PROG + "Qwen Code CLI", False, "安装阿里通义千问官方 qwen 命令行（@qwen-code/qwen-code）。"),
        e("vscode_ext", "Qwen Code Companion 插件", "plugin", "VS Marketplace 官方扩展", False, "", False, "安装官方 qwenlm.qwen-code-vscode-ide-companion 扩展，与 CLI 共用 ~/.qwen/settings.json。"),
    ],
    "iflow": [e("cli", "iFlow CLI（心流）", "cli", "官方 npm 包", True, PROG + "iFlow CLI", False, "安装心流官方 @iflow-ai/iflow-cli，写 ~/.iflow/settings.json 支持自定义 OpenAI 接口。")],
    "crush": [e("cli", "Crush CLI", "cli", "官方 npm 包", True, PROG + "Crush CLI", False, "安装 Charm 开源 @charmland/crush，写 ~/.config/crush/crush.json。")],
    "mcode": [e("cli", "MiniMax MCode CLI", "cli", "官方安装脚本（自带运行时）", True, "C:\\Users\\19635\\.minimax-code", False, "官方脚本自动准备运行时并生成 mcode.cmd。")],
    "zcode": [e("desktop", "ZCode 桌面版", "desktop", "官方 NSIS 安装包", True, "C:\\Users\\19635\\AppData\\Local\\Programs\\ZCode", False, "从 Z.ai 官方安装页解析最新桌面安装包并静默安装。")],
    "grok_build": [e("cli", "Grok Build CLI", "cli", "官方 npm 包", True, PROG + "Grok Build CLI", False, "通过 npm 官方包安装。")],
    "grok_bot": [e("desktop", "Grok Bot 桌面版", "desktop", "官方 NSIS 安装包", True, PROG + "Grok Bot", True, "Grok Bot AI 队友桌面应用（云端电脑运行，约 135MB），NSIS 静默安装并支持自定义目录；仅支持官方账号登录。")],
    "copilot_cli": [e("cli", "GitHub Copilot CLI", "cli", "官方 npm 包", True, PROG + "Copilot CLI", False, "通过 npm 安装到所选目录。")],
    "opencode": [
        e("cli", "OpenCode CLI", "cli", "官方二进制压缩包（免 Node）", True, "C:\\Users\\19635\\.opencode\\bin", False, "默认安装官方稳定 1.x 最新版。"),
        e("desktop", "OpenCode 桌面版", "desktop", "官方桌面版安装包", True, PROG + "OpenCode", True, "OpenCode 官方桌面应用，与 CLI 共用配置。安装包约 166 MB。"),
        e("vscode_ext", "OpenCode VS Code 插件", "plugin", "VS Marketplace 官方扩展", False, "", False, "安装 sst-dev.opencode 扩展到 VS Code（开源）。"),
    ],
    "openclaw": [e("cli", "OpenClaw CLI", "cli", "官方 npm 包", True, PROG + "OpenClaw", False, "npm 包体积较大，安装时间可能较长。")],
    "pi": [e("cli", "Pi Coding Agent CLI", "cli", "官方 npm 包", True, PROG + "Pi CLI", False, "通过 npm 安装到所选目录。")],
    "omp": [e("cli", "OMP Coding Agent CLI", "cli", "官方预编译二进制脚本", True, "C:\\Users\\19635\\AppData\\Local\\omp", False, "官方 install.ps1 -Binary 模式。")],
    "hermes": [e("cli", "Hermes Agent CLI", "cli", "官方安装脚本（静默参数）", True, "C:\\Users\\19635\\AppData\\Local\\hermes", False, "使用官方 install.ps1 静默安装。")],
    "ccswitch": [e("desktop", "CC Switch 桌面版", "desktop", "官方便携版 ZIP（原地覆盖更新）", True, PROG + "CC Switch", False, "便携版直接解压覆盖到目标目录。")],
}


MOCK = r"""
<script>
const MOCK_MODELS = __MODELS__;
const MOCK_SETTINGS = {
  provider_name: "Evanone", base_anthropic: "https://api.evanone.com", base_openai: "https://api.evanone.com/v1",
  site_base: "https://evanone.com", username: "", login_mode: "manual",
  claude_model: "", claude_opus: "", claude_sonnet: "", claude_haiku: "", codex_model: "", gemini_model: "",
  opencode_models: [], models: [], disabled_models: [], opencode_auth: "apiKey", remember_key: false, saved_key: "",
  codex_wire_api: "responses", models_url: "", api_format: "openai", thirdparty_preset: "", thirdparty_key: "",
  target_overrides: {}
};
const MOCK_TARGETS = __TARGETS__;
const MOCK_PRESETS = __PRESETS__;
const MOCK_EDITION_SPECS = __EDITION_SPECS__;
const MOCK_VERSIONS = {
  "claude_code/cli": ["2.1.350", "2.1.358"],
  "codex/cli": ["0.175.0", "0.180.0"],
  "codex/desktop": ["26.1218.5643.0", "26.1218.6710.0"],
  "agy/cli": ["", "1.6.4"],
  "agy/desktop": ["2.43.0", "2.43.1"],
  "qoder/cli": ["", "1.2.5"],
  "qoder/cli_cn": ["1.2.0", "1.2.5"],
  "qoder/desktop": ["", "1.106.3"],
  "codebuddy/vscode_ext": ["", "5.1.46889733"],
  "codebuddy/vs_ext": ["", "4.12.12419"],
  "codebuddy/cli_native": ["", "2.191.9"],
  "codex_plus/desktop": ["2.9.15", "2.9.19"],
  "dsh/next": ["2.0.29-next", "2.0.29-next"],
  "dsh/desktop": ["2.0.18", "2.0.18"]
};
const MOCK_VS_INSTANCES = [
  { instance_id: "2717fc54", display_name: "Visual Studio Enterprise 2022", version: "17.14.37906.3", install_path: "D:////Program Files////Microsoft Visual Studio////2022////Enterprise", compatible: true, note: "兼容：可安装本 Visual Studio 插件" },
  { instance_id: "52e2ec58", display_name: "Visual Studio Enterprise 2026", version: "18.13.12412.241", install_path: "D:////Program Files////Microsoft Visual Studio////18////Insiders", compatible: false, note: "当前主版本为 18（VS 2026 或更新），本插件仅支持 Visual Studio 2022（17.x），不支持该版本" }
];
const MOCK_TX = [{ id: "1790000000000-abc123", created_at: 1790000000000, provider_name: "Evanone", key_masked: "sk-e••••9f2c", rolled_back: false, targets: [{ id: "claude_code", name: "Claude Code CLI", ok: true }, { id: "codex", name: "Codex CLI", ok: true }] }];

let MOCK_TOOL_TASKS = [];
let MOCK_TASK_SEQ = 0;
function cardForApp(appId, editionId) {
  return MOCK_TARGETS.find(x => x.app_id === appId && x.edition_id === editionId) || MOCK_TARGETS.find(x => x.id === appId) || null;
}
function mockInspectEditions(appId, editionId) {
  const specs = (MOCK_EDITION_SPECS[appId] || []).filter(e => !editionId || e.id === editionId);
  return specs.map(e => {
    const card = cardForApp(appId, e.id);
    const inst = card ? !!card.installed : false;
    const pair = MOCK_VERSIONS[appId + "/" + e.id] || ["1.0.0", "1.2.0"];
    const runningTask = MOCK_TOOL_TASKS.find(x => x.app_id === appId && x.edition_id === e.id && x.status === "running");
    let hostReady = true, hostInfo = "", vsOpts = [];
    if (e.id === "vs_ext") {
      hostReady = window.__mockVsHostReady !== false;
      vsOpts = window.__mockVsInstances || MOCK_VS_INSTANCES;
      hostInfo = hostReady ? "已检测到 1 个兼容的 Visual Studio 2022（17.x）实例（共 2 个 VS 实例）。安装/卸载前请关闭 Visual Studio。" : "检测到 Visual Studio 实例但均不兼容（本插件仅支持 Visual Studio 2022 17.x，不支持 VS 2026）。";
    } else if (e.kind === "plugin") {
      hostReady = window.__mockCodeHostReady !== false;
      hostInfo = hostReady ? "宿主已就绪：Visual Studio Code（D:\\Microsoft VS Code\\bin\\code.cmd）" : "未检测到 Visual Studio Code 命令行（code.cmd）。请先安装 Visual Studio Code 后再安装此插件。";
    }
    return Object.assign({}, e, {
      installed: inst,
      local_version: inst ? (pair[0] || "1.0.0") : "",
      latest_version: pair[1],
      update_available: !!(inst && pair[0] && pair[0] !== pair[1]),
      running: !!runningTask, task_status: runningTask ? runningTask.status : "",
      task_percent: runningTask ? runningTask.percent : 0, task_stage: runningTask ? runningTask.stage : "",
      host_ready: hostReady, host_info: hostInfo, vs_instances: vsOpts
    });
  });
}
function mockMakeTask(appId, editionId, mode, dir) {
  const ed = mockInspectEditions(appId, editionId)[0] || { label: editionId, large_download: false };
  const card = cardForApp(appId, editionId);
  const pair = MOCK_VERSIONS[appId + "/" + editionId] || ["1.0.0", "1.2.0"];
  MOCK_TASK_SEQ += 1;
  const isUn = mode === "uninstall";
  return {
    task_id: "mock-task-" + MOCK_TASK_SEQ, app_id: appId, edition_id: editionId,
    edition_label: ed.label, mode, status: "running",
    stage: isUn ? "正在卸载程序本体" : "准备安装环境", percent: 2,
    downloaded_bytes: 0, total_bytes: ed.large_download ? 850000000 : 48000000,
    logs: [(isUn ? "开始卸载 " : "开始安装 ") + (card ? card.name : appId) + "（" + ed.label + "）",
           isUn ? "保留所有配置文件与用户数据" : "目标目录：" + (dir || ed.default_dir || "Windows 系统应用目录")],
    error: null, version_before: ed.installed ? (pair[0] || "1.0.0") : "", version_after: "",
    install_dir: dir || ed.default_dir || (card && card.install_dir) || (ed.kind === "plugin" ? (editionId === "vs_ext" ? "D:\\Program Files\\Microsoft Visual Studio\\2022\\Enterprise\\Common7\\IDE\\Extensions\\evanonecode" : "C:\\Users\\19635\\.vscode\\extensions\\tencent-cloud.coding-copilot-5.1.46889733") : "Windows 系统应用目录"),
    started_at: Date.now(), finished_at: null, _ticks: 0
  };
}
function mockAdvanceTasks() {
  for (const t of MOCK_TOOL_TASKS) {
    if (t.status !== "running") continue;
    t._ticks = (t._ticks || 0) + 1;
    const isUn = t.mode === "uninstall";
    if (t._ticks >= 5) {
      if (window.__mockFailNext) {
        window.__mockFailNext = false;
        t.status = "error";
        t.stage = isUn ? "卸载失败" : "安装失败";
        t.error = "模拟下载超时：network timeout（可切换国内镜像加速或稍后重试）";
        t.finished_at = Date.now();
        t.logs.push("curl: (28) Operation timed out", "✘ 任务失败：" + t.error);
      } else {
        t.status = "done";
        t.stage = isUn ? "卸载完成（已保留个人配置）" : "完成";
        t.percent = 100;
        t.downloaded_bytes = isUn ? 0 : (t.total_bytes || 50000000);
        t.version_after = isUn ? "" : (window.__mockNextInstallVersion || t.version_before || "9.9.9");
        t.finished_at = Date.now();
        t.logs = isUn
          ? ["已执行官方静默卸载参数（退出码 0）", "已移除程序文件与启动器", "已保留用户配置目录与历史数据", "✔ 卸载完成"]
          : ["下载完成，SHA256 校验通过", "静默安装参数已执行，退出码 0", "✔ 安装完成", "可执行文件已就绪"];
        const mt = cardForApp(t.app_id, t.edition_id);
        if (mt) {
          mt.installed = !isUn;
          (mt.surfaces || []).forEach(sf => { sf.installed = !isUn; });
          if (isUn) mt.install_dir = "";
          else if (!mt.install_dir) mt.install_dir = t.install_dir || ("C:\\Tools\\" + mt.id);
          if (!window.__mockVerOverride) window.__mockVerOverride = {};
          if (!isUn && t.version_after) {
            const prevOv = window.__mockVerOverride[mt.id] || {};
            window.__mockVerOverride[mt.id] = Object.assign({}, prevOv, { local_version: t.version_after, update_available: false });
          }
        }
      }
    } else {
      t.percent = [8, 22, 48, 76][t._ticks - 1] || 85;
      t.stage = isUn
        ? (t._ticks < 3 ? "正在运行官方卸载器" : "正在清理程序文件与启动器")
        : (t._ticks < 4 ? "正在下载安装包" : "正在静默安装（无弹窗）");
      t.downloaded_bytes = isUn ? 0 : Math.round((t.total_bytes || 50000000) * (t.percent / 100));
      t.logs.push(`[mock] ${t.stage} ${Math.round(t.percent)}%`);
    }
  }
}
window.__mockTasks = MOCK_TOOL_TASKS;
window.__mockSetCardInstalled = (id, inst) => {
  const c = MOCK_TARGETS.find(x => x.id === id);
  if (c) { c.installed = !!inst; (c.surfaces || []).forEach(s => s.installed = !!inst); }
  const live = typeof targets !== "undefined" && Array.isArray(targets) ? targets.find(x => x.id === id) : null;
  if (live) { live.installed = !!inst; (live.surfaces || []).forEach(s => s.installed = !!inst); }
  return c;
};
window.__mockPushRunning = (appId, editionId, mode) => {
  const t = mockMakeTask(appId, editionId, mode || "install");
  t.percent = 42; t._ticks = 2; t.stage = mode === "uninstall" ? "正在运行官方卸载器" : "正在下载安装包";
  MOCK_TOOL_TASKS.push(t);
  return t.task_id;
};

let MOCK_SETTINGS_LIVE = JSON.parse(JSON.stringify(MOCK_SETTINGS));
const MOCK_EXISTING = { env: { OLD: "1", KEEP: "yes", ANTHROPIC_AUTH_TOKEN: "sk-old-00001111" }, permissions: { allow: ["Bash(ls)"] } };
function mockMerge(t, p) { const o = Object.assign({}, t); for (const k of Object.keys(p)) { if (p[k] === null) delete o[k]; else if (typeof p[k] === "object" && !Array.isArray(p[k]) && typeof o[k] === "object") o[k] = mockMerge(o[k], p[k]); else o[k] = p[k]; } return o; }
function maskKey(s, key) { return key && key.length > 10 ? s.split(key).join(key.slice(0,4) + "••••" + key.slice(-4)) : s; }
function mockBuildPlans(targetIds, st) {
  return targetIds.map(id => {
    if ((window.__mockPlanErrorIds || []).includes(id)) {
      const t = MOCK_TARGETS.find(x => x.id === id) || { name: id };
      return { id, name: t.name, ok: false, error: "目标配置文件不是合法 JSON（模拟第 12 行逗号错误），已拒绝写入保护原文件", files: [], warnings: [], hint: "" };
    }
    if (id === "grok_bot") {
      return { id, name: "Grok Bot 桌面版", ok: true, error: null, files: [],
        warnings: ["能力差异：Grok Bot 是运行在云端电脑上的 AI 队友应用，使用官方账号登录与云端 Vault/Secrets 管理凭据，不支持本地写入第三方 API Key / Base URL，本次已安全跳过配置写入（0 个文件被修改）。"],
        hint: "打开 Grok Bot 桌面版登录官方账号后即可使用；若需接入自定义接口请使用 Grok Build CLI 卡片。" };
    }
    if (id === "codebuddy_vs") {
      return { id, name: "CodeBuddy Visual Studio 插件", ok: true, error: null, files: [],
        warnings: ["能力差异：CodeBuddy Visual Studio 插件仅支持腾讯云官方账号登录，不支持第三方 API Key / Base URL，本次已安全跳过配置写入（0 个文件被修改）。"],
        hint: "请在 Visual Studio 2022 中通过菜单「工具 → CodeBuddy」登录官方账号使用" };
    }
    const t = MOCK_TARGETS.find(x => x.id === id) || { name: id, path_hint: "~/.config/" + id + ".json" };
    const isOai = t.path_hint.includes("toml") || t.id.includes("codex");
    return {
      id, name: t.name, ok: true, error: null,
      files: [{ path: "C:\\Users\\19635\\" + t.path_hint.replace(/^~\//, "").replace(/%LOCALAPPDATA%/i, "AppData/Local"), action: "modify", changes: [
        { field: isOai ? "model_providers.evanone.base_url" : "env.ANTHROPIC_BASE_URL", before: "https://api.anthropic.com", after: isOai ? st.base_openai : st.base_anthropic },
        { field: isOai ? "model_providers.evanone.wire_api" : "env.ANTHROPIC_AUTH_TOKEN", before: "（未设置）", after: isOai ? (st.codex_wire_api || "responses") : "sk-e••••9f2c" },
        { field: "model", before: "（默认）", after: st.claude_model || st.codex_model || (st.models && st.models[0]) || "auto" }
      ], note: null }],
      warnings: [], hint: "重启应用后生效。"
    };
  });
}

window.__TAURI__ = { core: { invoke: async (cmd, args) => {
  if (window.__mockFailCmds && window.__mockFailCmds[cmd]) {
    const spec = window.__mockFailCmds[cmd];
    const msg = (spec && typeof spec === "object") ? spec.message : String(spec);
    if (spec && typeof spec === "object" && spec.once) delete window.__mockFailCmds[cmd];
    throw new Error(msg);
  }
  if (cmd === "load_settings") return JSON.parse(JSON.stringify(MOCK_SETTINGS_LIVE));
  if (cmd === "save_settings") { MOCK_SETTINGS_LIVE = JSON.parse(JSON.stringify(args.settings)); return null; }
  if (cmd === "list_provider_presets") return JSON.parse(JSON.stringify(MOCK_PRESETS));
  if (cmd === "open_external") { window.__openedUrls = window.__openedUrls || []; window.__openedUrls.push(args.url); return null; }
  if (cmd === "open_target_location") {
    const c = MOCK_TARGETS.find(x => x.id === args.targetId);
    const dir = (c && (c.install_dir || c.path_hint)) || ("C:\\Mock\\" + args.targetId);
    window.__openedPaths = window.__openedPaths || [];
    window.__openedPaths.push({ targetId: args.targetId, dir });
    return dir;
  }
  if (cmd === "probe_target_versions") {
    await new Promise(r => setTimeout(r, window.__mockVerDelay ?? 30));
    const sample = {
      codex_desktop: { local_version: "26.1218.5643.0", latest_version: "26.1218.6710.0", update_available: true },
      workbuddy: { local_version: "5.12.2", latest_version: "5.13.2", update_available: true },
      claude_desktop: { local_version: "19.56994.1.0", latest_version: "19.39161.7", update_available: false },
      codebuddy_vs: { local_version: "", latest_version: "4.12.12419", update_available: false },
      codebuddy_vscode: { local_version: "2.1.19", latest_version: "2.1.19", update_available: false },
      grok_bot: { local_version: "1.12.0", latest_version: "1.15.1", update_available: true },
    };
    const list = MOCK_TARGETS.map(c => {
      const base = sample[c.id] || { local_version: "1.0.0", latest_version: "1.0.0", update_available: false };
      const ov = (window.__mockVerOverride || {})[c.id] || {};
      const m = Object.assign({}, base, ov);
      return {
        id: c.id,
        installed: !!c.installed,
        local_version: c.installed ? m.local_version : "",
        latest_version: c.installed ? m.latest_version : "",
        update_available: !!(c.installed && m.update_available),
        latest_checked: !!c.installed,
      };
    });
    window.__lastVersionProbeArgs = args;
    if (Array.isArray(args.cardIds)) {
      (window.__targetedVersionProbes = window.__targetedVersionProbes || []).push(args.cardIds.slice());
      return list.filter(x => args.cardIds.includes(x.id));
    }
    return list;
  }
  if (cmd === "launch_target_app" || cmd === "restart_target_app") {
    const c = MOCK_TARGETS.find(x => x.id === args.targetId) || { name: args.targetId };
    const act = cmd === "restart_target_app" ? "restart" : "launch";
    const key = act === "restart" ? "__restartedTargets" : "__launchedTargets";
    window[key] = window[key] || [];
    window[key].push({ targetId: args.targetId, action: act });
    return { target_id: args.targetId, name: c.name, action: act, message: (act === "restart" ? "已重启 " : "已启动 ") + c.name, detail: "mock", closed_count: act === "restart" ? 2 : 0 };
  }
  if (cmd === "get_target_draft") {
    if (args.id === "ccswitch") return { id: args.id, name: "CC Switch", is_ccswitch: true, db_path: "C:\\Users\\19635\\.cc-switch\\cc-switch.db", files: [], warnings: [], note: "CC Switch 写入 SQLite 数据库（providers 表），可自定义数据库路径。" };
    const isToml = args.id.includes("codex") || args.id.includes("kimi");
    if (isToml) return { id: args.id, name: args.id, is_ccswitch: false, db_path: "", warnings: [], note: "预填模板", files: [
      { path: "C:\\Users\\19635\\.codex\\config.toml", format: "toml", merge: false, content: 'model_provider = "evanone"\n\n[model_providers.evanone]\nbase_url = "' + args.settings.base_openai + '"\nwire_api = "' + (args.settings.codex_wire_api || "responses") + '"\n' }
    ] };
    return { id: args.id, name: args.id, is_ccswitch: false, db_path: "", warnings: [], note: "预填模板（已包含原有配置）", files: [
      { path: "C:\\Users\\19635\\.claude\\settings.json", format: "json", merge: false, content: JSON.stringify({ env: { ANTHROPIC_BASE_URL: args.settings.base_anthropic, ANTHROPIC_AUTH_TOKEN: args.key || "sk-evanone-demo-key-00009f2c" }, permissions: { allow: ["Bash(ls)"] } }, null, 2) }
    ] };
  }
  if (cmd === "preview_target_override") {
    const key = args.key || "";
    const sub = (s) => String(s).replace(/\{\{key\}\}/g, key).replace(/\{\{base_openai\}\}/g, args.settings.base_openai || "").replace(/\{\{base_anthropic\}\}/g, args.settings.base_anthropic || "").replace(/\{\{codex_wire_api\}\}/g, args.settings.codex_wire_api || "responses");
    const ov = args.overrideCfg || {};
    if (ov.db_path !== undefined && args.id === "ccswitch" && (!ov.files || !ov.files.length)) {
      return { id: args.id, name: "CC Switch", ok: true, error: null, warnings: [], hint: null,
        files: [{ path: ov.db_path || "C:\\Users\\19635\\.cc-switch\\cc-switch.db", action: "db", changes: [{ field: "providers[evanone-claude]", before: "（不存在）", after: "新增 Evanone" }], note: null }],
        details: [{ path: ov.db_path || "C:\\Users\\19635\\.cc-switch\\cc-switch.db", action: "db", format: "json", merge: true, before: "（写入数据库 providers 表）", after: maskKey(JSON.stringify([{ settings_config: { env: { ANTHROPIC_AUTH_TOKEN: key } } }], null, 2), key) }] };
    }
    if (!ov.files || !ov.files.length) return { id: args.id, name: args.id, ok: false, error: "没有任何文件条目", files: [], details: [], warnings: [] };
    const details = [], files = [];
    for (const r of ov.files) {
      if (!r.path || !r.path.trim()) return { id: args.id, name: args.id, ok: false, error: "写入位置（文件路径）不能为空", files: [], details: [], warnings: [] };
      const fmt = r.format || "json";
      let after = sub(r.content);
      let changes = [];
      if (fmt === "json") {
        try { JSON.parse(after); } catch (e) { return { id: args.id, name: args.id, ok: false, error: r.path + " 的内容不是合法 JSON：" + e.message, files: [], details: [], warnings: [] }; }
        if (r.merge) {
          const merged = mockMerge(MOCK_EXISTING, JSON.parse(after));
          after = JSON.stringify(merged, null, 2);
          changes = [{ field: "env.ANTHROPIC_AUTH_TOKEN", before: "sk-o••••1111", after: maskKey(key, key) || "sk-..." }, { field: "env.OLD", before: "1", after: merged.env.OLD === undefined ? "（已删除）" : merged.env.OLD }];
        } else {
          changes = [{ field: "env.ANTHROPIC_BASE_URL", before: "https://api.anthropic.com", after: args.settings.base_anthropic }];
        }
      } else if (fmt === "toml") {
        if (after.includes("INVALID_TOML")) return { id: args.id, name: args.id, ok: false, error: "TOML 解析失败", files: [], details: [], warnings: [] };
      }
      const act = after === JSON.stringify(MOCK_EXISTING, null, 2) ? "unchanged" : "modify";
      details.push({ path: r.path, action: act, format: fmt, merge: !!r.merge, before: maskKey(JSON.stringify(MOCK_EXISTING, null, 2), key), after: maskKey(after, key) });
      files.push({ path: r.path, action: act, changes, note: null });
    }
    return { id: args.id, name: args.id, ok: true, error: null, files, details, warnings: ov.files.length ? ["当前使用「自定义写入」规则"] : [], hint: null };
  }
  if (cmd === "inspect_tool_install") {
    const eds = mockInspectEditions(args.appId, args.editionId);
    return { app_id: args.appId, name: (eds[0] || {}).label || args.appId, editions: eds };
  }
  if (cmd === "start_tool_install") {
    window.__lastStartArgs = Object.assign({}, args);
    if (args.appId === "codebuddy" && args.editionId === "vs_ext" && args.instanceId === "52e2ec58") {
      throw new Error("所选 Visual Studio 实例为 VS 2026（18.x），本插件仅支持 VS 2022 17.x");
    }
    const ed = mockInspectEditions(args.appId, args.editionId)[0] || { label: args.editionId };
    const t = mockMakeTask(args.appId, args.editionId, args.mode || (ed.installed ? "update" : "install"), args.dir);
    MOCK_TOOL_TASKS.push(t);
    return JSON.parse(JSON.stringify(t));
  }
  if (cmd === "uninstall_tool_app") {
    const c = MOCK_TARGETS.find(x => x.id === args.targetId);
    if (!c || !c.installed) throw new Error("当前版本未安装，无法卸载");
    const t = mockMakeTask(c.app_id, c.edition_id, "uninstall", c.install_dir);
    MOCK_TOOL_TASKS.push(t);
    return JSON.parse(JSON.stringify(t));
  }
  if (cmd === "get_tool_task") {
    mockAdvanceTasks();
    const t = MOCK_TOOL_TASKS.find(x => x.task_id === args.taskId);
    return t ? JSON.parse(JSON.stringify(t)) : null;
  }
  if (cmd === "list_tool_tasks") {
    mockAdvanceTasks();
    return JSON.parse(JSON.stringify(MOCK_TOOL_TASKS.filter(t => t.status === "running" || (t.finished_at && Date.now() - t.finished_at < 900000)).slice(-20)));
  }
  if (cmd === "pick_install_dir") {
    window.__pickedDirs = window.__pickedDirs || [];
    window.__pickedDirs.push(args.defaultDir);
    return window.__mockPickedPath !== undefined ? window.__mockPickedPath : "D:\\CustomTools\\PickedApp";
  }
  if (cmd === "app_info") return { home: "C:\\Users\\19635", data_dir: "C:\\Users\\19635\\AppData\\Roaming\\com.evanone.connect", version: window.__mockAppVersion || __APP_VERSION__ };
  if (cmd === "check_app_update") {
    const cfg = window.__mockAppUpdate || {};
    if (cfg.failCheck) throw new Error(typeof cfg.failCheck === "string" ? cfg.failCheck : "模拟网络失败：无法连接 GitHub Releases");
    const cur = window.__mockAppVersion || __APP_VERSION__;
    const latest = cfg.latest_version || cur;
    const hasNew = cfg.update_available !== undefined ? !!cfg.update_available : latest !== cur;
    return {
      current_version: cur,
      latest_version: latest,
      update_available: hasNew,
      tag: "v" + latest,
      download_url: "https://github.com/lxy798132784/evanone-connect/releases/download/v" + latest + "/Evanone.Connect_" + latest + "_x64-setup.exe",
      release_page_url: "https://github.com/lxy798132784/evanone-connect/releases/tag/v" + latest,
      release_notes: cfg.release_notes !== undefined ? cfg.release_notes : "- 示例更新条目：修复了某工具安装渠道解析问题\n- 优化了左下角版本号与更新体验"
    };
  }
  if (cmd === "start_app_update") {
    const cfg = window.__mockAppUpdate || {};
    window.__appUpdateStarted = (window.__appUpdateStarted || 0) + 1;
    window.__appUpdateMockPhase = 0;
    window.__appUpdateMockErr = cfg.installError ? (typeof cfg.installError === "string" ? cfg.installError : "模拟下载失败：连接中断") : "";
    return null;
  }
  if (cmd === "get_app_update_progress") {
    const cfg = window.__mockAppUpdate || {};
    if (window.__appUpdateMockErr) {
      window.__appUpdateMockPhase = (window.__appUpdateMockPhase || 0) + 1;
      if (window.__appUpdateMockPhase < 2) return { status: "running", percent: 20, stage: "正在下载安装包…", message: "" };
      return { status: "error", percent: 0, stage: "自动更新失败", message: window.__appUpdateMockErr };
    }
    window.__appUpdateMockPhase = (window.__appUpdateMockPhase || 0) + 1;
    const ph = window.__appUpdateMockPhase;
    if (ph < 3) return { status: "running", percent: ph * 25, stage: "正在下载安装包（模拟）", message: "" };
    return { status: "installing", percent: 100, stage: "安装即将开始，软件会自动关闭并重启…", message: "" };
  }
  if (cmd === "detect_targets") return JSON.parse(JSON.stringify(MOCK_TARGETS));
  if (cmd === "site_login") return { ok: true, access_token: "tok", notice: null,
    user: { id: 7, username: "lxy798132784", display_name: "lxy", quota: 12345000, used_quota: 2500000, balance: 24.69, group: "default" },
    keys: [ { id: 1, name: "默认 Key", key: "sk-evanone-demo-key-00009f2c", masked: "sk-e••••9f2c", status: 1, unlimited_quota: true, remain_quota: 0 },
            { id: 2, name: "给 Claude Code 用", key: "sk-evanone-demo-key-1111abcd", masked: "sk-e••••abcd", status: 1, unlimited_quota: false, remain_quota: 5000000 } ] };
  if (cmd === "fetch_models") {
    const st = args.settings || {};
    window.__fetchCalls = window.__fetchCalls || [];
    window.__fetchCalls.push({ key: args.key, base_openai: st.base_openai, models_url: st.models_url, api_format: st.api_format });
    const list = st.api_format === "gemini" ? ["gemini-2.5-pro", "gemini-2.5-flash", "gemini-3-pro"]
      : st.base_openai && st.base_openai.includes("deepseek") ? ["deepseek-chat", "deepseek-reasoner"]
      : MOCK_MODELS;
    return { models: list, source: (st.models_url || st.base_openai || "https://api.evanone.com/v1") + (st.models_url ? "" : "/models"), tried: [] };
  }
  if (cmd === "preview_import") return mockBuildPlans(args.targets, args.settings);
  if (cmd === "apply_import") return { tx_id: "1790000000000-abc123", can_rollback: true,
    results: mockBuildPlans(args.targets, args.settings).map((p, idx) => {
      if (window.__mockApplyPartialFail && idx === 0) return { id: p.id, name: p.name, ok: false, message: "模拟写入被拒绝：Access is denied (os error 5)", details: ["文件仍被占用或未授权，已自动回滚该文件"] };
      return { id: p.id, name: p.name, ok: true, message: p.files.length ? ("已写入 " + p.files.length + " 处配置。") : "未写入任何配置文件（仅支持官方账号登录，详见说明）", details: (p.warnings || []).concat(p.hint ? [p.hint] : []) };
    }) };
  if (cmd === "rollback_transaction") return [{ id: "claude_code", name: "Claude Code CLI", ok: true, message: "已恢复到导入前的状态。", details: [] }];
  if (cmd === "list_transactions") return MOCK_TX;
  return null;
} } };

// 测试可插拔钩子：允许浏览器测试模拟慢全量探测、慢 detect_targets 等竞态
const __mockInvokeBase = window.__TAURI__.core.invoke;
window.__TAURI__.core.invoke = (cmd, args) => {
  if (typeof window.__mockInvokeHook === "function") {
    return Promise.resolve(window.__mockInvokeHook(cmd, args || {}, __mockInvokeBase)).then(r => r === undefined ? __mockInvokeBase(cmd, args || {}) : r);
  }
  return __mockInvokeBase(cmd, args || {});
};

const AUTO = __AUTO__;
function setVal(sel, v) { const el = document.querySelector(sel); if (!el) return; el.value = v; el.dispatchEvent(new Event("input", { bubbles: true })); }
window.addEventListener("load", () => {
  if (!AUTO) return;
  setTimeout(async () => {
    if (AUTO === "home") {
      setVal("#key", "sk-evanone-demo-key-00009f2c");
      document.querySelector("#fetchModelsBtn").click();
      setTimeout(() => {
        const chip = document.querySelector('.m-chip[data-id="gpt-5.4-mini"]');
        if (chip) chip.click();
        const chip2 = document.querySelector('.m-chip[data-id="claude-haiku-4-5"]');
        if (chip2) chip2.click();
      }, 350);
    } else if (AUTO === "account") {
      document.querySelector('#modeSwitch button[data-mode="account"]').click();
      setVal("#accUser", "lxy798132784");
      setVal("#accPass", "demo-password");
      document.querySelector("#loginBtn").click();
    } else if (AUTO === "modal") {
      setVal("#key", "sk-evanone-demo-key-00009f2c");
      document.querySelector("#fetchModelsBtn").click();
      setTimeout(() => document.querySelector("#previewBtn").click(), 400);
    } else if (AUTO === "install") {
      document.querySelector('.nav-item[data-nav="targets"]').click();
      document.querySelector('#targetFilter button[data-filter="all"]').click();
      setTimeout(() => document.querySelector('#targets .target[data-id="codex_desktop"] .t-install').click(), 350);
    } else if (AUTO === "targets") {
      document.querySelector('.nav-item[data-nav="targets"]').click();
      document.querySelector('#targetFilter button[data-filter="all"]').click();
    } else if (AUTO === "thirdparty") {
      document.querySelector('#modeSwitch button[data-mode="thirdparty"]').click();
      setTimeout(() => {
        const card = document.querySelector('.tp-card[data-pid="deepseek"]');
        if (card) card.click();
      }, 300);
    } else if (AUTO === "uninstall") {
      document.querySelector('.nav-item[data-nav="targets"]').click();
      document.querySelector('#targetFilter button[data-filter="all"]').click();
      setTimeout(() => document.querySelector('#targets .target[data-id="codex"] .t-uninstall').click(), 350);
    }
  }, 450);
});
</script>
"""


def build(name: str, auto: str) -> None:
    html = (UI / "index.html").read_text(encoding="utf-8")
    css = (UI / "style.css").read_text(encoding="utf-8")
    js = (UI / "app.js").read_text(encoding="utf-8")
    svg = (UI / "assets" / "symbol.svg").read_text(encoding="utf-8")
    font_b64 = base64.b64encode((UI / "fonts" / "SpaceGrotesk.ttf").read_bytes()).decode()

    css = css.replace('url("fonts/SpaceGrotesk.ttf") format("truetype")', f'url(data:font/ttf;base64,{font_b64}) format("truetype")')
    html = html.replace(
        '<img class="logo" src="assets/symbol.svg" alt="Evanone" />',
        '<span class="logo">' + re.sub(r"<svg ", '<svg width="46" height="46" ', svg, count=1) + "</span>",
    )
    html = html.replace('<link rel="stylesheet" href="style.css" />', '<base href="../ui/" />\n  <style>\n' + css + '\n</style>')
    mock = (
        MOCK.replace("__MODELS__", json.dumps(MODELS, ensure_ascii=False))
        .replace("__TARGETS__", json.dumps(load_catalog(), ensure_ascii=False))
        .replace("__PRESETS__", json.dumps(load_presets(), ensure_ascii=False))
        .replace("__EDITION_SPECS__", json.dumps(EDITION_SPECS, ensure_ascii=False))
        .replace("__AUTO__", json.dumps(auto))
        .replace("__APP_VERSION__", json.dumps(json.loads((ROOT / "src-tauri" / "tauri.conf.json").read_text(encoding="utf-8"))["version"]))
    )
    html = html.replace('<script src="app.js"></script>', mock + "\n<script>\n" + js + "\n</script>")
    (OUT / name).write_text(html, encoding="utf-8")
    print("written", name, len(html))


if __name__ == "__main__":
    build("preview-home.html", "home")
    build("preview-account.html", "account")
    build("preview-modal.html", "modal")
    build("preview-install.html", "install")
    build("preview-targets.html", "targets")
    build("preview-thirdparty.html", "thirdparty")
    build("preview-uninstall.html", "uninstall")
