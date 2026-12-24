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
    /// Claude Code: ANTHROPIC_MODEL（留空则不改）
    pub claude_model: String,
    pub claude_opus: String,
    pub claude_sonnet: String,
    pub claude_haiku: String,
    /// Codex: model（留空则不改）
    pub codex_model: String,
    /// OpenCode 可选模型 id 列表
    pub opencode_models: Vec<String>,
    /// OpenCode 鉴权字段：apiKey | authToken
    pub opencode_auth: String,
    pub remember_key: bool,
    pub saved_key: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            provider_name: "Evanone".into(),
            base_anthropic: "https://api.evanone.com".into(),
            base_openai: "https://api.evanone.com/v1".into(),
            claude_model: String::new(),
            claude_opus: String::new(),
            claude_sonnet: String::new(),
            claude_haiku: String::new(),
            codex_model: String::new(),
            opencode_models: vec!["claude-sonnet-4-6".into()],
            opencode_auth: "apiKey".into(),
            remember_key: false,
            saved_key: String::new(),
        }
    }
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
