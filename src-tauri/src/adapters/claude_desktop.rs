use super::{AdapterOutput, Ctx, WriteJob};
use crate::fsutil::{mask, read_opt};
use crate::model::{FieldChange, FilePlan, TargetPlan};
use serde_json::{json, Value};
use std::path::Path;

pub const ID: &str = "claude_desktop";
pub const NAME: &str = "Claude 桌面版";
pub const DESC: &str = "写入 Claude 桌面版的第三方推理（3p）配置：%LOCALAPPDATA%\\Claude-3p\\configLibrary，并把模型列表设为你在上面启用的模型";
pub const HINT: &str = "完全退出并重新打开 Claude 桌面版后生效（第三方推理模式）。";

fn fmt_or_unset(s: &str) -> String {
    if s.is_empty() {
        "（未设置）".into()
    } else {
        s.to_string()
    }
}

pub fn build(home: &Path, ctx: &Ctx) -> AdapterOutput {
    let root = home.join("AppData").join("Local").join("Claude-3p");
    if !root.is_dir() {
        return AdapterOutput::err(
            ID,
            NAME,
            "未检测到 Claude 桌面版的第三方推理目录（%LOCALAPPDATA%\\Claude-3p）。请先安装并至少启动一次 Claude 桌面版，或取消勾选此项。",
        );
    }

    let cfg_path = root.join("claude_desktop_config.json");
    let lib_dir = root.join("configLibrary");
    let meta_path = lib_dir.join("_meta.json");

    let mut warnings: Vec<String> = Vec::new();
    if ctx.models_enabled.is_empty() {
        warnings.push("还没有启用任何模型：写入后 Claude 桌面版的模型列表会是空的，请先在「模型列表」里启用模型。".into());
    }

    let mut files: Vec<FilePlan> = Vec::new();
    let mut writes: Vec<WriteJob> = Vec::new();

    // ---------- 1) claude_desktop_config.json：确保 deploymentMode = 3p ----------
    {
        let existed = cfg_path.exists();
        let old = read_opt(&cfg_path).unwrap_or_default();
        let mut root_val: Value = if old.trim().is_empty() {
            json!({})
        } else {
            match serde_json::from_str::<Value>(&old) {
                Ok(v @ Value::Object(_)) => v,
                _ => {
                    return AdapterOutput::err(
                        ID,
                        NAME,
                        format!("{} 不是合法的 JSON 对象，已跳过以免破坏你原有的配置。", cfg_path.display()),
                    )
                }
            }
        };
        let obj = root_val.as_object_mut().unwrap();
        let mut changes: Vec<FieldChange> = Vec::new();
        let prev_mode = obj.get("deploymentMode").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if prev_mode != "3p" {
            changes.push(FieldChange {
                field: "deploymentMode".into(),
                before: fmt_or_unset(&prev_mode),
                after: "3p".into(),
            });
            obj.insert("deploymentMode".into(), json!("3p"));
        }
        let content = serde_json::to_string_pretty(&root_val).unwrap_or_default() + "\n";
        let unchanged = existed && content == old;
        files.push(FilePlan {
            path: cfg_path.display().to_string(),
            action: if unchanged { "unchanged" } else if existed { "modify" } else { "create" }.into(),
            changes,
            note: Some("开启第三方推理（3p）模式；其他偏好项保持不变".into()),
        });
        if !unchanged {
            writes.push(WriteJob::File { path: cfg_path.clone(), content });
        }
    }

    // ---------- 2) configLibrary/_meta.json：找到或分配我们自己的条目 ----------
    let meta_existed = meta_path.exists();
    let meta_old = read_opt(&meta_path).unwrap_or_default();
    let mut meta: Value = if meta_old.trim().is_empty() {
        json!({ "appliedId": Value::Null, "entries": [] })
    } else {
        match serde_json::from_str::<Value>(&meta_old) {
            Ok(v @ Value::Object(_)) => v,
            _ => {
                return AdapterOutput::err(
                    ID,
                    NAME,
                    format!("{} 不是合法的 JSON，已跳过以免破坏 Claude 桌面版的配置库索引。", meta_path.display()),
                )
            }
        }
    };
    // 注意：meta 的可变借用放到后面，先只读地取信息
    let existing_id: Option<String> = meta
        .get("entries")
        .and_then(|e| e.as_array())
        .and_then(|arr| {
            arr.iter().find(|e| {
                e.get("name").and_then(|n| n.as_str()) == Some(ctx.provider_name.as_str())
                    && e.get("id").and_then(|n| n.as_str()).map(|s| !s.is_empty()).unwrap_or(false)
            })
        })
        .and_then(|e| e.get("id").and_then(|n| n.as_str()).map(|s| s.to_string()));
    let prev_applied = meta.get("appliedId").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let entry_id = existing_id.clone().unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let is_new_entry = existing_id.is_none();

    // ---------- 3) configLibrary/<entry_id>.json：我们的供应商配置 ----------
    let provider_path = lib_dir.join(format!("{entry_id}.json"));
    let provider_existed = provider_path.exists();
    let provider_old = read_opt(&provider_path).unwrap_or_default();
    let prev_provider: Option<Value> = if provider_existed && !provider_old.trim().is_empty() {
        serde_json::from_str::<Value>(&provider_old).ok().filter(|v| v.is_object())
    } else {
        None
    };

    let models: Vec<Value> = ctx
        .models_enabled
        .iter()
        .map(|m| json!({ "labelOverride": m, "name": m, "supports1m": true }))
        .collect();
    let provider_val = json!({
        "coworkEgressAllowedHosts": ["*"],
        "disableDeploymentModeChooser": true,
        "inferenceGatewayApiKey": ctx.key,
        "inferenceGatewayAuthScheme": "bearer",
        "inferenceGatewayBaseUrl": ctx.base_anthropic,
        "inferenceModels": models,
        "inferenceProvider": "gateway"
    });
    let provider_content = serde_json::to_string_pretty(&provider_val).unwrap_or_default() + "\n";
    let provider_unchanged = provider_existed && provider_content == provider_old;

    let mut p_changes: Vec<FieldChange> = Vec::new();
    let short = format!("configLibrary/{}.json", &entry_id[..8.min(entry_id.len())]);
    if is_new_entry {
        p_changes.push(FieldChange {
            field: format!("{short}"),
            before: "（不存在）".into(),
            after: format!("新增供应商配置（gateway）：{} 个模型", ctx.models_enabled.len()),
        });
    } else {
        let prev_base = prev_provider
            .as_ref()
            .and_then(|p| p.get("inferenceGatewayBaseUrl"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let prev_key = prev_provider
            .as_ref()
            .and_then(|p| p.get("inferenceGatewayApiKey"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let prev_models: Vec<String> = prev_provider
            .as_ref()
            .and_then(|p| p.get("inferenceModels"))
            .and_then(|m| m.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.get("name").and_then(|n| n.as_str()).map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        if prev_base != ctx.base_anthropic {
            p_changes.push(FieldChange {
                field: format!("{short} · inferenceGatewayBaseUrl"),
                before: fmt_or_unset(&prev_base),
                after: ctx.base_anthropic.clone(),
            });
        }
        if prev_key != ctx.key {
            p_changes.push(FieldChange {
                field: format!("{short} · inferenceGatewayApiKey"),
                before: if prev_key.is_empty() { "（未设置）".into() } else { mask(&prev_key) },
                after: mask(&ctx.key),
            });
        }
        if prev_models != ctx.models_enabled {
            p_changes.push(FieldChange {
                field: format!("{short} · inferenceModels"),
                before: if prev_models.is_empty() { "（无）".into() } else { prev_models.join("、") },
                after: if ctx.models_enabled.is_empty() { "（无）".into() } else { ctx.models_enabled.join("、") },
            });
        }
        if p_changes.is_empty() {
            p_changes.push(FieldChange {
                field: format!("{short}"),
                before: "已存在同名配置".into(),
                after: "更新（无字段变化）".into(),
            });
        }
    }
    files.push(FilePlan {
        path: provider_path.display().to_string(),
        action: if provider_unchanged { "unchanged" } else if provider_existed { "modify" } else { "create" }.into(),
        changes: p_changes,
        note: Some(format!(
            "inferenceProvider = gateway，baseUrl = {}，模型 {} 个",
            ctx.base_anthropic,
            ctx.models_enabled.len()
        )),
    });
    if !provider_unchanged {
        writes.push(WriteJob::File { path: provider_path, content: provider_content });
    }

    // ---------- 4) _meta.json：登记条目并设为 applied ----------
    {
        let m = meta.as_object_mut().unwrap();
        let mut m_changes: Vec<FieldChange> = Vec::new();
        if prev_applied != entry_id {
            m_changes.push(FieldChange {
                field: "_meta.json · appliedId".into(),
                before: fmt_or_unset(&prev_applied),
                after: format!("{entry_id}（{}）", ctx.provider_name),
            });
        }
        let entries = m.entry("entries").or_insert_with(|| json!([]));
        if let Some(arr) = entries.as_array_mut() {
            if is_new_entry {
                arr.push(json!({ "id": entry_id, "name": ctx.provider_name }));
                m_changes.push(FieldChange {
                    field: "_meta.json · entries".into(),
                    before: format!("{} 项", arr.len().saturating_sub(1)),
                    after: format!("新增「{}」，共 {} 项", ctx.provider_name, arr.len()),
                });
            }
        } else {
            *entries = json!([{ "id": entry_id, "name": ctx.provider_name }]);
        }
        m.insert("appliedId".into(), json!(entry_id));
        let meta_content = serde_json::to_string_pretty(&meta).unwrap_or_default() + "\n";
        let meta_unchanged = meta_existed && meta_content == meta_old;
        files.push(FilePlan {
            path: meta_path.display().to_string(),
            action: if meta_unchanged { "unchanged" } else if meta_existed { "modify" } else { "create" }.into(),
            changes: m_changes,
            note: None,
        });
        if !meta_unchanged {
            writes.push(WriteJob::File { path: meta_path, content: meta_content });
        }
    }

    AdapterOutput {
        plan: TargetPlan {
            id: ID.into(),
            name: NAME.into(),
            ok: true,
            error: None,
            files,
            warnings,
            hint: Some(HINT.into()),
        },
        writes,
    }
}
