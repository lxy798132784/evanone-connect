use serde::{Deserialize, Serialize};

/// 应用设置（保存在本机 AppData，不上传）
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub provider_name: String,
    /// Anthropic 协议出口，例如 https://api.evanone.com
    pub base_anthropic: String,
    /// OpenAI 协议出口，例如 https://api.evanone.com/v1
    pub base_openai: String,
    /// 本站控制台地址（账号登录用），例如 https://evanone.com
    pub site_base: String,
    /// 上次登录的用户名（仅用户名，不存密码）
    pub username: String,
    /// manual | account
    pub login_mode: String,
    /// Claude Code: ANTHROPIC_MODEL（留空则不改）
    pub claude_model: String,
    pub claude_opus: String,
    pub claude_sonnet: String,
    pub claude_haiku: String,
    /// Codex: model（留空则不改）
    pub codex_model: String,
    /// Gemini CLI: GEMINI_MODEL（留空则不改）
    pub gemini_model: String,
    /// 旧版字段：未拉取过模型列表时的 OpenCode 模型兜底
    pub opencode_models: Vec<String>,
    /// 最近一次从接口拉取到的模型列表
    pub models: Vec<String>,
    /// 在模型列表里被停用的模型
    pub disabled_models: Vec<String>,
    /// OpenCode 鉴权字段：apiKey | authToken
    pub opencode_auth: String,
    pub remember_key: bool,
    pub saved_key: String,
    /// 按目标 id 保存的自定义写入规则（启用后替代内置适配器的文件写入）
    pub target_overrides: std::collections::BTreeMap<String, TargetOverride>,
    /// Codex wire_api：responses（默认）| chat（Chat Completions 兼容端点）
    pub codex_wire_api: String,
    /// 显式模型列表接口地址（可选；留空则按 base_openai / base_anthropic 自动推导候选）
    pub models_url: String,
    /// 模型列表接口协议：openai（默认，自动尝试 OpenAI 与 Anthropic）| gemini（Gemini 原生 /v1beta/models）
    pub api_format: String,
    /// 第三方站点当前选用的预设模板 id（自定义为 custom）
    pub thirdparty_preset: String,
    /// 第三方站点记住的 Key（仅 remember_key 开启时落盘）
    pub thirdparty_key: String,
}

/// 单个目标应用的自定义写入配置
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TargetOverride {
    /// 是否启用自定义写入（关闭时使用内置适配器）
    pub enabled: bool,
    /// 自定义写入文件列表（对 ccswitch 仅取 db_path）
    pub files: Vec<TargetFileRule>,
    /// CC Switch 专用：自定义 SQLite 数据库路径（空则用默认路径）
    pub db_path: String,
}

