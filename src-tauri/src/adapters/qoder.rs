use super::{AdapterOutput, Ctx, WriteJob, SLUG};
use crate::fsutil::{mask, read_opt, strip_jsonc};
use crate::model::{FieldChange, FilePlan, TargetPlan};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const ID: &str = "qoder";
pub const NAME: &str = "Qoder";
pub const DESC: &str = "写入 Qoder CLI 的 settings.json（国际版 ~/.qoder 与国内版 ~/.qoder-cn）的 providers.evanone";
pub const HINT: &str = "重启 Qoder CLI 后用 /model 选择 evanone/<模型名>。";

/// 返回所有需要写入的 settings.json：环境变量优先，否则取本机已存在的版本（可能两版都装了）
fn settings_paths(home: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for (var, dir) in [
        ("QODER_CONFIG_DIR", ".qoder"),
        ("QODERCN_CONFIG_DIR", ".qoder-cn"),
    ] {
        if let Some(p) = std::env::var_os(var).filter(|v| !v.is_empty()) {
            let path = PathBuf::from(p).join("settings.json");
            if !out.contains(&path) {
                out.push(path);
            }
        } else {
            let path = home.join(dir).join("settings.json");
            if path.exists() && !out.contains(&path) {
                out.push(path);
            }
        }
    }
    if out.is_empty() {
        out.push(home.join(".qoder").join("settings.json"));
    }
    out
}

/// 单个版本（国际版 / 国内版 / IDE 桌面版）只写它自己读取的 settings.json
pub fn build_single(home: &Path, ctx: &Ctx, id: &str, name: &str, env_var: &str, dir_name: &str, hint: &str) -> AdapterOutput {
    let path = match std::env::var_os(env_var).filter(|v| !v.is_empty()) {
        Some(p) => PathBuf::from(p).join("settings.json"),
        None => home.join(dir_name).join("settings.json"),
    };
    build_with_paths(home, ctx, id, name, vec![path], hint)
}

pub fn build(home: &Path, ctx: &Ctx) -> AdapterOutput {
    build_with_paths(home, ctx, ID, NAME, settings_paths(home), HINT)
}

fn build_with_paths(_home: &Path, ctx: &Ctx, out_id: &str, out_name: &str, paths: Vec<PathBuf>, hint: &str) -> AdapterOutput {
    let mut files: Vec<FilePlan> = Vec::new();
    let mut writes: Vec<WriteJob> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();

    let models: Vec<String> = {
        let mut seen = Vec::new();
        for m in &ctx.models_enabled {
            if !seen.contains(m) {
                seen.push(m.clone());
            }
        }
        seen
    };
    if models.is_empty() {
        warnings.push("还没有启用任何模型：供应商会写入，但 Qoder 里暂时看不到可选模型。".into());
    }
    let model_entries: Vec<Value> = models
        .iter()
        .map(|m| {
            json!({
                "model": m,
                "displayName": m,
                "contextWindow": 128000,
                "maxOutputTokens": 8192,
                "capabilities": { "tools": true, "vision": false, "thinking": { "modes": [] } }
            })
        })
        .collect();
    let mut provider = json!({
        "displayName": ctx.provider_name,
        "type": "openai-compatible",
        "protocol": "openai",
        "authType": "bearer",
        "baseUrl": ctx.base_openai,
        "apiKey": ctx.key,
        "models": model_entries
    });
    if let Some(first) = models.first() {
        provider["model"] = json!(first);
    }

    for path in paths {
        let existed = path.exists();
        let raw = read_opt(&path).unwrap_or_default();
        let had_comments = raw.contains("//") || raw.contains("/*");
        let text = if had_comments { strip_jsonc(&raw) } else { raw.clone() };
        let mut root: Value = if text.trim().is_empty() {
            json!({})
        } else {
            match serde_json::from_str::<Value>(&text) {
                Ok(v @ Value::Object(_)) => v,
                _ => {
                    return AdapterOutput::err(
                        out_id,
                        out_name,
                        format!("{} 解析失败（不是合法的 JSON/JSONC），已跳过以免破坏原有配置。", path.display()),
                    )
                }
            }
        };
        if had_comments && existed {
            warnings.push(format!(
                "{} 含注释：写回为标准 JSON，注释会丢失（原文件已备份，可回滚）。",
                path.display()
            ));
        }

        let obj = root.as_object_mut().unwrap();
        let providers_slot = obj.entry("providers").or_insert_with(|| json!({}));
        let Some(providers) = providers_slot.as_object_mut() else {
            return AdapterOutput::err(out_id, out_name, "settings.json 里的 providers 不是对象，已跳过。");
        };
        let prev = providers.get(SLUG).cloned();
        let mut changes: Vec<FieldChange> = Vec::new();
        match &prev {
            None => changes.push(FieldChange {
                field: format!("providers.{SLUG}"),
                before: "（不存在）".into(),
                after: format!("新增：baseUrl = {}，apiKey = {}，模型 {} 个", ctx.base_openai, mask(&ctx.key), models.len()),
            }),
            Some(p) => {
                let prev_key = p.get("apiKey").and_then(|v| v.as_str()).unwrap_or("");
                if prev_key != ctx.key {
                    changes.push(FieldChange {
                        field: format!("providers.{SLUG}.apiKey"),
                        before: mask(prev_key),
                        after: mask(&ctx.key),
                    });
                }
                let prev_base = p.get("baseUrl").and_then(|v| v.as_str()).unwrap_or("");
                if prev_base != ctx.base_openai {
                    changes.push(FieldChange {
                        field: format!("providers.{SLUG}.baseUrl"),
                        before: if prev_base.is_empty() { "（未设置）".into() } else { prev_base.to_string() },
                        after: ctx.base_openai.clone(),
                    });
                }
                let prev_n = p.get("models").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
                if prev_n != models.len() {
                    changes.push(FieldChange {
                        field: format!("providers.{SLUG}.models"),
                        before: format!("{prev_n} 个"),
                        after: format!("{} 个", models.len()),
                    });
                }
            }
        }
        providers.insert(SLUG.to_string(), provider.clone());

        // 仅在未设默认模型（或默认已指向我们）时设置，避免覆盖用户已选的其他供应商
        if let Some(first) = models.first() {
            let want = format!("{SLUG}/{first}");
            let cur = obj
                .get("model")
                .and_then(|v| v.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if cur.is_empty() || cur.starts_with(&format!("{SLUG}/")) {
                if cur != want {
                    changes.push(FieldChange {
                        field: "model.name".into(),
                        before: if cur.is_empty() { "（未设置）".into() } else { cur.to_string() },
                        after: want.clone(),
                    });
                    let model_obj = obj.entry("model").or_insert_with(|| json!({}));
                    if let Some(m) = model_obj.as_object_mut() {
                        m.insert("name".into(), json!(want));
                    }
                }
            }
        }

        let content = serde_json::to_string_pretty(&root).unwrap_or_default() + "\n";
        let unchanged = existed && content == raw && prev.is_some();
        if unchanged {
            changes.clear();
        } else {
            writes.push(WriteJob::File { path: path.clone(), content });
        }
        files.push(FilePlan {
            path: path.display().to_string(),
            action: if unchanged { "unchanged" } else if existed { "modify" } else { "create" }.into(),
            changes,
            note: Some("只改 providers.evanone 与（未另设默认时的）model.name，其余字段保留".into()),
        });
    }

    AdapterOutput {
        plan: TargetPlan {
            id: out_id.to_string(),
            name: out_name.to_string(),
            ok: true,
            error: None,
            files,
            warnings,
            hint: Some(hint.to_string()),
        },
        writes,
    }
}
