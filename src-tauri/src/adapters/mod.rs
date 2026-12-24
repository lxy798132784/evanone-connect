pub mod ccswitch;
pub mod claude;
pub mod claude_desktop;
pub mod codex;
pub mod opencode;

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
    /// 生效的模型列表：拉取到的模型去掉被停用的（或旧版兜底字段）
    pub models_enabled: Vec<String>,
    pub opencode_auth: String,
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
            models_enabled: s.enabled_models(),
            opencode_auth: if s.opencode_auth == "authToken" { "authToken".into() } else { "apiKey".into() },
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
    match id {
        claude::ID => claude::build(home, ctx),
        claude_desktop::ID => claude_desktop::build(home, ctx),
        codex::ID => codex::build(home, ctx),
        opencode::ID => opencode::build(home, ctx),
        ccswitch::ID => ccswitch::build(home, ctx),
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
    Meta {
        id: claude::ID,
        name: claude::NAME,
        desc: claude::DESC,
        path_hint: "~/.claude/settings.json",
        supported: true,
    },
    Meta {
        id: claude_desktop::ID,
        name: claude_desktop::NAME,
        desc: claude_desktop::DESC,
        path_hint: "%LOCALAPPDATA%\\Claude-3p\\configLibrary",
        supported: true,
    },
    Meta {
        id: codex::ID,
        name: codex::NAME,
        desc: codex::DESC,
        path_hint: "~/.codex/config.toml",
        supported: true,
    },
    Meta {
        id: opencode::ID,
        name: opencode::NAME,
        desc: opencode::DESC,
        path_hint: "~/.config/opencode/opencode.json",
        supported: true,
    },
    Meta {
        id: ccswitch::ID,
        name: ccswitch::NAME,
        desc: ccswitch::DESC,
        path_hint: "~/.cc-switch/cc-switch.db",
        supported: true,
    },
    Meta {
        id: "openclaw",
        name: "OpenClaw",
        desc: "写入 ~/.openclaw/openclaw.json 的 models.providers",
        path_hint: "即将支持",
        supported: false,
    },
    Meta {
        id: "hermes",
        name: "Hermes",
        desc: "Hermes Agent 的模型供应商配置",
        path_hint: "即将支持",
        supported: false,
    },
    Meta {
        id: "pi",
        name: "pi",
        desc: "pi coding agent 的模型配置",
        path_hint: "即将支持",
        supported: false,
    },
    Meta {
        id: "workbuddy",
        name: "WorkBuddy",
        desc: "WorkBuddy 桌面端的模型供应商设置",
        path_hint: "即将支持",
        supported: false,
    },
    Meta {
        id: "codebuddy",
        name: "CodeBuddy",
        desc: "CodeBuddy 的模型供应商设置",
        path_hint: "即将支持",
        supported: false,
    },
    Meta {
        id: "gemini_cli",
        name: "Gemini CLI",
        desc: "~/.gemini/settings.json 的自定义端点",
        path_hint: "即将支持",
        supported: false,
    },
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

fn planned_surfaces(e: &Env, id: &str) -> Vec<SurfaceInfo> {
    match id {
        "openclaw" => vec![s("cli", "CLI", e.home.join(".openclaw").is_dir() || has_binary("openclaw"))],
        "hermes" => vec![s("cli", "CLI", e.home.join(".hermes").is_dir() || has_binary("hermes"))],
        "pi" => vec![s("cli", "CLI", e.home.join(".pi").is_dir())],
        "workbuddy" => vec![s(
            "desktop",
            "桌面版",
            e.home.join(".workbuddy").is_dir() || e.start_menu.iter().any(|n| n.contains("workbuddy")),
        )],
        "codebuddy" => vec![s("desktop", "桌面版", e.home.join(".codebuddy").is_dir())],
        "gemini_cli" => vec![s("cli", "CLI", e.home.join(".gemini").is_dir() || has_binary("gemini"))],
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
                other => planned_surfaces(&env, other),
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