/// 一条文件写入规则
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TargetFileRule {
    /// 目标文件路径，支持 ~、%LOCALAPPDATA% 等
    pub path: String,
    /// 要写入或合并的内容，支持 {{key}}、{{base_openai}} 等占位符
    pub content: String,
    /// json | toml | yaml | text（留空按扩展名推断）
    pub format: String,
    /// true = 把片段深度合并到现有文件；false = 用 content 整体覆盖文件
    pub merge: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct TargetDraft {
    pub id: String,
    pub name: String,
    pub files: Vec<TargetFileRule>,
    pub db_path: String,
    pub is_ccswitch: bool,
    pub warnings: Vec<String>,
    pub note: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct CustomFilePreview {
    pub path: String,
    pub action: String,
    pub format: String,
    pub merge: bool,
    pub before: String,
    pub after: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct TargetCustomPreview {
    pub id: String,
    pub name: String,
    pub ok: bool,
    pub error: Option<String>,
    pub files: Vec<FilePlan>,
    pub details: Vec<CustomFilePreview>,
    pub warnings: Vec<String>,
    pub hint: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            provider_name: "Evanone".into(),
            base_anthropic: "https://api.evanone.com".into(),
            base_openai: "https://api.evanone.com/v1".into(),
            site_base: "https://evanone.com".into(),
            username: String::new(),
            login_mode: "manual".into(),
            claude_model: String::new(),
            claude_opus: String::new(),
            claude_sonnet: String::new(),
            claude_haiku: String::new(),
            codex_model: String::new(),
            gemini_model: String::new(),
            opencode_models: Vec::new(),
            models: Vec::new(),
            disabled_models: Vec::new(),
            opencode_auth: "apiKey".into(),
            remember_key: false,
            saved_key: String::new(),
            target_overrides: std::collections::BTreeMap::new(),
            codex_wire_api: "responses".into(),
            models_url: String::new(),
            api_format: "openai".into(),
            thirdparty_preset: String::new(),
            thirdparty_key: String::new(),
        }
    }
}

impl Settings {
    /// 生效的模型列表：优先用拉取到的列表去掉停用项，否则退回 Legacy 字段
    pub fn enabled_models(&self) -> Vec<String> {
        if self.models.is_empty() {
            self.opencode_models
                .iter()
                .map(|m| m.trim().to_string())
                .filter(|m| !m.is_empty())
                .collect()
        } else {
            self.models
                .iter()
                .filter(|m| !self.disabled_models.contains(m))
                .cloned()
                .collect()
        }
    }
}

/// 某个客户端在本机的安装形态：CLI / 桌面版 / 插件宿主
#[derive(Clone, Debug, Serialize)]
pub struct SurfaceInfo {
    pub kind: String,
    pub name: String,
    pub installed: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct TargetInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub path_hint: String,
    pub installed: bool,
    pub supported: bool,
    pub notes: Vec<String>,
    pub surfaces: Vec<SurfaceInfo>,
    /// 所属分组 id（厂商 id 或 opensource）
    pub group: String,
    /// 分组显示名（如 Anthropic / 开源组）
    pub group_name: String,
    pub group_order: u32,
    /// 形态：cli | desktop
    pub kind: String,
    /// 版本徽标：CLI / 桌面版 / CLI · 国际版 / CLI · 国内版 等
    pub badge: String,
    /// toolmgr 安装模块的 app_id 与 edition_id（精确对应这一个版本）
    pub app_id: String,
    pub edition_id: String,
    /// assets/logos 下的图标文件名
    pub logo: String,
    /// 探测到的本机安装目录（用于打开本地路径与展示，可能为空）
    pub install_dir: String,
}

/// 第三方 / 官方供应商接入模板（参考 cc-switch 与 Codex++ presets）
#[derive(Clone, Debug, Serialize)]
pub struct ProviderPreset {
    pub id: String,
    pub name: String,
    pub category: String,       // official | cn_official | aggregator | custom
    pub category_label: String, // 官方供应商 / 国内厂商 / 聚合与中转 / 自定义
    pub protocol: String,       // responses | chatCompletions | anthropic | gemini
    pub protocol_label: String,
    pub wire_api: String,       // responses | chat
    pub base_openai: String,
    pub base_anthropic: String,
    pub models_url: String,
    pub api_format: String,     // openai | gemini
    pub model_list: Vec<String>,
    pub claude_model: String,
    pub claude_sonnet: String,
    pub claude_haiku: String,
    pub claude_opus: String,
    pub codex_model: String,
    pub gemini_model: String,
    pub website_url: String,
    pub api_key_url: String,
    pub key_placeholder: String,
    pub region_tag: String,     // 国内 | 海外 | ""
    pub note: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct FieldChange {
    pub field: String,
    pub before: String,
    pub after: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct FilePlan {
    pub path: String,
    /// create | modify | unchanged | db
    pub action: String,
    pub changes: Vec<FieldChange>,
    pub note: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct TargetPlan {
    pub id: String,
    pub name: String,
    pub ok: bool,
    pub error: Option<String>,
    pub files: Vec<FilePlan>,
    pub warnings: Vec<String>,
    pub hint: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TargetResult {
    pub id: String,
    pub name: String,
    pub ok: bool,
    pub message: String,
    pub details: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ApplyResult {
    pub tx_id: String,
    pub results: Vec<TargetResult>,
    pub can_rollback: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct TxMeta {
    pub id: String,
    pub created_at: u64,
    pub provider_name: String,
    pub key_masked: String,
    pub rolled_back: bool,
    pub targets: Vec<TxTarget>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TxTarget {
    pub id: String,
    pub name: String,
    pub ok: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TxEntry {
    pub target: String,
    /// file | ccswitch
    pub kind: String,
    pub path: String,
    pub existed: bool,
    pub backup_file: Option<String>,
    pub db_undo: Option<serde_json::Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TxManifest {
    pub id: String,
    pub created_at: u64,
    pub provider_name: String,
    pub key_masked: String,
    pub entries: Vec<TxEntry>,
    pub results: Vec<TxTarget>,
    pub rolled_back: bool,
}

/* -------------------- 网络接口返回结构 -------------------- */

#[derive(Clone, Debug, Serialize)]
pub struct SiteUser {
    pub id: i64,
    pub username: String,
    pub display_name: String,
    /// New API 配额点数（500000 = $1）
    pub quota: f64,
    pub used_quota: f64,
    /// 折算后的可用余额（美元，按 500000 点 = $1 估算）
    pub balance: f64,
    pub group: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct SiteKey {
    pub id: i64,
    pub name: String,
    /// 完整 Key（仅在本机前端内存中使用，不落盘）
    pub key: String,
    pub masked: String,
    pub status: i64,
    pub unlimited_quota: bool,
    pub remain_quota: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct SiteLogin {
    pub ok: bool,
    pub user: SiteUser,
    pub keys: Vec<SiteKey>,
    pub access_token: String,
    pub notice: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ModelsResult {
    pub models: Vec<String>,
    pub source: String,
    pub tried: Vec<String>,
}
