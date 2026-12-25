use super::{AdapterOutput, Ctx, WriteJob};
use crate::fsutil::{mask, read_opt, strip_jsonc};
use crate::model::{FieldChange, FilePlan, TargetPlan};
use serde_json::{json, Value};
use std::path::Path;

pub const ID: &str = "iflow";
pub const NAME: &str = "iFlow CLI";
pub const DESC: &str = "写入 ~/.iflow/settings.json 的 selectedAuthType（openai-compatible）、apiKey、baseUrl 与 modelName";
pub const HINT: &str = "iFlow CLI 在启动时读取配置：若 iFlow 正在运行请先退出重开，再直接执行 iflow 即可使用。";

pub fn build(home: &Path, ctx: &Ctx) -> AdapterOutput {
    let path = home.join(".iflow").join("settings.json");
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
                    ID,
                    NAME,
                    format!("{} 不是合法的 JSON 对象，已跳过以免破坏原有 iFlow 配置。", path.display()),
                )
            }
        }
    };

    let mut warnings: Vec<String> = Vec::new();
    if had_comments && existed {
        warnings.push(format!("{} 含注释：写回为标准 JSON，注释会丢失（原文件已备份，可回滚）。", path.display()));
    }
    warnings.push("OpenAI 兼容自定义接口模式下，iFlow 官方内置的 WebSearch / WebFetch 增强服务不可用（其余编程 Agent 功能正常）。".into());

    let obj = root.as_object_mut().unwrap();
    let mut changes: Vec<FieldChange> = Vec::new();

    let prev_auth = obj.get("selectedAuthType").and_then(|v| v.as_str()).unwrap_or("").to_string();
    if prev_auth != "openai-compatible" {
        changes.push(FieldChange {
            field: "selectedAuthType".into(),
            before: if prev_auth.is_empty() { "（未设置）".into() } else { prev_auth },
            after: "openai-compatible".into(),
        });
    }
    obj.insert("selectedAuthType".into(), json!("openai-compatible"));

    let prev_key = obj.get("apiKey").and_then(|v| v.as_str()).unwrap_or("").to_string();
    if prev_key != ctx.key {
        changes.push(FieldChange { field: "apiKey".into(), before: mask(&prev_key), after: mask(&ctx.key) });
    }
    obj.insert("apiKey".into(), json!(ctx.key));

    let prev_base = obj.get("baseUrl").and_then(|v| v.as_str()).unwrap_or("").to_string();
    if prev_base != ctx.base_openai {
        changes.push(FieldChange {
            field: "baseUrl".into(),
            before: if prev_base.is_empty() { "（未设置）".into() } else { prev_base },
            after: ctx.base_openai.clone(),
        });
    }
    obj.insert("baseUrl".into(), json!(ctx.base_openai));

    if let Some(first) = ctx.models_enabled.iter().find(|m| !m.trim().is_empty()) {
        let prev_model = obj.get("modelName").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if prev_model != *first {
            changes.push(FieldChange {
                field: "modelName".into(),
                before: if prev_model.is_empty() { "（未设置）".into() } else { prev_model },
                after: first.clone(),
            });
        }
        obj.insert("modelName".into(), json!(first));
    } else {
        warnings.push("还没有启用任何模型：modelName 暂未设置，请先在「模型列表」启用模型再导入。".into());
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
                note: Some("只更新认证方式、apiKey、baseUrl、modelName 四个字段，其余 settings 保留".into()),
            }],
            warnings,
            hint: Some(HINT.into()),
        },
        writes,
    }
}
