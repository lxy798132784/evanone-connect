pub mod agy;
pub mod ccswitch;
pub mod claude;
pub mod claude_desktop;
pub mod codebuddy;
pub mod codex;
pub mod copilot_cli;
pub mod custom;
pub mod dsh;
pub mod gemini_cli;
pub mod grok_build;
pub mod hermes;
pub mod kimi;
pub mod mcode;
pub mod models_json;
pub mod omp;
pub mod openclaw;
pub mod opencode;
pub mod pi;
pub mod qoder;
pub mod workbuddy;
pub mod zcode;

use crate::model::*;
use serde_json::Value;
use std::path::{Path, PathBuf};

pub const SLUG: &str = "evanone";

/// 一次导入的上下文（Key + 地址 + 模型）
pub struct Ctx {
    pub provider_name: String,
    pub key: String,
    pub base_anthropic: String,
    pub base_openai: String,
    pub claude_model: String,
    pub claude_opus: String,
    pub claude_sonnet: String,
    pub claude_haiku: String,
    pub codex_model: String,
    pub gemini_model: String,
    /// 生效的模型列表：拉取到的模型去掉被停用的（或旧版兜底字段）
    pub models_enabled: Vec<String>,
    pub opencode_auth: String,
    pub site_base: String,
    pub target_overrides: std::collections::BTreeMap<String, TargetOverride>,
    pub codex_wire_api: String,
}

fn strip_suffix_ci(s: &str, suffix: &str) -> String {
    let t = s.trim().trim_end_matches('/');
    if t.to_ascii_lowercase().ends_with(suffix) {
        t[..t.len() - suffix.len()].trim_end_matches('/').to_string()
    } else {
        t.to_string()
    }
}

impl Ctx {
    pub fn from(key: &str, s: &Settings) -> Ctx {
        let name = s.provider_name.trim();
        let wire = s.codex_wire_api.trim().to_ascii_lowercase();
        Ctx {
            provider_name: if name.is_empty() { "Evanone".to_string() } else { name.to_string() },
            key: key.trim().to_string(),
            base_anthropic: strip_suffix_ci(&s.base_anthropic, "/v1/messages"),
            base_openai: strip_suffix_ci(&s.base_openai, "/chat/completions"),
            claude_model: s.claude_model.trim().to_string(),
            claude_opus: s.claude_opus.trim().to_string(),
            claude_sonnet: s.claude_sonnet.trim().to_string(),
            claude_haiku: s.claude_haiku.trim().to_string(),
            codex_model: s.codex_model.trim().to_string(),
            gemini_model: s.gemini_model.trim().to_string(),
            models_enabled: s.enabled_models(),
            opencode_auth: if s.opencode_auth == "authToken" { "authToken".into() } else { "apiKey".into() },
            site_base: s.site_base.trim().trim_end_matches('/').to_string(),
            target_overrides: s.target_overrides.clone(),
            codex_wire_api: if wire == "chat" { "chat".into() } else { "responses".into() },
        }
    }

    pub fn validation_error(&self) -> Option<String> {
        if self.key.is_empty() {
            return Some("API Key 不能为空".into());
        }
        if self.key.chars().any(|c| c.is_whitespace()) {
            return Some("API Key 里不应包含空格或换行".into());
        }
        if self.key.chars().count() < 8 {
            return Some("API Key 看起来不完整（长度太短）".into());
        }
        if !(self.base_anthropic.starts_with("http://") || self.base_anthropic.starts_with("https://")) {
            return Some("Anthropic 接口地址需要以 http:// 或 https:// 开头".into());
        }
        if !(self.base_openai.starts_with("http://") || self.base_openai.starts_with("https://")) {
            return Some("OpenAI 接口地址需要以 http:// 或 https:// 开头".into());
        }
        None
    }

    /// OpenCode 的 anthropic-compatible 包需要 baseURL 带上 /v1
    pub fn opencode_base(&self) -> String {
        let b = self.base_anthropic.trim_end_matches('/');
        if b.ends_with("/v1") {
            b.to_string()
        } else {
            format!("{b}/v1")
        }
    }
}

