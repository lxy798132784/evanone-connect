use super::{AdapterOutput, Ctx, WriteJob, SLUG};
use crate::fsutil::{mask, read_opt};
use crate::model::{FieldChange, FilePlan, TargetPlan};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const ID: &str = "zcode";
pub const NAME: &str = "ZCode";
pub const DESC: &str = "写入 ~/.zcode/v2/provider_config.json 的 providerConfigRules.providerRules 个人供应商层";
pub const HINT: &str = "重启 ZCode 后，在供应商列表里选择 Evanone 并挑选模型。";

fn config_path(home: &Path) -> PathBuf {
    std::env::var_os("ZCODE_CONFIG_DIR")
        .filter(|v| !v.is_empty())
        .map(|d| PathBuf::from(d).join("v2").join("provider_config.json"))
        .unwrap_or_else(|| home.join(".zcode").join("v2").join("provider_config.json"))
}

pub fn build(home: &Path, ctx: &Ctx) -> AdapterOutput {
    let path = config_path(home);
    let existed = path.exists();
    let old = read_opt(&path).unwrap_or_default();
    let mut root: Value = if old.trim().is_empty() {
        json!({ "schemaVersion": 1 })
    } else {
        match serde_json::from_str::<Value>(&old) {
            Ok(v @ Value::Object(_)) => v,
            _ => {
                return AdapterOutput::err(
                    ID,
                    NAME,
                    format!("{} 不是合法的 JSON 对象，已跳过以免破坏个人供应商层。", path.display()),
                )
            }
        }
    };

    let obj = root.as_object_mut().unwrap();
    match obj.get("schemaVersion") {
        None => {
            obj.insert("schemaVersion".into(), json!(1));
        }
        Some(Value::Number(n)) if n.as_i64() == Some(1) => {}
        Some(_) => {
            return AdapterOutput::err(
                ID,
                NAME,
                "provider_config.json 的 schemaVersion 不是 1，已跳过以免破坏新版格式。",
            )
        }
    }

    let mut warnings: Vec<String> = Vec::new();
    let models = ctx.models_enabled.clone();
    if models.is_empty() {
        warnings.push("还没有启用任何模型：供应商会写入，但 personalModelIds / modelOrder 为空。".into());
    }

    let cfg = obj
        .entry("config")
        .or_insert_with(|| json!({}))
        .as_object_mut();
    let Some(cfg) = cfg else {
        return AdapterOutput::err(ID, NAME, "provider_config.json 的 config 不是对象，已跳过。");
    };
    // ZCode 解码时这两个数组必须存在，否则整个个人层读不进去
    if !cfg.contains_key("modelConfigRules") {
        cfg.insert(
            "modelConfigRules".into(),
            json!({ "providerModelRules": [], "manualProviderModelRules": [] }),
        );
    }
    let pcr = cfg
        .entry("providerConfigRules")
        .or_insert_with(|| json!({}))
        .as_object_mut();
    let Some(pcr) = pcr else {
        return AdapterOutput::err(ID, NAME, "provider_config.json 的 providerConfigRules 不是对象，已跳过。");
    };
    let rules = pcr
        .entry("providerRules")
        .or_insert_with(|| json!([]))
        .as_array_mut();
    let Some(rules) = rules else {
        return AdapterOutput::err(ID, NAME, "provider_config.json 的 providerRules 不是数组，已跳过。");
    };

    let model_ids: Vec<Value> = models.iter().map(|m| json!(m)).collect();
    let rule = json!({
        "providerId": SLUG,
        "providerName": ctx.provider_name,
        "enabled": true,
        "config": {
            "group": "standard-personal",
            "access": { "type": "api-key", "apiKey": ctx.key },
            "api": { "type": "openai-chat-completions", "baseUrl": ctx.base_openai },
            "personalModelIds": model_ids,
            "modelOrder": model_ids
        }
    });

    let mut changes: Vec<FieldChange> = Vec::new();
    match rules.iter_mut().find(|r| r.get("providerId").and_then(|v| v.as_str()) == Some(SLUG)) {
        Some(slot) => {
            let prev_key = slot.pointer("/config/access/apiKey").and_then(|v| v.as_str()).unwrap_or("");
            let prev_models = slot.pointer("/config/modelOrder").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
            if prev_key != ctx.key {
                changes.push(FieldChange {
                    field: "providerRules.evanone.config.access.apiKey".into(),
                    before: mask(prev_key),
                    after: mask(&ctx.key),
                });
            }
            if prev_models != models.len() {
                changes.push(FieldChange {
                    field: "providerRules.evanone.config.modelOrder".into(),
                    before: format!("{prev_models} 个"),
                    after: format!("{} 个", models.len()),
                });
            }
            *slot = rule;
        }
        None => {
            rules.push(rule);
            changes.push(FieldChange {
                field: "providerRules.evanone".into(),
                before: "（不存在）".into(),
                after: format!(
                    "新增：baseUrl = {}，apiKey = {}，模型 {} 个",
                    ctx.base_openai,
                    mask(&ctx.key),
                    models.len()
                ),
            });
        }
    }

    let content = serde_json::to_string_pretty(&root).unwrap_or_default() + "\n";
    let unchanged = existed && content == old;
    if unchanged {
        changes.clear();
    }
    let action = if unchanged { "unchanged" } else if existed { "modify" } else { "create" };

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
                note: Some("只替换 providerRules 中 providerId=evanone 的规则，不写 providerOrder / defaultModelSelection".into()),
            }],
            warnings,
            hint: Some(HINT.into()),
        },
        writes: if unchanged { vec![] } else { vec![WriteJob::File { path, content }] },
    }
}
