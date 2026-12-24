use super::{AdapterOutput, Ctx, WriteJob, SLUG};
use crate::fsutil::{mask, read_opt};
use crate::model::{FieldChange, FilePlan, TargetPlan};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const ID: &str = "copilot_cli";
pub const NAME: &str = "GitHub Copilot CLI";
pub const DESC: &str = "写入 ~/.copilot/providers.json 的 providers / models（BYOK 自带模型）";
pub const HINT: &str = "重启 Copilot CLI 后用 /model 选择 evanone/<模型名>。";

fn config_path(home: &Path) -> PathBuf {
    if let Some(p) = std::env::var_os("COPILOT_PROVIDERS_CONFIG").filter(|v| !v.is_empty()) {
        return PathBuf::from(p);
    }
    let dir = std::env::var_os("COPILOT_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".copilot"));
    dir.join("providers.json")
}

pub fn build(home: &Path, ctx: &Ctx) -> AdapterOutput {
    let path = config_path(home);
    let existed = path.exists();
    let old = read_opt(&path).unwrap_or_default();
    let mut root: Value = if old.trim().is_empty() {
        json!({ "providers": [], "models": [] })
    } else {
        match serde_json::from_str::<Value>(&old) {
            Ok(v @ Value::Object(_)) => v,
            _ => {
                return AdapterOutput::err(
                    ID,
                    NAME,
                    format!("{} 不是合法的严格 JSON 对象（Copilot 不认注释），已跳过。", path.display()),
                )
            }
        }
    };

    let mut warnings: Vec<String> = Vec::new();
    for var in ["COPILOT_PROVIDER_BASE_URL", "COPILOT_PROVIDER_TYPE", "COPILOT_PROVIDER_API_KEY"] {
        if std::env::var(var).map(|v| !v.is_empty()).unwrap_or(false) {
            warnings.push(format!("检测到环境变量 {var}：Copilot 会优先用它而不是 providers.json。"));
        }
    }
    let models = ctx.models_enabled.clone();
    if models.is_empty() {
        warnings.push("还没有启用任何模型：供应商会写入，但 models 列表为空。".into());
    }

    let obj = root.as_object_mut().unwrap();
    let mut changes: Vec<FieldChange> = Vec::new();
    {
        let providers = obj.entry("providers").or_insert_with(|| json!([])).as_array_mut();
        let Some(providers) = providers else {
            return AdapterOutput::err(ID, NAME, "providers.json 里的 providers 不是数组，已跳过。");
        };
        let provider_val = json!({
            "name": SLUG,
            "type": "openai",
            "wireApi": "completions",
            "baseUrl": ctx.base_openai,
            "apiKey": ctx.key
        });
        match providers.iter_mut().find(|p| p.get("name").and_then(|v| v.as_str()) == Some(SLUG)) {
            Some(slot) => {
                let prev_key = slot.get("apiKey").and_then(|v| v.as_str()).unwrap_or("");
                if prev_key != ctx.key {
                    changes.push(FieldChange {
                        field: "providers.evanone.apiKey".into(),
                        before: mask(prev_key),
                        after: mask(&ctx.key),
                    });
                }
                let prev_base = slot.get("baseUrl").and_then(|v| v.as_str()).unwrap_or("");
                if prev_base != ctx.base_openai {
                    changes.push(FieldChange {
                        field: "providers.evanone.baseUrl".into(),
                        before: if prev_base.is_empty() { "（未设置）".into() } else { prev_base.to_string() },
                        after: ctx.base_openai.clone(),
                    });
                }
                *slot = provider_val;
            }
            None => {
                providers.push(provider_val);
                changes.push(FieldChange {
                    field: "providers.evanone".into(),
                    before: "（不存在）".into(),
                    after: format!("新增：type = openai，baseUrl = {}，apiKey = {}", ctx.base_openai, mask(&ctx.key)),
                });
            }
        }
    }

    let models_arr = obj.entry("models").or_insert_with(|| json!([])).as_array_mut();
    let Some(models_arr) = models_arr else {
        return AdapterOutput::err(ID, NAME, "providers.json 里的 models 不是数组，已跳过。");
    };
    let prev_n = models_arr
        .iter()
        .filter(|m| m.get("provider").and_then(|v| v.as_str()) == Some(SLUG))
        .count();
    models_arr.retain(|m| m.get("provider").and_then(|v| v.as_str()) != Some(SLUG));
    for m in &models {
        models_arr.push(json!({ "id": m, "name": m, "provider": SLUG }));
    }
    if prev_n != models.len() {
        changes.push(FieldChange {
            field: "models (provider=evanone)".into(),
            before: format!("{prev_n} 个"),
            after: format!("{} 个", models.len()),
        });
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
                note: Some("只替换 providers 中 name=evanone 与 models 中 provider=evanone 的条目，其余保留".into()),
            }],
            warnings,
            hint: Some(HINT.into()),
        },
        writes: if unchanged { vec![] } else { vec![WriteJob::File { path, content }] },
    }
}