pub struct CcRow {
    pub id: String,
    pub app_type: String,
    pub name: String,
    pub settings_config: String,
    pub meta: String,
    pub website_url: String,
}

pub enum WriteJob {
    File { path: PathBuf, content: String },
    CcRows { db: PathBuf, rows: Vec<CcRow> },
}

pub struct AdapterOutput {
    pub plan: TargetPlan,
    pub writes: Vec<WriteJob>,
}

impl AdapterOutput {
    pub fn err(id: &str, name: &str, msg: impl Into<String>) -> AdapterOutput {
        AdapterOutput {
            plan: TargetPlan {
                id: id.into(),
                name: name.into(),
                ok: false,
                error: Some(msg.into()),
                files: vec![],
                warnings: vec![],
                hint: None,
            },
            writes: vec![],
        }
    }
}

pub fn build(home: &Path, id: &str, ctx: &Ctx) -> AdapterOutput {
    if let Some(ov) = ctx.target_overrides.get(id) {
        if ov.enabled {
            return custom::build_override(home, id, ctx, ov);
        }
    }
    build_builtin(home, id, ctx)
}

fn alias_out(mut out: AdapterOutput, id: &str, name: &str) -> AdapterOutput {
    out.plan.id = id.to_string();
    out.plan.name = name.to_string();
    out
}

pub fn build_builtin(home: &Path, id: &str, ctx: &Ctx) -> AdapterOutput {
    match id {
        claude::ID => claude::build(home, ctx),
        claude_desktop::ID => claude_desktop::build(home, ctx),
        "codex" => codex::build(home, ctx),
        "codex_desktop" => alias_out(codex::build(home, ctx), id, "Codex 桌面版"),
        opencode::ID => opencode::build(home, ctx),
        ccswitch::ID => ccswitch::build(home, ctx),
        gemini_cli::ID => gemini_cli::build(home, ctx),
        workbuddy::ID => workbuddy::build(home, ctx),
        "codebuddy" => codebuddy::build(home, ctx),
        "codebuddy_desktop" => alias_out(codebuddy::build(home, ctx), id, "CodeBuddy 桌面版"),
        openclaw::ID => openclaw::build(home, ctx),
        hermes::ID => hermes::build(home, ctx),
        pi::ID => pi::build(home, ctx),
        "kimi" => kimi::build(home, ctx),
        "kimi_desktop" => alias_out(kimi::build(home, ctx), id, "Kimi Code 桌面版"),
        zcode::ID => zcode::build(home, ctx),
        "qoder" => qoder::build_single(home, ctx, "qoder", "Qoder CLI 国际版", "QODER_CONFIG_DIR", ".qoder", "重启 Qoder 后，用 /model 选择刚写入的供应商模型。"),
        "qoder_cn" => qoder::build_single(home, ctx, "qoder_cn", "Qoder CLI 国内版", "QODERCN_CONFIG_DIR", ".qoder-cn", "重启 Qoder CLI 国内版后，用 /model 选择刚写入的供应商模型。"),
        "qoder_desktop" => qoder::build_single(home, ctx, "qoder_desktop", "Qoder IDE 桌面版", "QODER_CONFIG_DIR", ".qoder", "完全退出并重启 Qoder IDE 后，在模型选择里选用刚写入的供应商模型。"),
        grok_build::ID => grok_build::build(home, ctx),
        dsh::ID => dsh::build(home, ctx),
        "agy" => agy::build(home, ctx),
        "agy_desktop" => alias_out(agy::build(home, ctx), id, "Antigravity 桌面版"),
        omp::ID => omp::build(home, ctx),
        mcode::ID => mcode::build(home, ctx),
        copilot_cli::ID => copilot_cli::build(home, ctx),
        other => AdapterOutput::err(other, other, "这个客户端还没有适配器，当前版本暂不支持。"),
    }
}

