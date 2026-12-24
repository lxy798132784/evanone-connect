//! WorkBuddy / CodeBuddy 共用的 `models.json` 写入逻辑。
//!
//! 两种落盘形态都兼容：
//! - 顶层数组（本机 WorkBuddy 实测：`[{ id, name, vendor, url, apiKey, supportsToolCall, ... }]`）
//! - 顶层对象（cc-switch 的格式：`{ "models": [...], "availableModels": [...] }`）
//!
//! 一个模型一条，条目自带 url / apiKey；`ccSwitchProviderId` 标记归属，只动自己的条目。

use super::{AdapterOutput, Ctx, WriteJob, SLUG};
use crate::fsutil::read_opt;
use crate::model::{FieldChange, FilePlan, TargetPlan};
use serde_json::{json, Map, Value};
use std::path::Path;

pub struct Spec {
    pub id: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
    pub hint: &'static str,
}

fn make_entry(m: &str, ctx: &Ctx, url: &str, with_caps: bool) -> Value {
    let mut o = Map::new();
    o.insert("id".into(), json!(m));
    o.insert("name".into(), json!(m));
    o.insert("vendor".into(), json!(ctx.provider_name));
    o.insert("url".into(), json!(url));
    o.insert("apiKey".into(), json!(ctx.key));
    if with_caps {
        // 与 WorkBuddy 自己写出的条目保持同构（能力标记取常见默认值）
        o.insert("supportsToolCall".into(), json!(true));
        o.insert("supportsImages".into(), json!(true));
        o.insert("supportsReasoning".into(), json!(true));
        o.insert("useCustomProtocol".into(), json!(false));
    }
    o.insert("ccSwitchProviderId".into(), json!(SLUG));
    Value::Object(o)
}

pub fn build(spec: &Spec, path: &Path, ctx: &Ctx) -> AdapterOutput {
    let err = |msg: String| AdapterOutput::err(spec.id, spec.name, msg);
    let existed = path.exists();
    let old = read_opt(path).unwrap_or_default();

    let mut root: Value = if old.trim().is_empty() {
        json!({ "models": [], "availableModels": [] })
    } else {
        match serde_json::from_str::<Value>(&old) {
            Ok(v @ Value::Object(_)) | Ok(v @ Value::Array(_)) => v,
            _ => {
                return err(format!(
                    "{} 不是合法的 JSON，已跳过以免破坏你原有的模型配置。",
                    path.display()
                ))
            }
        }
    };

    let models = ctx.models_enabled.clone();
    let mut warnings: Vec<String> = Vec::new();
    if models.is_empty() {
        warnings.push("还没有启用任何模型：先在「模型列表」里启用模型，再导入。".into());
        return AdapterOutput {
            plan: TargetPlan {
                id: spec.id.into(),
                name: spec.name.into(),
                ok: true,
                error: None,
                files: vec![FilePlan {
                    path: path.display().to_string(),
                    action: "unchanged".into(),
                    changes: vec![],
                    note: None,
                }],
                warnings,
                hint: Some(spec.hint.into()),
            },
            writes: vec![],
        };
    }

    let is_array = root.is_array();
    let with_caps = spec.id == "workbuddy";
    // WorkBuddy 实测：条目 url 写到 /v1（不拼 chat/completions）；
    // CodeBuddy 按 cc-switch 的样例写完整 chat/completions 地址。
    let url = if with_caps {
        ctx.base_openai.clone()
    } else {
        format!("{}/chat/completions", ctx.base_openai.trim_end_matches('/'))
    };

    let old_entries: Vec<Value> = match &root {
        Value::Array(a) => a.clone(),
        Value::Object(o) => o.get("models").and_then(|v| v.as_array()).cloned().unwrap_or_default(),
        _ => vec![],
    };
    let mut removed_ours = 0usize;
    let mut kept: Vec<Value> = Vec::new();
    for e in old_entries {
        if e.get("ccSwitchProviderId").and_then(|v| v.as_str()) == Some(SLUG) {
            removed_ours += 1;
        } else {
            kept.push(e);
        }
    }
    let kept_before = kept.len();
    for m in &models {
        kept.push(make_entry(m, ctx, &url, with_caps));
    }

    // availableModels 非空时是白名单（仅对象形态有）：新模型要补进去，否则在 /model 菜单里看不到
    let mut avail_added: Vec<String> = Vec::new();
    if is_array {
        root = Value::Array(kept);
    } else {
        let obj = root.as_object_mut().unwrap();
        obj.insert("models".into(), Value::Array(kept));
        if let Some(avail) = obj.get_mut("availableModels").and_then(|v| v.as_array_mut()) {
            if !avail.is_empty() {
                for m in &models {
                    if !avail.iter().any(|x| x.as_str() == Some(m.as_str())) {
                        avail.push(json!(m));
                        avail_added.push(m.clone());
                    }
                }
            }
        }
    }

    let content = serde_json::to_string_pretty(&root).unwrap_or_default() + "\n";
    let unchanged = existed && content == old;

    let mut changes: Vec<FieldChange> = Vec::new();
    if !unchanged {
        changes.push(FieldChange {
            field: "models".into(),
            before: format!("{kept_before} 条自有之外 + {removed_ours} 条自有"),
            after: format!("自有 {} 条 → 写入 {} 条：{}", models.len(), models.len(), models.join("、")),
        });
        if !avail_added.is_empty() {
            changes.push(FieldChange {
                field: "availableModels".into(),
                before: format!("不含 {}", avail_added.join("、")),
                after: format!("追加 {}", avail_added.join("、")),
            });
        }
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
            id: spec.id.into(),
            name: spec.name.into(),
            ok: true,
            error: None,
            files: vec![FilePlan {
                path: path.display().to_string(),
                action: action.into(),
                changes,
                note: Some(format!(
                    "每个启用模型写一条（url = {url}），只动 ccSwitchProviderId = {SLUG} 的条目"
                )),
            }],
            warnings,
            hint: Some(spec.hint.into()),
        },
        writes: if unchanged {
            vec![]
        } else {
            vec![WriteJob::File { path: path.to_path_buf(), content }]
        },
    }
}
