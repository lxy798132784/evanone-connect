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

window.__TAURI__ = { core: { invoke: async (cmd, args) => {
  if (cmd === "load_settings") return JSON.parse(JSON.stringify(MOCK_SETTINGS));
  if (cmd === "save_settings") return null;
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
    html = html.replace('<link rel="stylesheet" href="style.css" />', "<style>\n" + css + "\n</style>")
    mock = MOCK.replace("__MODELS__", repr(MODELS)).replace("__AUTO__", '"' + auto + '"')
    html = html.replace('<script src="app.js"></script>', mock + "\n<script>\n" + js + "\n</script>")
    (OUT / name).write_text(html, encoding="utf-8")
    print("written", name, len(html))


if __name__ == "__main__":
    build("preview-home.html", "home")
    build("preview-account.html", "account")
    build("preview-modal.html", "modal")