fn find_binary_full(name: &str) -> Option<PathBuf> {
    let paths = std::env::var_os("PATH").unwrap_or_default();
    for dir in std::env::split_paths(&paths) {
        for ext in ["exe", "cmd", "bat", "ps1"] {
            let p = dir.join(format!("{name}.{ext}"));
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

fn has_binary(name: &str) -> bool {
    find_binary_full(name).is_some()
}

struct Meta {
    id: &'static str,
    name: &'static str,
    desc: &'static str,
    path_hint: &'static str,
    group: &'static str,
    group_name: &'static str,
    group_order: u32,
    kind: &'static str,  // cli | desktop
    badge: &'static str, // CLI / 桌面版 / CLI · 国际版 / CLI · 国内版
    app_id: &'static str,
    edition_id: &'static str,
    logo: &'static str,
}

const fn m(
    id: &'static str,
    name: &'static str,
    desc: &'static str,
    path_hint: &'static str,
    group: &'static str,
    group_name: &'static str,
    group_order: u32,
    kind: &'static str,
    badge: &'static str,
    app_id: &'static str,
    edition_id: &'static str,
    logo: &'static str,
) -> Meta {
    Meta { id, name, desc, path_hint, group, group_name, group_order, kind, badge, app_id, edition_id, logo }
}

/// 26 个独立版本卡片：CLI / 桌面版 / 国际版 / 国内版各自成卡，各自配置与安装按钮。
const CATALOG: &[Meta] = &[
    // Anthropic
    m(claude::ID, "Claude Code CLI", "写入 ~/.claude/settings.json 的 env（ANTHROPIC_BASE_URL / ANTHROPIC_AUTH_TOKEN 等）", "~/.claude/settings.json", "anthropic", "Anthropic", 1, "cli", "CLI", "claude_code", "cli", "claude_code.svg"),
    m(claude_desktop::ID, "Claude 桌面版", "写入 Claude 桌面版的第三方推理（3p）配置：%LOCALAPPDATA%\\Claude-3p\\configLibrary 与模型列表", "%LOCALAPPDATA%\\Claude-3p\\configLibrary", "anthropic", "Anthropic", 1, "desktop", "桌面版", "claude_desktop", "desktop", "claude_desktop.svg"),
    // OpenAI
    m("codex", "Codex CLI", "写入 ~/.codex/config.toml（model_providers、wire_api、模型目录）与 auth.json（Codex 命令行）", "~/.codex/config.toml", "openai", "OpenAI", 2, "cli", "CLI", "codex", "cli", "codex.svg"),
    m("codex_desktop", "Codex 桌面版", "写入 Codex 桌面版读取的 ~/.codex/config.toml 与模型目录（与 CLI 共用原生配置，可单独自定义路径）", "~/.codex/config.toml", "openai", "OpenAI", 2, "desktop", "桌面版", "codex", "desktop", "codex.svg"),
    // Google
    m(gemini_cli::ID, "Gemini CLI", "写入 ~/.gemini/.env：GEMINI_API_KEY、GOOGLE_GEMINI_BASE_URL、GEMINI_MODEL", "~/.gemini/.env", "google", "Google", 3, "cli", "CLI", "gemini_cli", "cli", "gemini_cli.svg"),
    m("agy", "Antigravity CLI", "写入 Antigravity CLI 与桌面版读取的 ~/.gemini/config/config.json Enterprise Gateway", "~/.gemini/config/config.json", "google", "Google", 3, "cli", "CLI", "agy", "cli", "agy.svg"),
    m("agy_desktop", "Antigravity 桌面版", "写入 Antigravity 桌面版网关 ~/.gemini/config/config.json（gateway 与 models）", "~/.gemini/config/config.json", "google", "Google", 3, "desktop", "桌面版", "agy", "desktop", "agy.svg"),
    // Moonshot AI
    m("kimi", "Kimi Code CLI", "写入 ~/.kimi-code/config.toml 的 [providers]、[models] 与 default_model（命令行端）", "~/.kimi-code/config.toml", "moonshot", "Moonshot AI（Kimi）", 4, "cli", "CLI", "kimi", "cli", "kimi.svg"),
    m("kimi_desktop", "Kimi Code 桌面版", "写入 Kimi Code 桌面端同样读取的 ~/.kimi-code/config.toml（供应商与模型）", "~/.kimi-code/config.toml", "moonshot", "Moonshot AI（Kimi）", 4, "desktop", "桌面版", "kimi", "desktop", "kimi.svg"),
    // 腾讯
    m("codebuddy", "CodeBuddy CLI", "写入 ~/.codebuddy/models.json（CodeBuddy 命令行自定义模型，OpenAI 格式）", "~/.codebuddy/models.json", "tencent", "腾讯（Tencent）", 5, "cli", "CLI", "codebuddy", "cli", "codebuddy.svg"),
    m("codebuddy_desktop", "CodeBuddy 桌面版", "写入 CodeBuddy IDE 支持热重载的 ~/.codebuddy/models.json（支持单独自定义规则）", "~/.codebuddy/models.json", "tencent", "腾讯（Tencent）", 5, "desktop", "桌面版", "codebuddy", "desktop", "codebuddy.svg"),
    m(workbuddy::ID, "WorkBuddy 桌面版", "写入 ~/.workbuddy/models.json：为每个启用的模型添加一条自定义模型", "~/.workbuddy/models.json", "tencent", "腾讯（Tencent）", 5, "desktop", "桌面版", "workbuddy", "desktop", "workbuddy.png"),
    // 阿里巴巴
    m("qoder", "Qoder CLI 国际版", "只写国际版 ~/.qoder/settings.json 的 providers 与默认模型（不碰国内版目录）", "~/.qoder/settings.json", "alibaba", "阿里巴巴（Qoder）", 6, "cli", "CLI · 国际版", "qoder", "cli", "qoder.svg"),
    m("qoder_cn", "Qoder CLI 国内版", "只写国内版 ~/.qoder-cn/settings.json 的 providers 与默认模型（与国际版隔离）", "~/.qoder-cn/settings.json", "alibaba", "阿里巴巴（Qoder）", 6, "cli", "CLI · 国内版", "qoder", "cli_cn", "qoder.svg"),
    m("qoder_desktop", "Qoder IDE 桌面版", "写入 Qoder IDE 使用的 ~/.qoder/settings.json 供应商配置（独立于国内版卡片）", "~/.qoder/settings.json", "alibaba", "阿里巴巴（Qoder）", 6, "desktop", "桌面版", "qoder", "desktop", "qoder.svg"),
    // DeepSeek
    m(dsh::ID, "DeepSeek Harness (DSH)", "写入 ~/.dsh/.credentials.yaml 与各 profile 的 cordis.patch.yml（llm-pi-ai 供应商）", "~/.dsh/.credentials.yaml + cordis.patch.yml", "deepseek", "DeepSeek（深度求索）", 7, "cli", "CLI", "dsh", "cli", "dsh.svg"),
    // MiniMax
    m(mcode::ID, "MiniMax MCode CLI", "写入 ~/.minimax/config.yaml 的 custom_provider", "~/.minimax/config.yaml", "minimax", "MiniMax", 8, "cli", "CLI", "mcode", "cli", "mcode.svg"),
    // 智谱
    m(zcode::ID, "ZCode 桌面版", "写入 ~/.zcode/v2/provider_config.json 的个人供应商层", "~/.zcode/v2/provider_config.json", "zai", "智谱（Z.ai）", 9, "desktop", "桌面版", "zcode", "desktop", "zcode.png"),
    // xAI
    m(grok_build::ID, "Grok Build CLI", "写入 ~/.grok/config.toml 的默认模型与 [model] 定义", "~/.grok/config.toml", "xai", "xAI", 10, "cli", "CLI", "grok_build", "cli", "grok_build.svg"),
    // GitHub
    m(copilot_cli::ID, "GitHub Copilot CLI", "写入 ~/.copilot/providers.json 的自定义 BYOK 模型供应商", "~/.copilot/providers.json", "github", "GitHub", 11, "cli", "CLI", "copilot_cli", "cli", "copilot_cli.svg"),
    // 开源组
    m(opencode::ID, "OpenCode CLI", "在 ~/.config/opencode/opencode.json 注册供应商并设为默认模型（开源）", "~/.config/opencode/opencode.json", "opensource", "开源组（社区开源项目）", 99, "cli", "CLI · 开源", "opencode", "cli", "opencode.svg"),
    m(openclaw::ID, "OpenClaw CLI", "写入 ~/.openclaw/openclaw.json（JSON5）：models.providers 与默认模型（开源）", "~/.openclaw/openclaw.json", "opensource", "开源组（社区开源项目）", 99, "cli", "CLI · 开源", "openclaw", "cli", "openclaw.svg"),
    m(pi::ID, "Pi Coding Agent CLI", "写入 ~/.pi/agent/models.json 的 providers 配置（开源）", "~/.pi/agent/models.json", "opensource", "开源组（社区开源项目）", 99, "cli", "CLI · 开源", "pi", "cli", "pi.svg"),
    m(omp::ID, "OMP (Oh My Pi) CLI", "写入 ~/.omp/agent/models.yml 的 providers 配置（开源）", "~/.omp/agent/models.yml", "opensource", "开源组（社区开源项目）", 99, "cli", "CLI · 开源", "omp", "cli", "omp.svg"),
    m(hermes::ID, "Hermes Agent CLI", "写入 %LOCALAPPDATA%\\hermes\\config.yaml 的 custom_providers（NousResearch 开源）", "%LOCALAPPDATA%\\hermes\\config.yaml", "opensource", "开源组（社区开源项目）", 99, "cli", "CLI · 开源", "hermes", "cli", "hermes.png"),
    m(ccswitch::ID, "CC Switch 桌面版", "把供应商写入 CC Switch 的 providers 表（Claude 与 Codex 两组，开源）", "~/.cc-switch/cc-switch.db", "opensource", "开源组（社区开源项目）", 99, "desktop", "桌面版 · 开源", "ccswitch", "desktop", "ccswitch.png"),
];

pub fn display_name(id: &str) -> String {
    CATALOG
        .iter()
        .find(|m| m.id == id)
        .map(|m| m.name.to_string())
        .unwrap_or_else(|| id.to_string())
}

/* -------------------- 安装探测（按具体版本独立判定，纯本地文件/注册表秒回） -------------------- */

fn dir_names(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().to_lowercase()).collect())
        .unwrap_or_default()
}

fn collect_names(dir: &Path, depth: u32, out: &mut Vec<String>) {
    if depth == 0 {
        return;
    }
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            out.push(e.file_name().to_string_lossy().to_lowercase());
            if e.path().is_dir() {
                collect_names(&e.path(), depth - 1, out);
            }
        }
    }
}

