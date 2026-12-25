pub mod agy;
pub mod ccswitch;
pub mod claude;
pub mod claude_desktop;
pub mod codebuddy;
pub mod codex;
pub mod copilot_cli;
pub mod crush;
pub mod custom;
pub mod dsh;
pub mod gemini_cli;
pub mod grok_build;
pub mod hermes;
pub mod iflow;
pub mod kimi;
pub mod mcode;
pub mod models_json;
pub mod omp;
pub mod openclaw;
pub mod opencode;
pub mod pi;
pub mod qoder;
pub mod qwen_code;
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
    if id == "codebuddy_vs" {
        // 纯官方账号插件：无论是否启用自定义写入规则，都不写任何本地配置文件
        return codebuddy_vs_noop();
    }
    if id == "grok_bot" {
        return grok_bot_noop();
    }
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

pub fn codebuddy_vs_noop() -> AdapterOutput {
    AdapterOutput {
        plan: TargetPlan {
            id: "codebuddy_vs".into(),
            name: "CodeBuddy Visual Studio 插件".into(),
            ok: true,
            error: None,
            files: vec![],
            warnings: vec![
                "能力差异：CodeBuddy Visual Studio 插件仅支持腾讯云官方账号登录，不支持第三方 API Key / Base URL，本次已安全跳过配置写入（0 个文件被修改）。".into(),
            ],
            hint: Some("请在 Visual Studio 2022 中通过菜单「工具 → CodeBuddy」登录官方账号使用；插件本体的安装/更新/卸载不受影响。".into()),
        },
        writes: vec![],
    }
}

pub fn grok_bot_noop() -> AdapterOutput {
    AdapterOutput {
        plan: TargetPlan {
            id: "grok_bot".into(),
            name: "Grok Bot 桌面版".into(),
            ok: true,
            error: None,
            files: vec![],
            warnings: vec![
                "能力差异：Grok Bot 是运行在云端电脑上的 AI 队友应用，使用官方账号登录与云端 Vault/Secrets 管理凭据，不支持本地写入第三方 API Key / Base URL，本次已安全跳过配置写入（0 个文件被修改）。".into(),
            ],
            hint: Some("打开 Grok Bot 桌面版登录官方（Grok / xAI）账号后即可使用；若需接入自定义 OpenAI 兼容接口，请使用同组已有的 Grok Build CLI 卡片。".into()),
        },
        writes: vec![],
    }
}

fn build_builtin(home: &Path, id: &str, ctx: &Ctx) -> AdapterOutput {
    match id {
        "codebuddy_vs" => codebuddy_vs_noop(),
        "grok_bot" => grok_bot_noop(),
        "codebuddy_vscode" | "codebuddy_native" => alias_out(codebuddy::build(home, ctx), id, &display_name(id)),
        "claude_code_vscode" => alias_out(claude::build(home, ctx), id, &display_name(id)),
        "codex_vscode" => alias_out(codex::build(home, ctx), id, &display_name(id)),
        "gemini_cli_vscode" => alias_out(gemini_cli::build(home, ctx), id, &display_name(id)),
        "kimi_vscode" => alias_out(kimi::build(home, ctx), id, &display_name(id)),
        "opencode_vscode" | "opencode_desktop" => alias_out(opencode::build(home, ctx), id, &display_name(id)),
        "qoder_cn_desktop" => {
            let mut out = qoder::build_single(home, ctx, id, "Qoder CN IDE 国内桌面版", "QODERCN_CONFIG_DIR", ".qoder-cn", "完全退出并重启 Qoder CN IDE 后，在模型选择中选用刚写入的供应商模型。");
            out.plan.warnings.push("若 Qoder CN IDE 桌面端模型下拉未自动出现，可在桌面端「设置 → 模型 → 添加模型」手动添加自定义接口（Base URL 与 Key 与上方一致）。".into());
            out
        }
        claude::ID => claude::build(home, ctx),
        claude_desktop::ID => claude_desktop::build(home, ctx),
        "codex" => codex::build(home, ctx),
        "codex_desktop" => alias_out(codex::build(home, ctx), id, "Codex 桌面版"),
        "codex_plus" => alias_out(codex::build(home, ctx), id, &display_name(id)),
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
        "dsh_desktop" | "dsh_next" => alias_out(dsh::build(home, ctx), id, &display_name(id)),
        "qwen_code" | "qwen_code_vscode" => alias_out(qwen_code::build(home, ctx), id, &display_name(id)),
        "iflow" => iflow::build(home, ctx),
        "crush" => crush::build(home, ctx),
        "agy" => agy::build(home, ctx),
        "agy_desktop" => alias_out(agy::build(home, ctx), id, "Antigravity 桌面版"),
        omp::ID => omp::build(home, ctx),
        mcode::ID => mcode::build(home, ctx),
        copilot_cli::ID => copilot_cli::build(home, ctx),
        other => AdapterOutput::err(other, other, "这个客户端还没有适配器，当前版本暂不支持。"),
    }
}

