"""生成自包含的界面预览页（模拟 Tauri 后端），用于无头浏览器截图检查 UI。
用法：python dev/gen_preview.py  → 产出 dev/preview-*.html
"""
import base64
import pathlib
import re

ROOT = pathlib.Path(__file__).resolve().parent.parent
UI = ROOT / "ui"
OUT = ROOT / "dev"

MODELS = [
    "claude-haiku-4-5", "claude-opus-4-6", "claude-sonnet-4-6",
    "deepseek-v3.2", "gemini-2.5-pro", "gemini-2.5-flash", "gpt-5.4-codex", "gpt-5.4-mini", "kimi-k2.5",
]

MOCK = r"""
<script>
const MOCK_MODELS = __MODELS__;
const MOCK_SETTINGS = {
  provider_name: "Evanone", base_anthropic: "https://api.evanone.com", base_openai: "https://api.evanone.com/v1",
  site_base: "https://evanone.com", username: "", login_mode: "manual",
  claude_model: "", claude_opus: "", claude_sonnet: "", claude_haiku: "", codex_model: "",
  opencode_models: [], models: [], disabled_models: [], opencode_auth: "apiKey", remember_key: false, saved_key: ""
};
const MOCK_TARGETS = [{"id":"claude_code","name":"Claude Code","description":"写入 ~/.claude/settings.json 的 env 字段（ANTHROPIC_BASE_URL / ANTHROPIC_AUTH_TOKEN），Claude Code CLI 使用","path_hint":"~/.claude/settings.json","installed":true,"supported":true,"notes":[],"surfaces":[{"kind":"cli","name":"CLI","installed":true}]},{"id":"claude_desktop","name":"Claude 桌面版","description":"写入 Claude 桌面版的第三方推理（3p）配置：%LOCALAPPDATA%\\Claude-3p\\configLibrary，并把模型列表设为你在上面启用的模型","path_hint":"%LOCALAPPDATA%\\Claude-3p\\configLibrary","installed":true,"supported":true,"notes":[],"surfaces":[{"kind":"desktop","name":"桌面版","installed":true}]},{"id":"codex","name":"Codex","description":"写入 ~/.codex/config.toml 的 [model_providers.evanone] 与 ~/.codex/auth.json（CLI / 桌面版 / Codex++ 共用）","path_hint":"~/.codex/config.toml","installed":true,"supported":true,"notes":[],"surfaces":[{"kind":"cli","name":"CLI","installed":false},{"kind":"desktop","name":"桌面版","installed":true},{"kind":"host","name":"Codex++","installed":true}]},{"id":"opencode","name":"OpenCode","description":"在 ~/.config/opencode/opencode.json 注册 evanone 供应商并设为默认模型","path_hint":"~/.config/opencode/opencode.json","installed":false,"supported":true,"notes":[],"surfaces":[{"kind":"cli","name":"CLI","installed":false}]},{"id":"ccswitch","name":"CC Switch","description":"把 Evanone 写入 CC Switch 的供应商列表（Claude + Codex 两组），在 CC Switch 里点启用","path_hint":"~/.cc-switch/cc-switch.db","installed":true,"supported":true,"notes":[],"surfaces":[{"kind":"desktop","name":"桌面版","installed":true}]},{"id":"gemini_cli","name":"Gemini CLI","description":"写入 ~/.gemini/.env：GEMINI_API_KEY、GOOGLE_GEMINI_BASE_URL、GEMINI_MODEL","path_hint":"~/.gemini/.env","installed":true,"supported":true,"notes":[],"surfaces":[{"kind":"cli","name":"CLI","installed":true}]},{"id":"workbuddy","name":"WorkBuddy","description":"写入 ~/.workbuddy/models.json：为每个启用的模型加一条自定义模型（Evanone）","path_hint":"~/.workbuddy/models.json","installed":true,"supported":true,"notes":[],"surfaces":[{"kind":"desktop","name":"桌面版","installed":true}]},{"id":"codebuddy","name":"CodeBuddy","description":"写入 ~/.codebuddy/models.json：为每个启用的模型加一条自定义模型（Evanone）","path_hint":"~/.codebuddy/models.json","installed":true,"supported":true,"notes":[],"surfaces":[{"kind":"desktop","name":"桌面版","installed":true}]},{"id":"openclaw","name":"OpenClaw","description":"写入 ~/.openclaw/openclaw.json（JSON5）：models.providers.evanone 并把默认模型指向 evanone","path_hint":"~/.openclaw/openclaw.json","installed":false,"supported":true,"notes":[],"surfaces":[{"kind":"cli","name":"CLI","installed":false}]},{"id":"hermes","name":"Hermes","description":"写入 %LOCALAPPDATA%\\hermes\\config.yaml：model 块 + custom_providers 新增 Evanone","path_hint":"%LOCALAPPDATA%\\hermes\\config.yaml","installed":false,"supported":true,"notes":[],"surfaces":[{"kind":"cli","name":"CLI","installed":false}]},{"id":"pi","name":"pi","description":"写入 ~/.pi/agent/models.json 的 providers.evanone（baseUrl / api / apiKey / models）","path_hint":"~/.pi/agent/models.json","installed":false,"supported":true,"notes":[],"surfaces":[{"kind":"cli","name":"CLI","installed":false}]},{"id":"kimi","name":"Kimi Code","description":"写入 ~/.kimi-code/config.toml 的 [providers.evanone]、[models.\"evanone/*\"] 与 default_model","path_hint":"~/.kimi-code/config.toml","installed":false,"supported":true,"notes":[],"surfaces":[{"kind":"cli","name":"CLI","installed":false}]},{"id":"zcode","name":"ZCode","description":"写入 ~/.zcode/v2/provider_config.json 的 providerConfigRules.providerRules 个人供应商层","path_hint":"~/.zcode/v2/provider_config.json","installed":false,"supported":true,"notes":[],"surfaces":[{"kind":"cli","name":"CLI","installed":false}]},{"id":"qoder","name":"Qoder","description":"写入 Qoder CLI 的 settings.json（国际版 ~/.qoder 与国内版 ~/.qoder-cn）的 providers.evanone","path_hint":"~/.qoder / ~/.qoder-cn/settings.json","installed":false,"supported":true,"notes":[],"surfaces":[{"kind":"cli","name":"国际版","installed":false},{"kind":"cli","name":"国内版","installed":false}]},{"id":"grok_build","name":"Grok Build","description":"写入 ~/.grok/config.toml 的 [models].default 与 [model.\"evanone/*\"]","path_hint":"~/.grok/config.toml","installed":false,"supported":true,"notes":[],"surfaces":[{"kind":"cli","name":"CLI","installed":false}]},{"id":"dsh","name":"DeepSeek Harness","description":"写入 ~/.dsh/.credentials.yaml 与各 profile 的 cordis.patch.yml（llm-pi-ai 供应商）","path_hint":"~/.dsh/.credentials.yaml + cordis.patch.yml","installed":true,"supported":true,"notes":[],"surfaces":[{"kind":"cli","name":"CLI","installed":true}]},{"id":"agy","name":"Antigravity","description":"写入 ~/.gemini/config/config.json 的 Enterprise Gateway（gateway 与 models）","path_hint":"~/.gemini/config/config.json","installed":true,"supported":true,"notes":[],"surfaces":[{"kind":"cli","name":"CLI / 桌面版","installed":true}]},{"id":"omp","name":"Oh My Pi (omp)","description":"写入 ~/.omp/agent/models.yml 的 providers.evanone","path_hint":"~/.omp/agent/models.yml","installed":false,"supported":true,"notes":[],"surfaces":[{"kind":"cli","name":"CLI","installed":false}]},{"id":"mcode","name":"MCode","description":"写入 ~/.minimax/config.yaml 的 custom_provider.evanone","path_hint":"~/.minimax/config.yaml","installed":false,"supported":true,"notes":[],"surfaces":[{"kind":"cli","name":"CLI","installed":false}]},{"id":"copilot_cli","name":"GitHub Copilot CLI","description":"写入 ~/.copilot/providers.json 的 providers / models（BYOK 自带模型）","path_hint":"~/.copilot/providers.json","installed":true,"supported":true,"notes":[],"surfaces":[{"kind":"cli","name":"CLI","installed":true}]}];
const MOCK_PLANS = [
  { id: "claude_code", name: "Claude Code", ok: true, error: null, files: [{ path: "C:\\Users\\19635\\.claude\\settings.json", action: "modify", changes: [
      { field: "env.ANTHROPIC_BASE_URL", before: "（未设置）", after: "https://api.evanone.com" },
      { field: "env.ANTHROPIC_AUTH_TOKEN", before: "（未设置）", after: "sk-e••••9f2c" },
      { field: "env.ANTHROPIC_MODEL", before: "（未设置）", after: "claude-sonnet-4-6" } ], note: null }],
    warnings: [], hint: "重新打开 Claude Code（或新开一个终端）后生效。" },
  { id: "claude_desktop", name: "Claude 桌面版", ok: true, error: null, files: [
      { path: "C:\\Users\\19635\\AppData\\Local\\Claude-3p\\claude_desktop_config.json", action: "modify", changes: [{ field: "deploymentMode", before: "1p", after: "3p" }], note: "开启第三方推理（3p）模式；其他偏好项保持不变" },
      { path: "C:\\Users\\19635\\AppData\\Local\\Claude-3p\\configLibrary\\3f9a1c2e-....json", action: "create", changes: [{ field: "configLibrary/3f9a1c2e.json", before: "（不存在）", after: "新增供应商配置（gateway）：6 个模型" }], note: "inferenceProvider = gateway，baseUrl = https://api.evanone.com，模型 6 个" },
      { path: "C:\\Users\\19635\\AppData\\Local\\Claude-3p\\configLibrary\\_meta.json", action: "modify", changes: [{ field: "_meta.json · appliedId", before: "00000000-...-157210（CC Switch）", after: "3f9a1c2e-...（Evanone）" }], note: null }],
    warnings: [], hint: "完全退出并重新打开 Claude 桌面版后生效（第三方推理模式）。" },
  { id: "codex", name: "Codex", ok: true, error: null, files: [
      { path: "C:\\Users\\19635\\.codex\\config.toml", action: "modify", changes: [
        { field: "model_provider", before: "custom", after: "evanone" },
        { field: "model", before: "gpt-5.5", after: "gpt-5.4-codex" },
        { field: "model_providers.evanone", before: "（不存在）", after: "新增：base_url = https://api.evanone.com/v1，wire_api = responses" } ], note: null }],
    warnings: ["如你同时使用 ChatGPT 官方登录，本次会替换 ~/.codex/auth.json 里的 OPENAI_API_KEY（原文件已备份，可随时回滚）。"], hint: "完全退出并重新打开 Codex 后生效。" },
  { id: "ccswitch", name: "CC Switch", ok: true, error: null, files: [{ path: "C:\\Users\\19635\\.cc-switch\\cc-switch.db", action: "db", changes: [
      { field: "providers[evanone-claude]", before: "（不存在）", after: "新增 Evanone（Claude Code 分组）" },
      { field: "providers[evanone-codex]", before: "（不存在）", after: "新增 Evanone（Codex 分组）" } ], note: "写入位置：CC Switch 数据库的 providers 表（evanone-claude / evanone-codex）" }],
    warnings: ["检测到 CC Switch 正在运行：导入后请重启 CC Switch，新的供应商才会出现。"], hint: "打开 CC Switch，在 Claude / Codex 分组里选择 Evanone 并启用。" }
];
const MOCK_TX = [{ id: "1790000000000-abc123", created_at: 1790000000000, provider_name: "Evanone", key_masked: "sk-e••••9f2c", rolled_back: false, targets: [{ id: "claude_code", name: "Claude Code", ok: true }, { id: "codex", name: "Codex", ok: true }] }];


const MOCK_EDITION_MAP = {
  codex: [
    { id: "cli", label: "Codex CLI（命令行）", kind: "cli", method_label: "官方 GitHub 二进制包（免 Node）", supports_custom_dir: true, default_dir: "C:\\Users\\19635\\AppData\\Local\\Programs\\OpenAI\\Codex\\bin", large_download: false, note: "下载官方 codex.exe 压缩包并解压到所选目录，自动校验并加入 PATH。" },
    { id: "desktop", label: "Codex 桌面版（ChatGPT 应用）", kind: "desktop", method_label: "官方 MSIX 包", supports_custom_dir: false, default_dir: "", large_download: true, note: "安装包约 850 MB，下载耗时较长；MSIX 安装到系统目录，不支持自定义目录。" }
  ],
  qoder: [
    { id: "cli", label: "Qoder CLI 国际版", kind: "cli", method_label: "官方 npm 包", supports_custom_dir: true, default_dir: "C:\\Users\\19635\\AppData\\Local\\Programs\\Qoder CLI", large_download: false, note: "国际版命令行（qodercli）。" },
    { id: "cli_cn", label: "Qoder CLI 国内版", kind: "cli", method_label: "官方 npm 包", supports_custom_dir: true, default_dir: "C:\\Users\\19635\\AppData\\Local\\Programs\\Qoder CN CLI", large_download: false, note: "国内版命令行（qoderclicn）。" },
    { id: "desktop", label: "Qoder IDE 桌面版", kind: "desktop", method_label: "官方 Inno 安装包", supports_custom_dir: true, default_dir: "C:\\Users\\19635\\AppData\\Local\\Programs\\Qoder IDE", large_download: false, note: "Qoder IDE 图形桌面端。" }
  ],
  agy: [
    { id: "cli", label: "Antigravity CLI（命令行）", kind: "cli", method_label: "官方原生二进制（SHA512 校验）", supports_custom_dir: true, default_dir: "C:\\Users\\19635\\AppData\\Local\\agy\\bin", large_download: false, note: "从 Google 官方 manifest 下载 agy.exe 并校验 SHA512。" },
    { id: "desktop", label: "Antigravity 桌面版", kind: "desktop", method_label: "官方 NSIS 安装包", supports_custom_dir: true, default_dir: "C:\\Users\\19635\\AppData\\Local\\Programs\\antigravity", large_download: true, note: "NSIS 静默安装并支持自定义目录。" }
  ]
};
let MOCK_TOOL_TASKS = [];
let MOCK_TASK_SEQ = 0;
let MOCK_LATEST_MAP = {
  codex: { cli: ["0.175.0", "0.180.0", false], desktop: ["26.1218.5643.0", "26.1218.6710.0", true] },
  agy: { cli: ["", "1.6.4", false], desktop: ["2.43.0", "2.43.1", true] },
  qoder: { cli: ["", "1.2.5", false], cli_cn: ["1.2.0", "1.2.5", true], desktop: ["", "1.106.3", false] },
  claude_code: { cli: ["2.1.350", "2.1.358", true] },
  claude_desktop: { desktop: ["19.56994.1.0", "19.39161.7", false] }
};
function mockInspectEditions(appId) {
  const t = MOCK_TARGETS.find(x => x.id === appId) || { installed: false, surfaces: [] };
  let list = MOCK_EDITION_MAP[appId];
  if (!list) {
    const isDesk = t.surfaces && t.surfaces[0] && t.surfaces[0].kind === "desktop";
    list = [{ id: isDesk ? "desktop" : "cli", label: t.name + (isDesk ? " 桌面版" : " CLI"), kind: isDesk ? "desktop" : "cli", method_label: isDesk ? "官方 NSIS 安装包" : "官方原生二进制（免 Node）", supports_custom_dir: true, default_dir: "C:\\Tools\\" + appId, large_download: false, note: "模拟安装说明。" }];
  }
  return list.map(e => {
    const spec = (MOCK_LATEST_MAP[appId] || {})[e.id];
    const inst = spec ? (spec[0] !== "" || spec[2]) : (appId === "agy" && e.id === "desktop") || (appId === "codex" && e.id === "desktop") || (appId === "claude_code");
    const lv = spec ? spec[0] : (inst ? "1.0.0" : "");
    const rv = spec ? spec[1] : "2.5.0";
    const runningTask = MOCK_TOOL_TASKS.find(x => x.app_id === appId && x.edition_id === e.id && x.status === "running");
    return Object.assign({}, e, {
      installed: !!inst, local_version: lv, latest_version: rv,
      update_available: !!(inst && spec && spec[2]),
      running: !!runningTask, task_status: runningTask ? runningTask.status : "", task_percent: runningTask ? runningTask.percent : 0, task_stage: runningTask ? runningTask.stage : ""
    });
  });
}
function mockAdvanceTasks() {
  for (const t of MOCK_TOOL_TASKS) {
    if (t.status !== "running") continue;
    t._ticks = (t._ticks || 0) + 1;
    if (t._ticks >= 5) {
      if (window.__mockFailNext) {
        window.__mockFailNext = false;
        t.status = "error"; t.stage = "安装失败"; t.error = "模拟下载超时：network timeout while fetching installer（可切换国内镜像加速重试）";
        t.finished_at = Date.now();
        t.logs.push("curl: (28) Operation timed out after 20000 milliseconds", "✘ 安装失败：" + t.error);
      } else {
        t.status = "done"; t.stage = "完成"; t.percent = 100;
        t.downloaded_bytes = t.total_bytes || 50000000;
        t.version_after = t.version_before ? "9.9.9" : "9.9.9";
        t.finished_at = Date.now();
        t.logs.push("下载完成，SHA256 校验通过", "静默安装参数已执行，退出码 0", "✔ 安装完成", "可执行文件已就绪");
        const mt = MOCK_TARGETS.find(x => x.id === t.app_id);
        if (mt) { mt.installed = true; (mt.surfaces || []).forEach(sf => { sf.installed = true; }); }
      }
    } else {
      t.percent = [8, 22, 48, 76][t._ticks - 1] || 85;
      t.stage = t._ticks < 4 ? "正在下载安装包" : "正在静默安装（无弹窗）";
      t.downloaded_bytes = Math.round((t.total_bytes || 50000000) * (t.percent / 100));
      t.logs.push(`[mock] 下载进度 ${Math.round(t.percent)}%`);
    }
  }
}

let MOCK_SETTINGS_LIVE = JSON.parse(JSON.stringify(Object.assign({ target_overrides: {} }, MOCK_SETTINGS)));
const MOCK_EXISTING = { env: { OLD: "1", KEEP: "yes", ANTHROPIC_AUTH_TOKEN: "sk-old-00001111" }, permissions: { allow: ["Bash(ls)"] } };
function mockMerge(t, p) { const o = Object.assign({}, t); for (const k of Object.keys(p)) { if (p[k] === null) delete o[k]; else if (typeof p[k] === "object" && !Array.isArray(p[k]) && typeof o[k] === "object") o[k] = mockMerge(o[k], p[k]); else o[k] = p[k]; } return o; }
function maskKey(s, key) { return key && key.length > 10 ? s.split(key).join(key.slice(0,4) + "••••" + key.slice(-4)) : s; }
window.__TAURI__ = { core: { invoke: async (cmd, args) => {
  if (cmd === "load_settings") return JSON.parse(JSON.stringify(MOCK_SETTINGS_LIVE));
  if (cmd === "save_settings") { MOCK_SETTINGS_LIVE = JSON.parse(JSON.stringify(args.settings)); return null; }
  if (cmd === "open_external") { window.__openedUrls = window.__openedUrls || []; window.__openedUrls.push(args.url); return null; }
  if (cmd === "get_target_draft") {
    if (args.id === "ccswitch") return { id: args.id, name: "CC Switch", is_ccswitch: true, db_path: "C:\\Users\\19635\\.cc-switch\\cc-switch.db", files: [], warnings: [], note: "CC Switch 写入 SQLite 数据库（providers 表），可自定义数据库路径。" };
    if (args.id === "codex") return { id: "codex", name: "Codex", is_ccswitch: false, db_path: "", warnings: [], note: "预填模板", files: [
      { path: "C:\\Users\\19635\\.codex\\config.toml", format: "toml", merge: false, content: 'model_provider = "evanone"\nmodel = "gpt-5.4"\n\n[model_providers.evanone]\nbase_url = "' + args.settings.base_openai + '"\n' },
      { path: "C:\\Users\\19635\\.codex\\evanone-model-catalog.json", format: "json", merge: false, content: JSON.stringify({ models: [{ slug: "gpt-5.4" }] }, null, 2) }
    ] };
    return { id: args.id, name: args.id, is_ccswitch: false, db_path: "", warnings: [], note: "预填模板（已包含原有配置）", files: [
      { path: "C:\\Users\\19635\\.claude\\settings.json", format: "json", merge: false, content: JSON.stringify({ env: { ANTHROPIC_BASE_URL: args.settings.base_anthropic, ANTHROPIC_AUTH_TOKEN: args.key || "sk-evanone-demo-key-00009f2c" }, permissions: { allow: ["Bash(ls)"] } }, null, 2) }
    ] };
  }
  if (cmd === "preview_target_override") {
    const key = args.key || "";
    const sub = (s) => String(s).replace(/\{\{key\}\}/g, key).replace(/\{\{base_openai\}\}/g, args.settings.base_openai || "").replace(/\{\{base_anthropic\}\}/g, args.settings.base_anthropic || "");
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
          const beforeStr = JSON.stringify(MOCK_EXISTING);
          after = JSON.stringify(merged, null, 2);
          changes = [{ field: "env.ANTHROPIC_AUTH_TOKEN", before: "sk-o••••1111", after: maskKey(key, key) || "sk-..." }, { field: "env.OLD", before: "1", after: merged.env.OLD === undefined ? "（已删除）" : merged.env.OLD }];
        } else {
          changes = [{ field: "env.ANTHROPIC_BASE_URL", before: "https://api.anthropic.com", after: args.settings.base_anthropic }];
        }
      } else if (fmt === "toml") {
        if (after.includes("=") === false && after.trim().startsWith("{")) { /* allow */ }
        if (after.includes("INVALID_TOML")) return { id: args.id, name: args.id, ok: false, error: "TOML 解析失败", files: [], details: [], warnings: [] };
      }
      const act = after === JSON.stringify(MOCK_EXISTING, null, 2) ? "unchanged" : "modify";
      details.push({ path: r.path, action: act, format: fmt, merge: !!r.merge, before: maskKey(JSON.stringify(MOCK_EXISTING, null, 2), key), after: maskKey(after, key) });
      files.push({ path: r.path, action: act, changes, note: null });
    }
    return { id: args.id, name: args.id, ok: true, error: null, files, details, warnings: ov.files.length ? ["当前使用「自定义写入」规则"] : [], hint: null };
  }
  if (cmd === "inspect_tool_install") {
    const appId = args.appId;
    return { app_id: appId, name: (MOCK_TARGETS.find(t => t.id === appId) || {}).name || appId, editions: mockInspectEditions(appId) };
  }
  if (cmd === "start_tool_install") {
    const ed = mockInspectEditions(args.appId).find(e => e.id === args.editionId) || { label: args.editionId };
    const verPair = (MOCK_LATEST_MAP[args.appId] || {})[args.editionId] || ["", "1.0.0"];
    MOCK_TASK_SEQ += 1;
    const t = {
      task_id: "mock-task-" + MOCK_TASK_SEQ, app_id: args.appId, edition_id: args.editionId,
      edition_label: ed.label, mode: args.mode || "install", status: "running", stage: "准备安装环境", percent: 2,
      downloaded_bytes: 0, total_bytes: ed.large_download ? 850000000 : 48000000,
      logs: ["开始安装 " + args.appId + "（" + ed.label + "）", "目标目录：" + (args.dir || "Windows 系统应用目录")],
      error: null, version_before: verPair[0] || "", version_after: "",
      install_dir: args.dir || "Windows 系统应用目录", started_at: Date.now(), finished_at: null, _ticks: 0
    };
    MOCK_TOOL_TASKS.push(t);
    return Object.assign({}, t);
  }
  if (cmd === "get_tool_task") {
    mockAdvanceTasks();
    const t = MOCK_TOOL_TASKS.find(x => x.task_id === args.taskId);
    return t ? JSON.parse(JSON.stringify(t)) : null;
  }
  if (cmd === "list_tool_tasks") {
    mockAdvanceTasks();
    return JSON.parse(JSON.stringify(MOCK_TOOL_TASKS.filter(t => t.status === "running" || Date.now() - t.finished_at < 900000).slice(-20)));
  }
  if (cmd === "pick_install_dir") {
    window.__pickedDirs = window.__pickedDirs || [];
    window.__pickedDirs.push(args.defaultDir);
    return window.__mockPickedPath !== undefined ? window.__mockPickedPath : "D:\\CustomTools\\PickedApp";
  }
  if (cmd === "app_info") return { home: "C:\\Users\\19635", data_dir: "C:\\Users\\19635\\AppData\\Roaming\\com.evanone.connect" };
  if (cmd === "detect_targets") return MOCK_TARGETS;
  if (cmd === "site_login") return { ok: true, access_token: "tok", notice: null,
    user: { id: 7, username: "lxy798132784", display_name: "lxy", quota: 12345000, used_quota: 2500000, balance: 24.69, group: "default" },
    keys: [ { id: 1, name: "默认 Key", key: "sk-evanone-demo-key-00009f2c", masked: "sk-e••••9f2c", status: 1, unlimited_quota: true, remain_quota: 0 },
            { id: 2, name: "给 Claude Code 用", key: "sk-evanone-demo-key-1111abcd", masked: "sk-e••••abcd", status: 1, unlimited_quota: false, remain_quota: 5000000 } ] };
  if (cmd === "fetch_models") return { models: MOCK_MODELS, source: "https://api.evanone.com/v1/models", tried: [] };
  if (cmd === "preview_import") return MOCK_PLANS.filter(p => args.targets.includes(p.id));
  if (cmd === "apply_import") return { tx_id: "1790000000000-abc123", can_rollback: true,
    results: MOCK_PLANS.filter(p => args.targets.includes(p.id)).map(p => ({ id: p.id, name: p.name, ok: true, message: "已写入 " + p.files.length + " 处配置。", details: [p.hint, ...p.warnings] })) };
  if (cmd === "rollback_transaction") return [{ id: "claude_code", name: "Claude Code", ok: true, message: "已恢复到导入前的状态。", details: [] }];
  if (cmd === "list_transactions") return MOCK_TX;
  return null;
} } };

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
      setTimeout(() => document.querySelector('#targets .target[data-id="codex"] .t-install').click(), 350);
    }
  }, 400);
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
    mock = MOCK.replace("__MODELS__", repr(MODELS)).replace("__AUTO__", '"' + auto + '"')
    html = html.replace('<script src="app.js"></script>', mock + "\n<script>\n" + js + "\n</script>")
    (OUT / name).write_text(html, encoding="utf-8")
    print("written", name, len(html))


if __name__ == "__main__":
    build("preview-home.html", "home")
    build("preview-account.html", "account")
    build("preview-modal.html", "modal")
    build("preview-install.html", "install")