struct Env {
    home: PathBuf,
    local: PathBuf,
    roaming: PathBuf,
    winapps: Vec<String>,
    packages: Vec<String>,
    start_menu: Vec<String>,
}

impl Env {
    fn new(home: &Path) -> Env {
        let local = home.join("AppData/Local");
        let mut start_menu = Vec::new();
        let mut roots: Vec<PathBuf> = vec![home.join("AppData/Roaming/Microsoft/Windows/Start Menu/Programs")];
        if let Some(pd) = std::env::var_os("ProgramData") {
            roots.push(PathBuf::from(pd).join("Microsoft/Windows/Start Menu/Programs"));
        }
        for r in roots {
            collect_names(&r, 3, &mut start_menu);
        }
        Env {
            winapps: dir_names(&local.join("Microsoft/WindowsApps")),
            packages: dir_names(&local.join("Packages")),
            start_menu,
            roaming: home.join("AppData/Roaming"),
            local,
            home: home.to_path_buf(),
        }
    }
}

pub(crate) fn is_codex_msix_dir(n: &str) -> bool {
    let l = n.to_ascii_lowercase();
    l.starts_with("openai.codex_") || l.starts_with("openai.chatgpt_")
}

fn s(kind: &str, name: &str, installed: bool) -> SurfaceInfo {
    SurfaceInfo { kind: kind.into(), name: name.into(), installed }
}

