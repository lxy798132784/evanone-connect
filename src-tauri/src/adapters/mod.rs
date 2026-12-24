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
}

impl Ctx {
    pub fn from(key: &str, s: &Settings) -> Ctx {
        let name = s.provider_name.trim();
        Ctx {
            provider_name: if name.is_empty() { "Evanone".to_string() } else { name.to_string() },
            key: key.trim().to_string(),
            base_anthropic: s.base_anthropic.trim().trim_end_matches('/').to_string(),
            base_openai: s.base_openai.trim().trim_end_matches('/').to_string(),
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

pub fn build_builtin(home: &Path, id: &str, ctx: &Ctx) -> AdapterOutput {
    match id {
        claude::ID => claude::build(home, ctx),
        claude_desktop::ID => claude_desktop::build(home, ctx),
        codex::ID => codex::build(home, ctx),
        opencode::ID => opencode::build(home, ctx),
        ccswitch::ID => ccswitch::build(home, ctx),
        gemini_cli::ID => gemini_cli::build(home, ctx),
        workbuddy::ID => workbuddy::build(home, ctx),
        codebuddy::ID => codebuddy::build(home, ctx),
        openclaw::ID => openclaw::build(home, ctx),
        hermes::ID => hermes::build(home, ctx),
        pi::ID => pi::build(home, ctx),
        kimi::ID => kimi::build(home, ctx),
        zcode::ID => zcode::build(home, ctx),
        qoder::ID => qoder::build(home, ctx),
        grok_build::ID => grok_build::build(home, ctx),
        dsh::ID => dsh::build(home, ctx),
        agy::ID => agy::build(home, ctx),
        omp::ID => omp::build(home, ctx),
        mcode::ID => mcode::build(home, ctx),
        copilot_cli::ID => copilot_cli::build(home, ctx),
        other => AdapterOutput::err(other, other, "这个客户端还没有适配器，当前版本暂不支持。"),
    }
}

fn has_binary(name: &str) -> bool {
    let paths = std::env::var_os("PATH").unwrap_or_default();
    for dir in std::env::split_paths(&paths) {
        for ext in ["exe", "cmd", "bat", "ps1"] {
            if dir.join(format!("{name}.{ext}")).is_file() {
                return true;
            }
        }
    }
    false
}

struct Meta {
    id: &'static str,
    name: &'static str,
    desc: &'static str,
    path_hint: &'static str,
    supported: bool,
}

const CATALOG: &[Meta] = &[
    Meta { id: claude::ID, name: claude::NAME, desc: claude::DESC, path_hint: "~/.claude/settings.json", supported: true },
    Meta { id: claude_desktop::ID, name: claude_desktop::NAME, desc: claude_desktop::DESC, path_hint: "%LOCALAPPDATA%\\Claude-3p\\configLibrary", supported: true },
    Meta { id: codex::ID, name: codex::NAME, desc: codex::DESC, path_hint: "~/.codex/config.toml", supported: true },
    Meta { id: opencode::ID, name: opencode::NAME, desc: opencode::DESC, path_hint: "~/.config/opencode/opencode.json", supported: true },
    Meta { id: ccswitch::ID, name: ccswitch::NAME, desc: ccswitch::DESC, path_hint: "~/.cc-switch/cc-switch.db", supported: true },
    Meta { id: gemini_cli::ID, name: gemini_cli::NAME, desc: gemini_cli::DESC, path_hint: "~/.gemini/.env", supported: true },
    Meta { id: workbuddy::ID, name: workbuddy::NAME, desc: workbuddy::DESC, path_hint: "~/.workbuddy/models.json", supported: true },
    Meta { id: codebuddy::ID, name: codebuddy::NAME, desc: codebuddy::DESC, path_hint: "~/.codebuddy/models.json", supported: true },
    Meta { id: openclaw::ID, name: openclaw::NAME, desc: openclaw::DESC, path_hint: "~/.openclaw/openclaw.json", supported: true },
    Meta { id: hermes::ID, name: hermes::NAME, desc: hermes::DESC, path_hint: "%LOCALAPPDATA%\\hermes\\config.yaml", supported: true },
    Meta { id: pi::ID, name: pi::NAME, desc: pi::DESC, path_hint: "~/.pi/agent/models.json", supported: true },
    Meta { id: kimi::ID, name: kimi::NAME, desc: kimi::DESC, path_hint: "~/.kimi-code/config.toml", supported: true },
    Meta { id: zcode::ID, name: zcode::NAME, desc: zcode::DESC, path_hint: "~/.zcode/v2/provider_config.json", supported: true },
    Meta { id: qoder::ID, name: qoder::NAME, desc: qoder::DESC, path_hint: "~/.qoder / ~/.qoder-cn/settings.json", supported: true },
    Meta { id: grok_build::ID, name: grok_build::NAME, desc: grok_build::DESC, path_hint: "~/.grok/config.toml", supported: true },
    Meta { id: dsh::ID, name: dsh::NAME, desc: dsh::DESC, path_hint: "~/.dsh/.credentials.yaml + cordis.patch.yml", supported: true },
    Meta { id: agy::ID, name: agy::NAME, desc: agy::DESC, path_hint: "~/.gemini/config/config.json", supported: true },
    Meta { id: omp::ID, name: omp::NAME, desc: omp::DESC, path_hint: "~/.omp/agent/models.yml", supported: true },
    Meta { id: mcode::ID, name: mcode::NAME, desc: mcode::DESC, path_hint: "~/.minimax/config.yaml", supported: true },
    Meta { id: copilot_cli::ID, name: copilot_cli::NAME, desc: copilot_cli::DESC, path_hint: "~/.copilot/providers.json", supported: true },
];

pub fn display_name(id: &str) -> String {
    CATALOG
        .iter()
        .find(|m| m.id == id)
        .map(|m| m.name.to_string())
        .unwrap_or_else(|| id.to_string())
}

/* -------------------- 安装探测 -------------------- */

fn dir_names(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            out.push(e.file_name().to_string_lossy().to_lowercase());
        }
    }
    out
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

/// 开始菜单里已安装应用的快捷方式/文件夹名（小写）
fn start_menu_names(home: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut roots: Vec<PathBuf> = Vec::new();
    roots.push(home.join("AppData/Roaming/Microsoft/Windows/Start Menu/Programs"));
    if let Some(pd) = std::env::var_os("ProgramData") {
        roots.push(PathBuf::from(pd).join("Microsoft/Windows/Start Menu/Programs"));
    }
    for r in roots {
        collect_names(&r, 3, &mut out);
    }
    out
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
    fn has_start_menu(&self, kw: &str) -> bool {
        self.start_menu.iter().any(|n| n.contains(kw))
    }
    fn new(home: &Path) -> Env {
        let local = home.join("AppData/Local");
        let roaming = home.join("AppData/Roaming");
        Env {
            winapps: dir_names(&local.join("Microsoft/WindowsApps")),
            packages: dir_names(&local.join("Packages")),
            start_menu: start_menu_names(home),
            local,
            roaming,
            home: home.to_path_buf(),
        }
    }
}

fn s(kind: &str, name: &str, installed: bool) -> SurfaceInfo {
    SurfaceInfo {
        kind: kind.into(),
        name: name.into(),
        installed,
    }
}

fn claude_code_surfaces(e: &Env) -> Vec<SurfaceInfo> {
    let cli = e.home.join(".claude").is_dir()
        || has_binary("claude")
        || e.home.join(".local/bin/claude.exe").is_file()
        || e.roaming.join("npm/claude.cmd").is_file()
        || e.start_menu.iter().any(|n| n == "claude code.lnk");
    vec![s("cli", "CLI", cli)]
}

fn claude_desktop_surfaces(e: &Env) -> Vec<SurfaceInfo> {
    let desktop = e.local.join("Claude-3p").is_dir()
        || e.local.join("Claude").is_dir()
        || e.winapps
            .iter()
            .any(|n| n.starts_with("anthropicpbc.claude_") || n == "claude-desktop-msstore.exe")
        || e.packages.iter().any(|n| n.starts_with("claude_"))
        || e.start_menu.iter().any(|n| n.contains("claude") && !n.contains("code"));
    vec![s("desktop", "桌面版", desktop)]
}

fn codex_surfaces(e: &Env) -> Vec<SurfaceInfo> {
    let cli = has_binary("codex")
        || e.home.join(".local/bin/codex.exe").is_file()
        || e.roaming.join("npm/codex.cmd").is_file();
    // MSIX 版 Codex 桌面版：WindowsApps 里有 OpenAI.Codex_<hash> 别名目录（排除 PrimaryRuntime）
    let desktop = e.winapps.iter().any(|n| n.starts_with("openai.codex_"))
        || e.packages.iter().any(|n| n.starts_with("openai.codex_"))
        || e.start_menu.iter().any(|n| n == "codex.lnk");
    // Codex++ 是 Codex 的增强宿主，共用 ~/.codex 配置
    let plus = e.roaming.join("Codex++").is_dir()
        || e.local.join("com.bigpizzav3.codexplusplus").is_dir()
        || e.start_menu.iter().any(|n| n.contains("codex++"));
    vec![
        s("cli", "CLI", cli),
        s("desktop", "桌面版", desktop),
        s("host", "Codex++", plus),
    ]
}

fn opencode_surfaces(e: &Env) -> Vec<SurfaceInfo> {
    let cli = e.home.join(".config/opencode").is_dir()
        || e.home.join(".opencode").is_dir()
        || has_binary("opencode")
        || e.roaming.join("npm/opencode.cmd").is_file();
    vec![s("cli", "CLI", cli)]
}

fn ccswitch_surfaces(e: &Env) -> Vec<SurfaceInfo> {
    let desktop = e.home.join(".cc-switch/cc-switch.db").is_file()
        || e.start_menu.iter().any(|n| n.contains("cc switch"));
    vec![s("desktop", "桌面版", desktop)]
}

fn gemini_surfaces(e: &Env) -> Vec<SurfaceInfo> {
    let cli = e.home.join(".gemini").is_dir() || has_binary("gemini") || e.roaming.join("npm/gemini.cmd").is_file();
    vec![s("cli", "CLI", cli)]
}

fn workbuddy_surfaces(e: &Env) -> Vec<SurfaceInfo> {
    let desktop = e.home.join(".workbuddy").is_dir() || e.has_start_menu("workbuddy");
    vec![s("desktop", "桌面版", desktop)]
}

fn codebuddy_surfaces(e: &Env) -> Vec<SurfaceInfo> {
    let desktop = e.home.join(".codebuddy").is_dir() || e.has_start_menu("codebuddy");
    vec![s("desktop", "桌面版", desktop)]
}

fn openclaw_surfaces(e: &Env) -> Vec<SurfaceInfo> {
    vec![s("cli", "CLI", e.home.join(".openclaw").is_dir() || has_binary("openclaw"))]
}

/// Hermes 在 Windows 上的目录是 %LOCALAPPDATA%\hermes
fn hermes_surfaces(e: &Env) -> Vec<SurfaceInfo> {
    let cli = e.local.join("hermes").is_dir() || e.home.join(".hermes").is_dir() || has_binary("hermes");
    vec![s("cli", "CLI", cli)]
}

fn pi_surfaces(e: &Env) -> Vec<SurfaceInfo> {
    vec![s("cli", "CLI", e.home.join(".pi").is_dir())]
}

fn env_set(name: &str) -> bool {
    std::env::var_os(name).map(|v| !v.is_empty()).unwrap_or(false)
}

fn extra_surfaces(e: &Env, id: &str) -> Vec<SurfaceInfo> {
    match id {
        kimi::ID => vec![s(
            "cli",
            "CLI",
            env_set("KIMI_CODE_HOME") || e.home.join(".kimi-code").is_dir() || has_binary("kimi"),
        )],
        zcode::ID => vec![s(
            "cli",
            "CLI",
            env_set("ZCODE_CONFIG_DIR") || e.home.join(".zcode").is_dir() || has_binary("zcode"),
        )],
        qoder::ID => vec![
            s("cli", "国际版", env_set("QODER_CONFIG_DIR") || e.home.join(".qoder").is_dir() || has_binary("qodercli")),
            s("cli", "国内版", env_set("QODERCN_CONFIG_DIR") || e.home.join(".qoder-cn").is_dir() || has_binary("qoderclicn")),
        ],
        grok_build::ID => vec![s(
            "cli",
            "CLI",
            env_set("GROK_CONFIG_DIR") || e.home.join(".grok").is_dir() || has_binary("grok"),
        )],
        dsh::ID => vec![s(
            "cli",
            "CLI",
            env_set("DSH_HOME") || e.home.join(".dsh").is_dir() || has_binary("dsh"),
        )],
        agy::ID => vec![s(
            "cli",
            "CLI / 桌面版",
            env_set("AGY_CONFIG_DIR")
                || e.home.join(".gemini/config/config.json").is_file()
                || e.home.join(".gemini/antigravity").is_dir()
                || e.has_start_menu("antigravity")
                || has_binary("agy"),
        )],
        omp::ID => vec![s(
            "cli",
            "CLI",
            env_set("PI_CONFIG_DIR") || e.home.join(".omp").is_dir() || has_binary("omp"),
        )],
        mcode::ID => vec![s(
            "cli",
            "CLI",
            env_set("MINIMAX_CONFIG_DIR") || e.home.join(".minimax").is_dir() || has_binary("mcode"),
        )],
        copilot_cli::ID => vec![s(
            "cli",
            "CLI",
            env_set("COPILOT_PROVIDERS_CONFIG")
                || env_set("COPILOT_HOME")
                || e.home.join(".copilot").is_dir()
                || has_binary("copilot"),
        )],
        _ => vec![],
    }
}

pub fn detect_all(home: &Path) -> Vec<TargetInfo> {
    let env = Env::new(home);
    CATALOG
        .iter()
        .map(|m| {
            let surfaces = match m.id {
                id if id == claude::ID => claude_code_surfaces(&env),
                id if id == claude_desktop::ID => claude_desktop_surfaces(&env),
                id if id == codex::ID => codex_surfaces(&env),
                id if id == opencode::ID => opencode_surfaces(&env),
                id if id == ccswitch::ID => ccswitch_surfaces(&env),
                id if id == gemini_cli::ID => gemini_surfaces(&env),
                id if id == workbuddy::ID => workbuddy_surfaces(&env),
                id if id == codebuddy::ID => codebuddy_surfaces(&env),
                id if id == openclaw::ID => openclaw_surfaces(&env),
                id if id == hermes::ID => hermes_surfaces(&env),
                id if id == pi::ID => pi_surfaces(&env),
                other => extra_surfaces(&env, other),
            };
            let installed = surfaces.iter().any(|x| x.installed)
                || (m.id == codex::ID && env.home.join(".codex").is_dir())
                || (m.id == claude::ID && env.home.join(".claude").is_dir());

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
                supported: m.supported,
                notes,
                surfaces,
            }
        })
        .collect()
}
