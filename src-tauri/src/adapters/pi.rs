use super::{AdapterOutput, Ctx, WriteJob, SLUG};
use crate::fsutil::{mask, read_opt};
use crate::model::{FieldChange, FilePlan, TargetPlan};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const ID: &str = "pi";
pub const NAME: &str = "pi";
pub const DESC: &str = "写入 ~/.pi/agent/models.json 的 providers.evanone（baseUrl / api / apiKey / models）";
pub const HINT: &str = "pi 的默认模型仍由它自己的 settings.json 管理；新会话里用 /model 选择 evanone 的模型即可。";

fn agent_dir(home: &Path) -> PathBuf {
    home.join(".pi").join("agent")
}

pub fn build(home: &Path, ctx: &Ctx) -> AdapterOutput {
    let path = agent_dir(home).join("models.json");
    let existed = path.exists();
    let old = read_opt(&path).unwrap_or_default();

    let mut root: Value = if old.trim().is_empty() {
        json!({ "providers": {} })
    } else {
        match serde_json::from_str::<Value>(&old) {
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

    let models = ctx.models_enabled.clone();
    let mut warnings: Vec<String> = Vec::new();
    if models.is_empty() {
        warnings.push("还没有启用任何模型：供应商会写入，但 pi 里暂时看不到可选模型。".into());
    }

    let model_entries: Vec<Value> = models.iter().map(|m| json!({ "id": m, "name": m })).collect();
    let provider_val = json!({
        "name": ctx.provider_name,
        "baseUrl": ctx.base_openai,
        "api": "openai-completions",
        "apiKey": ctx.key,
        "models": model_entries
    });

    let obj = root.as_object_mut().unwrap();
    let providers_slot = obj.entry("providers".to_string()).or_insert_with(|| json!({}));
    if !providers_slot.is_object() {
        return AdapterOutput::err(ID, NAME, "models.json 里的 providers 字段不是对象，已跳过。");
    }
    let providers = providers_slot.as_object_mut().unwrap();
    let prev = providers.get(SLUG).cloned();
    providers.insert(SLUG.to_string(), provider_val);

    let mut changes: Vec<FieldChange> = Vec::new();
    match &prev {
        None => changes.push(FieldChange {
            field: format!("providers.{SLUG}"),
            before: "（不存在）".into(),
            after: format!(
                "新增：baseUrl = {}，api = openai-completions，模型 {} 个",
                ctx.base_openai,
                models.len()
            ),
        }),
        Some(p) => {
            let prev_base = p.get("baseUrl").and_then(|v| v.as_str()).unwrap_or("");
            let prev_key = p.get("apiKey").and_then(|v| v.as_str()).unwrap_or("");
            if prev_base != ctx.base_openai {
                changes.push(FieldChange {
                    field: format!("providers.{SLUG}.baseUrl"),
                    before: if prev_base.is_empty() { "（未设置）".into() } else { prev_base.to_string() },
                    after: ctx.base_openai.clone(),
                });
            }
            if prev_key != ctx.key {
                changes.push(FieldChange {
                    field: format!("providers.{SLUG}.apiKey"),
                    before: if prev_key.is_empty() { "（未设置）".into() } else { mask(prev_key) },
                    after: mask(&ctx.key),
                });
            }
            let prev_models: Vec<String> = p
                .get("models")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|m| m.get("id").and_then(|x| x.as_str()).map(|s| s.to_string())).collect())
                .unwrap_or_default();
            if prev_models != models {
                changes.push(FieldChange {
                    field: format!("providers.{SLUG}.models"),
                    before: if prev_models.is_empty() { "（无）".into() } else { prev_models.join("、") },
                    after: if models.is_empty() { "（无）".into() } else { models.join("、") },
                });
            }
        }
    }

    let content = serde_json::to_string_pretty(&root).unwrap_or_default() + "\n";
    let unchanged = existed && content == old && prev.is_some();
    if unchanged {
        changes.clear();
    }
    let action = if unchanged {
        "unchanged"
    } else if existed {
        "modify"
    } else {
        "create"
    };

    AdapterOutput {
        plan: TargetPlan {
            id: ID.into(),
            name: NAME.into(),
            ok: true,
            error: None,
            files: vec![FilePlan {
                path: path.display().to_string(),
                action: action.into(),
                changes,
                note: Some("只替换 providers.evanone，其它 provider 保留".into()),
            }],
            warnings,
            hint: Some(HINT.into()),
        },
        writes: if unchanged {
            vec![]
        } else {
            vec![WriteJob::File { path, content }]
        },
    }
}