fn bin_on_path_any(names: &[&str]) -> Option<PathBuf> {
    for n in names {
        if let Some(p) = find_binary_full(n) {
            return Some(p);
        }
    }
    None
}

fn cli_state(m: &Meta, home: &Path, bin_names: &[&str], extra_dirs: &[PathBuf], recorded: &[PathBuf]) -> (bool, String) {
    let ed = crate::toolmgr::plans::find_edition(m.app_id, m.edition_id);
    let mut dirs: Vec<PathBuf> = recorded.to_vec();
    for d in extra_dirs {
        if !dirs.contains(d) {
            dirs.push(d.clone());
        }
    }
    if let Some(ed) = &ed {
        let def = crate::toolmgr::plans::default_dir_for(home, m.app_id, ed);
        if !dirs.contains(&def) {
            dirs.push(def);
        }
        for d in &dirs {
            for bn in bin_names {
                if let Some(b) = crate::toolmgr::plans::find_bin_in_dir(d, ed.bin_subdir, bn) {
                    let dir = b.parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
                    return (true, dir);
                }
            }
        }
    }
    if let Some(b) = bin_on_path_any(bin_names) {
        return (true, b.parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default());
    }
    (false, String::new())
}

fn desktop_reg_state(app_id: &str, reg_apps: &[crate::toolmgr::plans::RegApp]) -> Option<(bool, String)> {
    for r in reg_apps {
        if crate::toolmgr::plans::desktop_reg_matches(app_id, &r.display_name, &r.uninstall_string) {
            let dir = crate::toolmgr::plans::dir_from_reg_entry(r).map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
            return Some((true, dir));
        }
    }
    None
}

