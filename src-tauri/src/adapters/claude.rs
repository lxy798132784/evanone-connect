use super::{AdapterOutput, Ctx, WriteJob};
use crate::fsutil::{json_set_str, mask, read_opt};
use crate::model::{FieldChange, FilePlan, TargetPlan};
use serde_json::{json, Value};
use std::path::Path;

pub const ID: &str = "claude_code";
pub const NAME: &str = "Claude Code";
pub const DESC: &str = "写入 ~/.claude/settings.json 的 env 字段（ANTHROPIC_BASE_URL / ANTHROPIC_AUTH_TOKEN），Claude Code CLI 使用";
pub const HINT: &str = "重新打开 Claude Code（或新开一个终端）后生效。";

/// Claude Code 与 CC Switch 共用的 env 映射（顺序固定，值来自当前设置）
pub fn desired_env(ctx: &Ctx) -> Vec<(String, String)> {
    let mut v = vec![
        ("ANTHROPIC_BASE_URL".to_string(), ctx.base_anthropic.clone()),
        ("ANTHROPIC_AUTH_TOKEN".to_string(), ctx.key.clone()),
    ];
    for (k, val) in [
        ("ANTHROPIC_MODEL", &ctx.claude_model),
        ("ANTHROPIC_DEFAULT_OPUS_MODEL", &ctx.claude_opus),
        ("ANTHROPIC_DEFAULT_SONNET_MODEL", &ctx.claude_sonnet),
        ("ANTHROPIC_DEFAULT_HAIKU_MODEL", &ctx.claude_haiku),
    ] {
        let val = val.trim();
        if !val.is_empty() {
            v.push((k.to_string(), val.to_string()));
        }
    }
    v
}

pub fn build(home: &Path, ctx: &Ctx) -> AdapterOutput {
    let path = home.join(".claude").join("settings.json");
    let mut warnings: Vec<String> = Vec::new();
    for var in ["ANTHROPIC_BASE_URL", "ANTHROPIC_AUTH_TOKEN", "ANTHROPIC_API_KEY"] {
        if std::env::var(var).map(|v| !v.is_empty()).unwrap_or(false) {
            warnings.push(format!(
                "当前环境变量里存在 {var}，它会覆盖 settings.json 里的同名配置；如果导入后不生效，请先取消这个环境变量。"
            ));
        }
    }

    let existed = path.exists();
    let existing = read_opt(&path).unwrap_or_default();
    let mut root: Value = if existing.trim().is_empty() {
        json!({})
    } else {
        match serde_json::from_str::<Value>(&existing) {
            Ok(v @ Value::Object(_)) => v,
            _ => {
                return AdapterOutput::err(
                    ID,
                    NAME,
                    format!("{} 不是合法的 JSON 对象，已跳过以免破坏你原有的配置。", path.display()),
                )
            }
        }
    };

    let obj = root.as_object_mut().unwrap();
    let env_slot = obj.entry("env".to_string()).or_insert_with(|| json!({}));
    if !env_slot.is_object() {
        return AdapterOutput::err(ID, NAME, "settings.json 里的 env 字段不是对象，已跳过以免破坏你原有的配置。");
    }
    let env = env_slot.as_object_mut().unwrap();

    let mut changes: Vec<FieldChange> = Vec::new();
    for (k, v) in desired_env(ctx) {
        let sensitive = k.contains("TOKEN") || k.contains("KEY");
        json_set_str(env, &k, &format!("env.{k}"), &v, sensitive, &mut changes);
    }
    if let Some(old) = env.remove("ANTHROPIC_API_KEY") {
        let old_s = old.as_str().map(|s| s.to_string()).unwrap_or_default();
        if !old_s.is_empty() {
            changes.push(FieldChange {
                field: "env.ANTHROPIC_API_KEY".into(),
                before: mask(&old_s),
                after: "（已移除，避免与 ANTHROPIC_AUTH_TOKEN 冲突）".into(),
            });
        }
    }

    let content = serde_json::to_string_pretty(&root).unwrap_or_default() + "\n";
    let unchanged = existed && content == existing;
    let action = if unchanged {
        "unchanged"
    } else if existed {
        "modify"
    } else {
        "create"
    };

    let plan = TargetPlan {
        id: ID.into(),
        name: NAME.into(),
        ok: true,
        error: None,
        files: vec![FilePlan {
            path: path.display().to_string(),
            action: action.into(),
            changes,
            note: None,
        }],
        warnings,
        hint: Some(HINT.into()),
    };
    let writes = if unchanged {
        vec![]
    } else {
        vec![WriteJob::File { path, content }]
    };
    AdapterOutput { plan, writes }
}
