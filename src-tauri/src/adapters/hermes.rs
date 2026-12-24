use super::{AdapterOutput, Ctx, WriteJob, SLUG};
use crate::fsutil::{mask, read_opt};
use crate::model::{FieldChange, FilePlan, TargetPlan};
use serde_json::{json, Map, Value};
use std::path::Path;

pub const ID: &str = "hermes";
pub const NAME: &str = "Hermes";
pub const DESC: &str = "写入 %LOCALAPPDATA%\\hermes\\config.yaml：model 块指向 evanone，并在 custom_providers 新增 Evanone";
pub const HINT: &str = "重新打开 Hermes Agent 会话后生效。";

fn fmt_or_unset(s: &str) -> String {
    if s.is_empty() {
        "（未设置）".into()
    } else {
        s.to_string()
    }
}

pub fn build(home: &Path, ctx: &Ctx) -> AdapterOutput {
    let path = home.join("AppData").join("Local").join("hermes").join("config.yaml");
    let existed = path.exists();
    let old = read_opt(&path).unwrap_or_default();

    let mut root: Value = if old.trim().is_empty() {
        json!({})
    } else {
        match serde_yaml::from_str::<Value>(&old) {
            Ok(v @ Value::Object(_)) => v,
            _ => {
                return AdapterOutput::err(
                    ID,
                    NAME,
                    format!("{} 解析失败（不是合法的 YAML 映射），已跳过以免破坏你原有的配置。", path.display()),
                )
            }
        }
    };

    let mut warnings: Vec<String> = Vec::new();
    if existed {
        warnings.push("Hermes 配置是 YAML：写回为标准 YAML，原有注释与空行格式会丢失（原文件已备份，可回滚）。".into());
    }
    let models = ctx.models_enabled.clone();
    if models.is_empty() {
        warnings.push("还没有启用任何模型：供应商会写入，但 model.default 与模型列表不会变化。".into());
    }
    let first = models.first().cloned();

    let obj = root.as_object_mut().unwrap();
    let mut changes: Vec<FieldChange> = Vec::new();

    // ---------- model 块 ----------
    let model_slot = obj.entry("model".to_string()).or_insert_with(|| json!({}));
    if !model_slot.is_object() {
        return AdapterOutput::err(ID, NAME, "config.yaml 里的 model 字段不是映射，已跳过。");
    }
    let model_obj = model_slot.as_object_mut().unwrap();

    let prev_provider = model_obj.get("provider").and_then(|v| v.as_str()).unwrap_or("").to_string();
    if prev_provider != SLUG {
        changes.push(FieldChange {
            field: "model.provider".into(),
            before: fmt_or_unset(&prev_provider),
            after: SLUG.into(),
        });
        model_obj.insert("provider".into(), json!(SLUG));
    }
    if let Some(m) = &first {
        let prev_default = model_obj.get("default").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if prev_default != *m {
            changes.push(FieldChange {
                field: "model.default".into(),
                before: fmt_or_unset(&prev_default),
                after: m.clone(),
            });
        }
        model_obj.insert("default".into(), json!(m));
    }
    let prev_base = model_obj.get("base_url").and_then(|v| v.as_str()).unwrap_or("").to_string();
    if prev_base != ctx.base_openai {
        changes.push(FieldChange {
            field: "model.base_url".into(),
            before: fmt_or_unset(&prev_base),
            after: ctx.base_openai.clone(),
        });
        model_obj.insert("base_url".into(), json!(ctx.base_openai));
    }

    // ---------- custom_providers 列表 ----------
    if !obj.contains_key("custom_providers") {
        obj.insert("custom_providers".into(), json!([]));
    }
    let Some(seq) = obj.get_mut("custom_providers").and_then(|v| v.as_array_mut()) else {
        return AdapterOutput::err(ID, NAME, "config.yaml 里的 custom_providers 不是列表，已跳过。");
    };
    let pos = seq
        .iter()
        .position(|p| p.get("name").and_then(|n| n.as_str()) == Some(ctx.provider_name.as_str()));

    // 以已有条目为底（保留用户额外字段），覆盖我们负责的键
    let mut entry: Map<String, Value> = match pos {
        Some(i) => seq[i].as_object().cloned().unwrap_or_default(),
        None => Map::new(),
    };
    entry.insert("name".into(), json!(ctx.provider_name));
    entry.insert("base_url".into(), json!(ctx.base_openai));
    entry.insert("api_key".into(), json!(ctx.key));
    if let Some(m) = &first {
        entry.insert("model".into(), json!(m));
    }
    if !models.is_empty() {
        let mut mmap = Map::new();
        for m in &models {
            mmap.insert(m.clone(), json!({}));
        }
        entry.insert("models".into(), Value::Object(mmap));
    }

    let label = format!("custom_providers[{}]", ctx.provider_name);
    let before_models: Vec<String> = match pos {
        Some(i) => seq[i]
            .get("models")
            .and_then(|v| v.as_object())
            .map(|o| o.keys().cloned().collect())
            .unwrap_or_default(),
        None => Vec::new(),
    };

    match pos {
        Some(i) => {
            seq[i] = Value::Object(entry);
            changes.push(FieldChange {
                field: label,
                before: format!("已存在（{} 个模型）", before_models.len()),
                after: format!(
                    "更新：base_url = {}，api_key = {}，模型 {} 个",
                    ctx.base_openai,
                    mask(&ctx.key),
                    models.len()
                ),
            });
        }
        None => {
            seq.push(Value::Object(entry));
            changes.push(FieldChange {
                field: label,
                before: "（不存在）".into(),
                after: format!(
                    "新增：base_url = {}，api_key = {}，模型 {} 个",
                    ctx.base_openai,
                    mask(&ctx.key),
                    models.len()
                ),
            });
        }
    }

    let mut content = serde_yaml::to_string(&root).unwrap_or_default();
    if !content.ends_with('\n') {
        content.push('\n');
    }
    let unchanged = existed && content == old;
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
                note: Some("只改 model 块与 custom_providers 里名为 Evanone 的条目，其余配置保留".into()),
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