fn find_binary_full(name: &str) -> Option<PathBuf> {
    // 同时读取进程 PATH 与用户注册表 PATH，避免工具安装后未重启宿主进程时漏检
    let eff = crate::toolmgr::runtime::current_effective_path(Path::new(""));
    for dir in eff.split(';').map(|s| s.trim()).filter(|s| !s.is_empty()) {
        for ext in ["exe", "cmd", "bat", "ps1"] {
            let p = Path::new(dir).join(format!("{name}.{ext}"));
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

/// 44 个独立版本卡片：CLI / 桌面版 / VS Code 插件 / VS 插件 / 国际版 / 国内版各自成卡，各自配置与安装按钮。
const CATALOG: &[Meta] = &[
    // Anthropic
    m(claude::ID, "Claude Code CLI", "写入 ~/.claude/settings.json 的 env（ANTHROPIC_BASE_URL / ANTHROPIC_AUTH_TOKEN 等）", "~/.claude/settings.json", "anthropic", "Anthropic", 1, "cli", "CLI", "claude_code", "cli", "claude_code.svg"),
    m("claude_code_vscode", "Claude Code VS Code 插件", "安装官方 anthropic.claude-code 扩展；与 CLI 共用 ~/.claude/settings.json，支持第三方接口", "~/.claude/settings.json", "anthropic", "Anthropic", 1, "plugin", "VS Code 插件", "claude_code", "vscode_ext", "claude_code.svg"),
    m(claude_desktop::ID, "Claude 桌面版", "写入 Claude 桌面版的第三方推理（3p）配置：%LOCALAPPDATA%\\Claude-3p\\configLibrary 与模型列表", "%LOCALAPPDATA%\\Claude-3p\\configLibrary", "anthropic", "Anthropic", 1, "desktop", "桌面版", "claude_desktop", "desktop", "claude_desktop.svg"),
    // OpenAI
    m("codex", "Codex CLI", "写入 ~/.codex/config.toml（model_providers、wire_api、模型目录）与 auth.json（Codex 命令行）", "~/.codex/config.toml", "openai", "OpenAI", 2, "cli", "CLI", "codex", "cli", "codex.svg"),
    m("codex_desktop", "Codex 桌面版", "写入 Codex 桌面版读取的 ~/.codex/config.toml 与模型目录（与 CLI 共用原生配置，可单独自定义路径）", "~/.codex/config.toml", "openai", "OpenAI", 2, "desktop", "桌面版", "codex", "desktop", "codex.svg"),
    m("codex_plus", "Codex++", "Codex 第三方增强宿主（BigPizzaV3/CodexPlusPlus），与 Codex 共用 ~/.codex/config.toml 与 auth.json；支持官方 GitHub 包安装/更新", "~/.codex/config.toml", "openai", "OpenAI", 2, "desktop", "桌面版 · Codex++", "codex_plus", "desktop", "codex.svg"),
    m("codex_vscode", "Codex VS Code 插件", "安装官方 openai.chatgpt 扩展；与 CLI 共用 ~/.codex/config.toml 与 auth.json", "~/.codex/config.toml", "openai", "OpenAI", 2, "plugin", "VS Code 插件", "codex", "vscode_ext", "codex.svg"),
    // Google
    m(gemini_cli::ID, "Gemini CLI", "写入 ~/.gemini/.env：GEMINI_API_KEY、GOOGLE_GEMINI_BASE_URL、GEMINI_MODEL", "~/.gemini/.env", "google", "Google", 3, "cli", "CLI", "gemini_cli", "cli", "gemini_cli.svg"),
    m("gemini_cli_vscode", "Gemini CLI Companion 插件", "Gemini CLI 官方 VS Code 伴侣插件，底层走 Gemini CLI 的 ~/.gemini/.env 配置", "~/.gemini/.env", "google", "Google", 3, "plugin", "VS Code 插件", "gemini_cli", "vscode_ext", "gemini_cli.svg"),
    m("agy", "Antigravity CLI", "写入 Antigravity CLI 与桌面版读取的 ~/.gemini/config/config.json Enterprise Gateway", "~/.gemini/config/config.json", "google", "Google", 3, "cli", "CLI", "agy", "cli", "agy.svg"),
    m("agy_desktop", "Antigravity 桌面版", "写入 Antigravity 桌面版网关 ~/.gemini/config/config.json（gateway 与 models）", "~/.gemini/config/config.json", "google", "Google", 3, "desktop", "桌面版", "agy", "desktop", "agy.svg"),
    // Moonshot AI
    m("kimi", "Kimi Code CLI", "写入 ~/.kimi-code/config.toml 的 [providers]、[models] 与 default_model（命令行端）", "~/.kimi-code/config.toml", "moonshot", "Moonshot AI（Kimi）", 4, "cli", "CLI", "kimi", "cli", "kimi.svg"),
    m("kimi_desktop", "Kimi Code 桌面版", "写入 Kimi Code 桌面端同样读取的 ~/.kimi-code/config.toml（供应商与模型）", "~/.kimi-code/config.toml", "moonshot", "Moonshot AI（Kimi）", 4, "desktop", "桌面版", "kimi", "desktop", "kimi.svg"),
    m("kimi_vscode", "Kimi Code VS Code 插件", "安装官方 moonshot-ai.kimi-code 扩展；模型与 Key 走底层 kimi CLI 的 ~/.kimi-code/config.toml", "~/.kimi-code/config.toml", "moonshot", "Moonshot AI（Kimi）", 4, "plugin", "VS Code 插件", "kimi", "vscode_ext", "kimi.svg"),
    // 腾讯
    m("codebuddy", "CodeBuddy CLI", "写入 ~/.codebuddy/models.json（CodeBuddy 命令行自定义模型，OpenAI 格式）", "~/.codebuddy/models.json", "tencent", "腾讯（Tencent）", 5, "cli", "CLI", "codebuddy", "cli", "codebuddy.svg"),
    m("codebuddy_native", "CodeBuddy CLI 原生版", "免 Node 原生二进制版（独立目录与 npm 版隔离），同样读取 ~/.codebuddy/models.json", "~/.codebuddy/models.json", "tencent", "腾讯（Tencent）", 5, "cli", "CLI · 原生", "codebuddy", "cli_native", "codebuddy.svg"),
    m("codebuddy_desktop", "CodeBuddy 桌面版", "写入 CodeBuddy IDE 支持热重载的 ~/.codebuddy/models.json（支持单独自定义规则）", "~/.codebuddy/models.json", "tencent", "腾讯（Tencent）", 5, "desktop", "桌面版", "codebuddy", "desktop", "codebuddy.svg"),
    m("codebuddy_vscode", "CodeBuddy VS Code 插件", "安装官方 VS Code 扩展并写 ~/.codebuddy/models.json（若插件用 ~/.codebuddycn 可自定义路径）", "~/.codebuddy/models.json", "tencent", "腾讯（Tencent）", 5, "plugin", "VS Code 插件", "codebuddy", "vscode_ext", "codebuddy.svg"),
    m("codebuddy_vs", "CodeBuddy Visual Studio 插件", "仅支持 VS 2022（17.x）及插件内腾讯云官方账号登录；导入配置时安全跳过、不写 Key 文件", "%LOCALAPPDATA%\\Microsoft\\VisualStudio", "tencent", "腾讯（Tencent）", 5, "plugin", "VS 插件 · 仅账号", "codebuddy", "vs_ext", "codebuddy.svg"),
    m(workbuddy::ID, "WorkBuddy 桌面版", "写入 ~/.workbuddy/models.json：为每个启用的模型添加一条自定义模型", "~/.workbuddy/models.json", "tencent", "腾讯（Tencent）", 5, "desktop", "桌面版", "workbuddy", "desktop", "workbuddy.png"),
    // 阿里巴巴
    m("qoder", "Qoder CLI 国际版", "只写国际版 ~/.qoder/settings.json 的 providers 与默认模型（不碰国内版目录）", "~/.qoder/settings.json", "alibaba", "阿里巴巴", 6, "cli", "CLI · 国际版", "qoder", "cli", "qoder.svg"),
    m("qoder_cn", "Qoder CLI 国内版", "只写国内版 ~/.qoder-cn/settings.json 的 providers 与默认模型（与国际版隔离）", "~/.qoder-cn/settings.json", "alibaba", "阿里巴巴", 6, "cli", "CLI · 国内版", "qoder", "cli_cn", "qoder.svg"),
    m("qoder_desktop", "Qoder IDE 桌面版", "写入 Qoder IDE 使用的 ~/.qoder/settings.json 供应商配置（独立于国内版卡片）", "~/.qoder/settings.json", "alibaba", "阿里巴巴", 6, "desktop", "桌面版", "qoder", "desktop", "qoder.svg"),
    m("qoder_cn_desktop", "Qoder CN IDE 国内桌面版", "安装 Qoder CN IDE 国内桌面版并写 ~/.qoder-cn/settings.json（与国际版桌面版隔离）", "~/.qoder-cn/settings.json", "alibaba", "阿里巴巴", 6, "desktop", "桌面版 · 国内", "qoder", "desktop_cn", "qoder.svg"),
    m("qwen_code", "Qwen Code CLI", "通义千问官方命令行 qwen；写 ~/.qwen/settings.json 的 modelProviders.openai 裸数组与 env，支持第三方 OpenAI 接口", "~/.qwen/settings.json", "alibaba", "阿里巴巴", 6, "cli", "CLI · 通义千问", "qwen_code", "cli", "qwen.svg"),
    m("qwen_code_vscode", "Qwen Code VS Code 插件", "安装官方 qwenlm.qwen-code-vscode-ide-companion 插件；与 Qwen Code CLI 共用 ~/.qwen/settings.json", "~/.qwen/settings.json", "alibaba", "阿里巴巴", 6, "plugin", "VS Code 插件 · 通义千问", "qwen_code", "vscode_ext", "qwen.svg"),
    // DeepSeek
    m(dsh::ID, "DeepSeek Harness (DSH) CLI", "命令行版 dsh（npm @deepseek-ai/dsh）；写入 ~/.dsh/.credentials.yaml 与各 profile 的 cordis.patch.yml", "~/.dsh/.credentials.yaml + cordis.patch.yml", "deepseek", "DeepSeek（深度求索）", 7, "cli", "CLI", "dsh", "cli", "dsh.svg"),
    m("dsh_next", "DeepSeek Harness NEXT 桌面版", "DSH NEXT 新版桌面应用（官网 channel=next 渠道，GitHub 校验 SHA256）；与 CLI 共用 ~/.dsh 配置，注册表与原版桌面版独立识别", "~/.dsh/.credentials.yaml + cordis.patch.yml", "deepseek", "DeepSeek（深度求索）", 7, "desktop", "桌面版 · NEXT", "dsh", "next", "dsh.svg"),
    m("dsh_desktop", "DeepSeek Harness Desktop 桌面版", "原版 DSH Desktop 桌面应用（官网稳定渠道，区别于 NEXT 新版）；与 CLI / NEXT 共用 ~/.dsh 配置", "~/.dsh/.credentials.yaml + cordis.patch.yml", "deepseek", "DeepSeek（深度求索）", 7, "desktop", "桌面版 · 原版", "dsh", "desktop", "dsh.svg"),
    // MiniMax
    m(mcode::ID, "MiniMax MCode CLI", "写入 ~/.minimax/config.yaml 的 custom_provider", "~/.minimax/config.yaml", "minimax", "MiniMax", 8, "cli", "CLI", "mcode", "cli", "mcode.svg"),
    // 智谱
    m(zcode::ID, "ZCode 桌面版", "写入 ~/.zcode/v2/provider_config.json 的个人供应商层", "~/.zcode/v2/provider_config.json", "zai", "智谱（Z.ai）", 9, "desktop", "桌面版", "zcode", "desktop", "zcode.png"),
    // xAI
    m(grok_build::ID, "Grok Build CLI", "写入 ~/.grok/config.toml 的默认模型与 [model] 定义", "~/.grok/config.toml", "xai", "xAI", 10, "cli", "CLI", "grok_build", "cli", "grok_build.svg"),
    m("grok_bot", "Grok Bot 桌面版", "云端电脑上的 AI 队友应用（Grok Bot 官方客户端）；仅支持官方账号登录，导入时安全跳过、不写 Key 文件", "%LOCALAPPDATA%\\Programs\\Grok Bot", "xai", "xAI", 10, "desktop", "桌面版 · 仅账号", "grok_bot", "desktop", "grok_build.svg"),
    // GitHub
    m(copilot_cli::ID, "GitHub Copilot CLI", "写入 ~/.copilot/providers.json 的自定义 BYOK 模型供应商", "~/.copilot/providers.json", "github", "GitHub", 11, "cli", "CLI", "copilot_cli", "cli", "copilot_cli.svg"),
    // 开源组
    m(opencode::ID, "OpenCode CLI", "在 ~/.config/opencode/opencode.json 注册供应商并设为默认模型（开源）", "~/.config/opencode/opencode.json", "opensource", "开源组（社区开源项目）", 99, "cli", "CLI · 开源", "opencode", "cli", "opencode.svg"),
    m("opencode_desktop", "OpenCode 桌面版", "OpenCode 官方桌面应用，与 CLI 共用 ~/.config/opencode/opencode.json（开源）", "~/.config/opencode/opencode.json", "opensource", "开源组（社区开源项目）", 99, "desktop", "桌面版 · 开源", "opencode", "desktop", "opencode.svg"),
    m("opencode_vscode", "OpenCode VS Code 插件", "安装 sst-dev.opencode 扩展，与 CLI 共用 ~/.config/opencode/opencode.json（开源）", "~/.config/opencode/opencode.json", "opensource", "开源组（社区开源项目）", 99, "plugin", "VS Code 插件 · 开源", "opencode", "vscode_ext", "opencode.svg"),
    m(openclaw::ID, "OpenClaw CLI", "写入 ~/.openclaw/openclaw.json（JSON5）：models.providers 与默认模型（开源）", "~/.openclaw/openclaw.json", "opensource", "开源组（社区开源项目）", 99, "cli", "CLI · 开源", "openclaw", "cli", "openclaw.svg"),
    m(pi::ID, "Pi Coding Agent CLI", "写入 ~/.pi/agent/models.json 的 providers 配置（开源）", "~/.pi/agent/models.json", "opensource", "开源组（社区开源项目）", 99, "cli", "CLI · 开源", "pi", "cli", "pi.svg"),
    m(omp::ID, "OMP (Oh My Pi) CLI", "写入 ~/.omp/agent/models.yml 的 providers 配置（开源）", "~/.omp/agent/models.yml", "opensource", "开源组（社区开源项目）", 99, "cli", "CLI · 开源", "omp", "cli", "omp.svg"),
    m(hermes::ID, "Hermes Agent CLI", "写入 %LOCALAPPDATA%\\hermes\\config.yaml 的 custom_providers（NousResearch 开源）", "%LOCALAPPDATA%\\hermes\\config.yaml", "opensource", "开源组（社区开源项目）", 99, "cli", "CLI · 开源", "hermes", "cli", "hermes.png"),
    m(ccswitch::ID, "CC Switch 桌面版", "把供应商写入 CC Switch 的 providers 表（Claude 与 Codex 两组，开源）", "~/.cc-switch/cc-switch.db", "opensource", "开源组（社区开源项目）", 99, "desktop", "桌面版 · 开源", "ccswitch", "desktop", "ccswitch.png"),
    m("iflow", "iFlow CLI（心流）", "心流官方终端编程助手（@iflow-ai/iflow-cli）；写 ~/.iflow/settings.json 的 openai-compatible 认证与模型（开源）", "~/.iflow/settings.json", "opensource", "开源组（社区开源项目）", 99, "cli", "CLI · 开源", "iflow", "cli", "iflow.svg"),
    m("crush", "Crush CLI", "Charm 开源终端 AI 编程 Agent（@charmland/crush）；写 ~/.config/crush/crush.json 的 openai-compat 供应商与默认模型", "~/.config/crush/crush.json", "opensource", "开源组（社区开源项目）", 99, "cli", "CLI · 开源", "crush", "cli", "crush.svg"),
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
    use crate::toolmgr::plans::MethodKind;
    let ed = crate::toolmgr::plans::find_edition(m.app_id, m.edition_id);
    let npm_pkg = match &ed.as_ref().map(|e| &e.method) {
        Some(MethodKind::Npm { pkg, .. }) => Some(*pkg),
        _ => None,
    };
    let looks_like_npm = |b: &Path| -> bool {
        match npm_pkg {
            None => true,
            Some(pkg) => {
                let parent = b.parent().unwrap_or_else(|| Path::new(""));
                if parent.join("node_modules").join(pkg).is_dir() {
                    return true;
                }
                let ext = b.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
                ext == "cmd" || ext == "bat" || ext == "ps1"
            }
        }
    };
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
        // npm 包可能在多个前缀下并存：收集所有候选前缀，按 package.json 版本取最高者（与版本徽标保持一致）
        if let Some(pkg) = npm_pkg {
            let mut roots: Vec<PathBuf> = dirs.clone();
            let eff = crate::toolmgr::runtime::current_effective_path(home);
            for seg in eff.split(';').map(|s| s.trim()).filter(|s| !s.is_empty()) {
                let p = PathBuf::from(seg);
                if !roots.contains(&p) {
                    roots.push(p);
                }
            }
            let roaming_npm = home.join("AppData/Roaming/npm");
            if !roots.contains(&roaming_npm) {
                roots.push(roaming_npm);
            }
            let mut best: Option<(PathBuf, String)> = None;
            for r in roots {
                let sub = if ed.bin_subdir.is_empty() { r.clone() } else { r.join(&ed.bin_subdir) };
                let has_pkg_dir = r.join("node_modules").join(pkg).is_dir();
                let matched = bin_names.iter().any(|bn| {
                    ["cmd", "bat", "ps1"].iter().any(|ext| sub.join(format!("{bn}.{ext}")).is_file()) || (has_pkg_dir && sub.join(format!("{bn}.exe")).is_file())
                });
                if !matched {
                    continue;
                }
                let ver = crate::toolmgr::plans::npm_pkg_version_at(&r, pkg);
                let replace = match &best {
                    None => true,
                    Some((_, bv)) if bv.is_empty() => !ver.is_empty(),
                    Some((_, bv)) if !ver.is_empty() => crate::toolmgr::plans::version_cmp(&ver, bv).is_gt(),
                    _ => false,
                };
                if replace {
                    best = Some((r, ver));
                }
            }
            if let Some((root, _)) = best {
                return (true, root.to_string_lossy().to_string());
            }
        }
        for d in &dirs {
            for bn in bin_names {
                if let Some(b) = crate::toolmgr::plans::find_bin_in_dir(d, ed.bin_subdir, bn) {
                    if looks_like_npm(&b) {
                        let dir = b.parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
                        return (true, dir);
                    }
                }
            }
        }
    }
    if npm_pkg.is_some() {
        // npm 包在 PATH 上只认 .cmd/.bat/.ps1 或带 node_modules/<pkg> 的目录，防止原生 codebuddy.exe 被误判为 npm 版
        let eff = crate::toolmgr::runtime::current_effective_path(home);
        for seg in eff.split(';').map(|s| s.trim()).filter(|s| !s.is_empty()) {
            let d = PathBuf::from(seg);
            for bn in bin_names {
                for ext in ["cmd", "bat", "ps1"] {
                    let p = d.join(format!("{bn}.{ext}"));
                    if p.is_file() && looks_like_npm(&p) {
                        return (true, d.to_string_lossy().to_string());
                    }
                }
            }
        }
        return (false, String::new());
    }
    if let Some(b) = bin_on_path_any(bin_names) {
        return (true, b.parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default());
    }
    (false, String::new())
}

fn desktop_reg_state(app_id: &str, edition_id: &str, reg_apps: &[crate::toolmgr::plans::RegApp]) -> Option<(bool, String)> {
    let r = crate::toolmgr::plans::best_desktop_reg_entry(app_id, edition_id, reg_apps)?;
    let dir = crate::toolmgr::plans::dir_from_reg_entry(r).map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
    Some((true, dir))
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
        "grok_bot" => desktop_reg_state(m.app_id, m.edition_id, reg_apps).unwrap_or((false, String::new())),
        "workbuddy" | "codebuddy_desktop" | "kimi_desktop" | "zcode" | "agy_desktop" => {
            desktop_reg_state(m.app_id, m.edition_id, reg_apps).unwrap_or((false, String::new()))
        }
        "qoder_desktop" | "qoder_cn_desktop" => {
            desktop_reg_state(m.app_id, m.edition_id, reg_apps).unwrap_or((false, String::new()))
        }
        "codex_plus" | "dsh_next" | "dsh_desktop" => {
            desktop_reg_state(m.app_id, m.edition_id, reg_apps).unwrap_or((false, String::new()))
        }
        "opencode_desktop" => {
            let reg = desktop_reg_state(m.app_id, m.edition_id, reg_apps).unwrap_or((false, String::new()));
            if reg.0 {
                return reg;
            }
            if let Some(ed) = crate::toolmgr::plans::find_edition(m.app_id, m.edition_id) {
                let def = crate::toolmgr::plans::default_dir_for(home, m.app_id, &ed);
                let loc = crate::toolmgr::plugins::find_opencode_desktop_local(reg_apps, &rec_dirs, &def);
                return (loc.installed, loc.install_dir);
            }
            (false, String::new())
        }
        "codebuddy_vscode" | "claude_code_vscode" | "codex_vscode" | "gemini_cli_vscode" | "kimi_vscode" | "opencode_vscode" | "qwen_code_vscode" => {
            if let Some(ed) = crate::toolmgr::plans::find_edition(m.app_id, m.edition_id) {
                if let crate::toolmgr::plans::MethodKind::VsCodeExt { ext_id } = ed.method {
                    return crate::toolmgr::plugins::find_vscode_ext_local(home, ext_id)
                        .map(|(p, _)| (true, p.to_string_lossy().to_string()))
                        .unwrap_or((false, String::new()));
                }
            }
            (false, String::new())
        }
        "codebuddy_vs" => {
            let vs_insts = crate::toolmgr::plugins::list_vs_instances();
            crate::toolmgr::plugins::find_vs_ext_local(&crate::toolmgr::plans::local_appdata(home), &vs_insts, "TencentCloudAICodeAssistant.4cc90f7d-6c9c-422e-ba3b-b6762be1e43b")
                .map(|(p, _)| (true, p.to_string_lossy().to_string()))
                .unwrap_or((false, String::new()))
        }
        "codebuddy_native" => {
            crate::toolmgr::plugins::find_codebuddy_native_local(home, &rec_dirs)
                .map(|(p, _)| (true, p.to_string_lossy().to_string()))
                .unwrap_or((false, String::new()))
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
        "qwen_code" => cli_state(m, home, &["qwen"], &[], &rec_dirs),
        "iflow" => cli_state(m, home, &["iflow"], &[], &rec_dirs),
        "crush" => cli_state(m, home, &["crush"], &[], &rec_dirs),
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
