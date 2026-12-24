pub mod ccswitch;
pub mod claude;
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
    pub opencode_models: Vec<String>,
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
            opencode_models: s.opencode_models.iter().map(|m| m.trim().to_string()).filter(|m| !m.is_empty()).collect(),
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
    Meta {
        id: "codexpp",
        name: "Codex++",
        desc: "Codex++ 的供应商配置",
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

fn installed(home: &Path, id: &str) -> bool {
    match id {
        claude::ID => home.join(".claude").is_dir() || has_binary("claude"),
        codex::ID => home.join(".codex").is_dir() || has_binary("codex"),
        opencode::ID => home.join(".config").join("opencode").is_dir() || has_binary("opencode"),
        ccswitch::ID => home.join(".cc-switch").join("cc-switch.db").is_file(),
        "openclaw" => home.join(".openclaw").is_dir() || has_binary("openclaw"),
        "hermes" => home.join(".hermes").is_dir() || has_binary("hermes"),
        "pi" => home.join(".pi").is_dir(),
        "workbuddy" => home.join(".workbuddy").is_dir(),
        "codebuddy" => home.join(".codebuddy").is_dir(),
        "gemini_cli" => home.join(".gemini").is_dir() || has_binary("gemini"),
        _ => false,
    }
}

pub fn detect_all(home: &Path) -> Vec<TargetInfo> {
    CATALOG
        .iter()
        .map(|m| {
            let mut notes = Vec::new();
            if m.id == claude::ID && std::env::var("ANTHROPIC_BASE_URL").map(|v| !v.is_empty()).unwrap_or(false) {
                notes.push("检测到环境变量 ANTHROPIC_BASE_URL，它会覆盖配置文件".to_string());
            }
            TargetInfo {
                id: m.id.into(),
                name: m.name.into(),
                description: m.desc.into(),
                path_hint: m.path_hint.into(),
                installed: installed(home, m.id),
                supported: m.supported,
                notes,
            }
        })
        .collect()
}
