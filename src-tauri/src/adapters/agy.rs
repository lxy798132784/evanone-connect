use super::{AdapterOutput, Ctx, WriteJob};
use crate::fsutil::{json_set_str, mask, read_opt};
use crate::model::{FieldChange, FilePlan, TargetPlan};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const ID: &str = "agy";
pub const NAME: &str = "Antigravity";
pub const DESC: &str = "写入 ~/.gemini/config/config.json 的 Enterprise Gateway（gateway 与 models）";
pub const HINT: &str = "重启 Antigravity / CLI 后生效；会启用第三方网关模式，可用备份一键回滚。";

fn config_path(home: &Path) -> PathBuf {
    std::env::var_os("AGY_CONFIG_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".gemini").join("config").join("config.json"))
}

/// agy 会自行拼接 /v1/chat/completions，地址末尾不能带版本段
fn gateway_url(base: &str) -> String {
    let mut url = base.trim().trim_end_matches('/').to_string();
    for suffix in ["/v1beta", "/v1"] {
        if let Some(stripped) = url.strip_suffix(suffix) {
            url = stripped.trim_end_matches('/').to_string();
            break;
        }
    }
    url
}

pub fn build(home: &Path, ctx: &Ctx) -> AdapterOutput {
    let path = config_path(home);
    let existed = path.exists();
    let old = read_opt(&path).unwrap_or_default();
    let mut root: Value = if old.trim().is_empty() {
        json!({})
    } else {
        match serde_json::from_str::<Value>(&old) {
            Ok(v @ Value::Object(_)) => v,
            _ => {
                return AdapterOutput::err(
                    ID,
                    NAME,
                    format!("{} 不是合法的 JSON 对象，已跳过以免破坏原有配置。", path.display()),
                )
            }
        }
    };

    let mut warnings: Vec<String> = vec![
        "Antigravity 启用 Enterprise Gateway 后会走 evanone 中转，官方登录的会话需回滚或关闭网关才能恢复。".into(),
    ];
    let models = ctx.models_enabled.clone();
    if models.is_empty() {
        warnings.push("还没有启用任何模型：只写 gateway，模型列表由 agy 向 /v1/models 自动发现。".into());
    }

    let mut changes: Vec<FieldChange> = Vec::new();
    let obj = root.as_object_mut().unwrap();

    let gw_slot = obj.entry("gateway").or_insert_with(|| json!({}));
    let Some(gw) = gw_slot.as_object_mut() else {
        return AdapterOutput::err(ID, NAME, "config.json 里的 gateway 不是对象，已跳过。");
    };
    let url = gateway_url(&ctx.base_openai);
    if gw.get("enabled").and_then(|v| v.as_bool()) != Some(true) {
        changes.push(FieldChange {
            field: "gateway.enabled".into(),
            before: gw.get("enabled").map(|v| v.to_string()).unwrap_or_else(|| "（未设置）".into()),
            after: "true".into(),
        });
    }
    gw.insert("enabled".into(), json!(true));
    json_set_str(gw, "url", "gateway.url", &url, false, &mut changes);
    json_set_str(gw, "wireProtocol", "gateway.wireProtocol", "openai", false, &mut changes);
    let prev_key = gw.get("apiKey").and_then(|v| v.as_str()).unwrap_or("").to_string();
    if prev_key != ctx.key {
        changes.push(FieldChange {
            field: "gateway.apiKey".into(),
            before: mask(&prev_key),
            after: mask(&ctx.key),
        });
    }
    gw.insert("apiKey".into(), json!(ctx.key));

    // models 块：列出启用模型；未启用任何模型时不动原有 models
    if !models.is_empty() {
        let list: Vec<Value> = models
            .iter()
            .map(|m| json!({ "modelId": m, "displayName": m }))
            .collect();
        let want = json!({ "defaultModelId": models[0], "list": list });
        if obj.get("models") != Some(&want) {
            let prev_n = obj
                .get("models")
                .and_then(|v| v.get("list"))
                .and_then(|v| v.as_array())
                .map(|a| a.len())
                .unwrap_or(0);
            changes.push(FieldChange {
                field: "models".into(),
                before: format!("{prev_n} 个模型"),
                after: format!("{} 个模型（默认 {}）", models.len(), models[0]),
            });
            obj.insert("models".into(), want);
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
                note: Some("只改 gateway 与 models，其余顶层字段保留".into()),
            }],
            warnings,
            hint: Some(HINT.into()),
        },
        writes: if unchanged { vec![] } else { vec![WriteJob::File { path, content }] },
    }
}