fn state_for_card(m: &Meta, home: &Path, env: &Env, reg_apps: &[crate::toolmgr::plans::RegApp], records: &[(String, String, PathBuf)]) -> (bool, String) {
    let rec_dirs: Vec<PathBuf> = records
        .iter()
        .filter(|(a, e, _)| a == m.app_id && e == m.edition_id)
        .map(|(_, _, d)| d.clone())
        .collect();
    match m.id {
        "claude_desktop" => {
            let ok = env.local.join("Claude-3p").is_dir()
                || env.local.join("Claude").is_dir()
                || env.winapps.iter().any(|n| n.starts_with("anthropicpbc.claude_") || n.starts_with("claude_") || n == "claude-desktop-msstore.exe")
                || env.packages.iter().any(|n| n.starts_with("claude_") || n.starts_with("anthropicpbc.claude_"));
            (ok, String::new())
        }
        "codex_desktop" => {
            let ok = env.winapps.iter().any(|n| is_codex_msix_dir(n))
                || env.packages.iter().any(|n| is_codex_msix_dir(n))
                || env.start_menu.iter().any(|n| n == "codex.lnk" || n == "chatgpt.lnk");
            (ok, String::new())
        }
        "workbuddy" | "codebuddy_desktop" | "kimi_desktop" | "zcode" | "agy_desktop" => {
            desktop_reg_state(m.app_id, reg_apps).unwrap_or((false, String::new()))
        }
        "ccswitch" => {
            for r in reg_apps {
                if r.display_name.eq_ignore_ascii_case("CC Switch") {
                    if let Some(d) = crate::toolmgr::plans::dir_from_reg_entry(r) {
                        return (true, d.to_string_lossy().to_string());
                    }
                    return (true, String::new());
                }
            }
            let candidates: Vec<PathBuf> = rec_dirs
                .clone()
                .into_iter()
                .chain(std::iter::once(env.local.join("Programs/CC Switch")))
                .chain(std::iter::once(PathBuf::from("D:/CC Switch")))
                .collect();
            if let Some(p) = candidates.iter().map(|d| d.join("cc-switch.exe")).find(|p| p.is_file()) {
                return (true, p.parent().unwrap_or(home).to_string_lossy().to_string());
            }
            (false, String::new())
        }
        "codex" => cli_state(m, home, &["codex"], &[env.local.join("Programs/OpenAI/Codex/bin")], &rec_dirs),
        "claude_code" => cli_state(m, home, &["claude"], &[home.join(".local/bin"), env.roaming.join("npm")], &rec_dirs),
        "opencode" => cli_state(m, home, &["opencode"], &[home.join(".opencode/bin")], &rec_dirs),
        "kimi" => cli_state(m, home, &["kimi"], &[home.join(".kimi-code/bin")], &rec_dirs),
        "agy" => cli_state(m, home, &["agy"], &[env.local.join("agy/bin")], &rec_dirs),
        "hermes" => cli_state(m, home, &["hermes"], &[env.local.join("hermes/bin"), env.local.join("hermes")], &rec_dirs),
        "omp" => cli_state(m, home, &["omp"], &[env.local.join("omp")], &rec_dirs),
        "mcode" => cli_state(m, home, &["mcode"], &[home.join(".minimax-code")], &rec_dirs),
        "codebuddy" => cli_state(m, home, &["codebuddy", "cbc"], &[], &rec_dirs),
        "qoder" => cli_state(m, home, &["qodercli", "qoder"], &[], &rec_dirs),
        "qoder_cn" => cli_state(m, home, &["qoderclicn", "qodercn"], &[], &rec_dirs),
        "gemini_cli" => cli_state(m, home, &["gemini"], &[], &rec_dirs),
        "openclaw" => cli_state(m, home, &["openclaw"], &[], &rec_dirs),
        "pi" => cli_state(m, home, &["pi"], &[], &rec_dirs),
        "grok_build" => cli_state(m, home, &["grok"], &[], &rec_dirs),
        "dsh" => cli_state(m, home, &["dsh"], &[], &rec_dirs),
        "copilot_cli" => cli_state(m, home, &["copilot"], &[], &rec_dirs),
        _ => cli_state(m, home, &[], &[], &rec_dirs),
    }
}

