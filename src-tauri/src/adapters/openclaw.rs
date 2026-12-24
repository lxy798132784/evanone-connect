use super::{AdapterOutput, Ctx, WriteJob, SLUG};
use crate::fsutil::{mask, read_opt};
use crate::model::{FieldChange, FilePlan, TargetPlan};
use serde_json::{json, Value};
use std::path::Path;

pub const ID: &str = "openclaw";
pub const NAME: &str = "OpenClaw";
pub const DESC: &str = "写入 ~/.openclaw/openclaw.json（JSON5）：models.providers.evanone（baseUrl / apiKey / api / models）并把默认模型指向 evanone";
pub const HINT: &str = "重启 OpenClaw 网关（openclaw gateway restart）后生效。";

pub fn build(home: &Path, ctx: &Ctx) -> AdapterOutput {
    let path = home.join(".openclaw").join("openclaw.json");
    let existed = path.exists();
    let old = read_opt(&path).unwrap_or_default();

    let mut root: Value = if old.trim().is_empty() {
        json!({ "models": { "mode": "merge", "providers": {} } })
    } else {
        match json5::from_str::<Value>(&old) {
            Ok(v @ Value::Object(_)) => v,
            _ => {
                return AdapterOutput::err(
                    ID,
                    NAME,
                    format!("{} 解析失败，已跳过以免破坏你原有的配置。", path.display()),
                )
            }
        }
    };

    let mut warnings: Vec<String> = Vec::new();
    if existed {
        warnings.push("OpenClaw 使用 JSON5：写回后会变成标准 JSON，原有注释会丢失（原文件已备份，可回滚）。".into());
    }
    let models = ctx.models_enabled.clone();
    if models.is_empty() {
        warnings.push("还没有启用任何模型：供应商会写入，但 models 列表与默认模型不会更新。".into());
    }

    let model_entries: Vec<Value> = models.iter().map(|m| json!({ "id": m, "name": m })).collect();
    let provider_val = json!({
        "baseUrl": ctx.base_openai,
        "apiKey": ctx.key,
        "api": "openai-completions",
        "models": model_entries
    });

    let obj = root.as_object_mut().unwrap();
    let mut changes: Vec<FieldChange> = Vec::new();

    // models.mode 保持 merge（不覆盖用户的其它 provider）
    let models_slot = obj.entry("models".to_string()).or_insert_with(|| json!({ "mode": "merge", "providers": {} }));
    if !models_slot.is_object() {
        return AdapterOutput::err(ID, NAME, "openclaw.json 里的 models 字段不是对象，已跳过。");
    }
    let models_obj = models_slot.as_object_mut().unwrap();
    if !models_obj.contains_key("mode") {
        models_obj.insert("mode".into(), json!("merge"));
    }
    let providers_slot = models_obj.entry("providers".to_string()).or_insert_with(|| json!({}));
    if !providers_slot.is_object() {
        return AdapterOutput::err(ID, NAME, "openclaw.json 里的 models.providers 字段不是对象，已跳过。");
    }
    let providers = providers_slot.as_object_mut().unwrap();
    let prev = providers.get(SLUG).cloned();
    providers.insert(SLUG.to_string(), provider_val);

    match &prev {
        None => changes.push(FieldChange {
            field: format!("models.providers.{SLUG}"),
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
                    field: format!("models.providers.{SLUG}.baseUrl"),
                    before: if prev_base.is_empty() { "（未设置）".into() } else { prev_base.to_string() },
                    after: ctx.base_openai.clone(),
                });
            }
            if prev_key != ctx.key {
                changes.push(FieldChange {
                    field: format!("models.providers.{SLUG}.apiKey"),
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
                    field: format!("models.providers.{SLUG}.models"),
                    before: if prev_models.is_empty() { "（无）".into() } else { prev_models.join("、") },
                    after: if models.is_empty() { "（无）".into() } else { models.join("、") },
                });
            }
            if changes.is_empty() {
                // 配置完全一致：保持 changes 为空 → unchanged
            }
        }
    }

    // 默认模型：agents.defaults.model.primary = "evanone/<首个启用模型>"
    if let Some(first) = models.first() {
        let want = format!("{SLUG}/{first}");
        let agents_slot = obj.entry("agents".to_string()).or_insert_with(|| json!({}));
        if agents_slot.is_object() {
            let agents = agents_slot.as_object_mut().unwrap();
            let defaults_slot = agents.entry("defaults".to_string()).or_insert_with(|| json!({}));
            if defaults_slot.is_object() {
                let defaults = defaults_slot.as_object_mut().unwrap();
                let model_slot = defaults.entry("model".to_string()).or_insert_with(|| json!({}));
                let prev_primary = model_slot
                    .get("primary")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                if prev_primary != want {
                    changes.push(FieldChange {
                        field: "agents.defaults.model.primary".into(),
                        before: if prev_primary.is_empty() { "（未设置）".into() } else { prev_primary },
                        after: want.clone(),
                    });
                    if model_slot.is_object() {
                        model_slot.as_object_mut().unwrap().insert("primary".into(), json!(want));
                    } else {
                        *model_slot = json!({ "primary": want });
                    }
                }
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
                note: None,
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
