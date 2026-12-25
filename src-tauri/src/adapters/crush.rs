use super::{AdapterOutput, Ctx, WriteJob, SLUG};
use crate::fsutil::{mask, read_opt};
use crate::model::{FieldChange, FilePlan, TargetPlan};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const ID: &str = "crush";
pub const NAME: &str = "Crush CLI";
pub const DESC: &str = "写入 ~/.config/crush/crush.json 的 providers.evanone（openai-compat）并设为 large/small 默认模型";
pub const HINT: &str = "重开终端执行 crush 即可使用；也可按 Ctrl+L（或 /model）切换 Crush 供应商下的模型。";

fn config_path(home: &Path) -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"));
    base.join("crush").join("crush.json")
}

pub fn build(home: &Path, ctx: &Ctx) -> AdapterOutput {
    let path = config_path(home);
    let existed = path.exists();
    let raw = read_opt(&path).unwrap_or_default();
    let mut root: Value = if raw.trim().is_empty() {
        json!({ "$schema": "https://charm.land/crush.json" })
    } else {
        match serde_json::from_str::<Value>(&raw) {
            Ok(v @ Value::Object(_)) => v,
            _ => {
                return AdapterOutput::err(
                    ID,
                    NAME,
                    format!("{} 不是合法的 JSON 对象，已跳过以免破坏原有 Crush 配置。", path.display()),
                )
            }
        }
    };

    let mut models: Vec<String> = Vec::new();
    for m in &ctx.models_enabled {
        if !m.trim().is_empty() && !models.contains(m) {
            models.push(m.clone());
        }
    }
    let mut warnings: Vec<String> = Vec::new();
    if models.is_empty() {
        warnings.push("还没有启用任何模型：已写入供应商，但默认模型暂未设置，请先在「模型列表」启用模型再导入。".into());
    }

    let model_list: Vec<Value> = models
        .iter()
        .map(|m| {
            json!({
                "id": m,
                "name": m,
                "context_window": 128000,
                "default_max_tokens": 8192
            })
        })
        .collect();
    let provider = json!({
        "type": "openai-compat",
        "base_url": ctx.base_openai,
        "api_key": ctx.key,
        "models": model_list
    });

    let obj = root.as_object_mut().unwrap();
    let mut changes: Vec<FieldChange> = Vec::new();
    let providers_slot = obj.entry("providers").or_insert_with(|| json!({}));
    let Some(providers) = providers_slot.as_object_mut() else {
        return AdapterOutput::err(ID, NAME, "crush.json 的 providers 不是对象，已跳过。");
    };
    let prev = providers.get(SLUG).cloned();
    match &prev {
        None => changes.push(FieldChange {
            field: format!("providers.{SLUG}"),
            before: "（不存在）".into(),
            after: format!("新增 openai-compat 供应商：base_url = {}，api_key = {}，模型 {} 个", ctx.base_openai, mask(&ctx.key), models.len()),
        }),
        Some(p) => {
            let pk = p.get("api_key").and_then(|v| v.as_str()).unwrap_or("");
            if pk != ctx.key {
                changes.push(FieldChange { field: format!("providers.{SLUG}.api_key"), before: mask(pk), after: mask(&ctx.key) });
            }
            let pb = p.get("base_url").and_then(|v| v.as_str()).unwrap_or("");
            if pb != ctx.base_openai {
                changes.push(FieldChange { field: format!("providers.{SLUG}.base_url"), before: pb.to_string(), after: ctx.base_openai.clone() });
            }
            let pn = p.get("models").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
            if pn != models.len() {
                changes.push(FieldChange { field: format!("providers.{SLUG}.models"), before: format!("{pn} 个"), after: format!("{} 个", models.len()) });
            }
        }
    }
    providers.insert(SLUG.into(), provider);

    if let Some(first) = models.first() {
        let sel = json!({ "model": first, "provider": SLUG });
        let models_slot = obj.entry("models").or_insert_with(|| json!({}));
        if let Some(ms) = models_slot.as_object_mut() {
            for slot in ["large", "small"] {
                let cur = ms.get(slot).and_then(|v| v.get("model")).and_then(|x| x.as_str()).unwrap_or("").to_string();
                if cur != *first {
                    changes.push(FieldChange {
                        field: format!("models.{slot}.model"),
                        before: if cur.is_empty() { "（未设置）".into() } else { cur },
                        after: first.clone(),
                    });
                }
                ms.insert(slot.into(), sel.clone());
            }
        }
    }

    let content = serde_json::to_string_pretty(&root).unwrap_or_default() + "\n";
    let unchanged = existed && content == raw;
    let mut writes = Vec::new();
    if unchanged {
        changes.clear();
    } else {
        writes.push(WriteJob::File { path: path.clone(), content });
    }

    AdapterOutput {
        plan: TargetPlan {
            id: ID.into(),
            name: NAME.into(),
            ok: true,
            error: None,
            files: vec![FilePlan {
                path: path.display().to_string(),
                action: if unchanged { "unchanged" } else if existed { "modify" } else { "create" }.into(),
                changes,
                note: Some("只改 providers.evanone 与 models.large/small 默认模型指向，其他供应商与设置保留".into()),
            }],
            warnings,
            hint: Some(HINT.into()),
        },
        writes,
    }
}