fn load_install_records(data_dir: Option<&Path>) -> Vec<(String, String, PathBuf)> {
    let Some(dd) = data_dir else { return Vec::new() };
    let raw = std::fs::read_to_string(dd.join("tool_installs.json")).unwrap_or_default();
    let v: Value = serde_json::from_str(&raw).unwrap_or(Value::Null);
    let mut out = Vec::new();
    if let Some(arr) = v.as_array() {
        for it in arr {
            let app_id = it.get("app_id").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let edition_id = it.get("edition_id").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let dir = it.get("install_dir").and_then(|x| x.as_str()).unwrap_or("").to_string();
            if !app_id.is_empty() && !dir.is_empty() {
                out.push((app_id, edition_id, PathBuf::from(dir)));
            }
        }
    }
    out
}

pub fn detect_all(home: &Path) -> Vec<TargetInfo> {
    detect_all_in(home, None)
}

pub fn detect_all_in(home: &Path, data_dir: Option<&Path>) -> Vec<TargetInfo> {
    let env = Env::new(home);
    let reg_apps = crate::toolmgr::plans::read_uninstall_apps();
    let records = load_install_records(data_dir);
    CATALOG
        .iter()
        .map(|m| {
            let (installed, install_dir) = state_for_card(m, home, &env, &reg_apps, &records);
            let mut notes = Vec::new();
            if m.id == claude::ID && std::env::var("ANTHROPIC_BASE_URL").map(|v| !v.is_empty()).unwrap_or(false) {
                notes.push("检测到环境变量 ANTHROPIC_BASE_URL，它会覆盖配置文件".to_string());
            }
            TargetInfo {
                id: m.id.into(),
                name: m.name.into(),
                description: m.desc.into(),
                path_hint: m.path_hint.into(),
                installed,
                supported: true,
                notes,
                surfaces: vec![s(m.kind, m.badge, installed)],
                group: m.group.into(),
                group_name: m.group_name.into(),
                group_order: m.group_order,
                kind: m.kind.into(),
                badge: m.badge.into(),
                app_id: m.app_id.into(),
                edition_id: m.edition_id.into(),
                logo: m.logo.into(),
                install_dir,
            }
        })
        .collect()
}
