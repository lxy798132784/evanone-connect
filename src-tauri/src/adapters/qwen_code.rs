use super::{AdapterOutput, Ctx, WriteJob};
use crate::fsutil::{mask, read_opt, strip_jsonc};
use crate::model::{FieldChange, FilePlan, TargetPlan};
use serde_json::{json, Value};
use std::path::Path;

pub const ID: &str = "qwen_code";
pub const NAME: &str = "Qwen Code CLI";
pub const DESC: &str = "写入 ~/.qwen/settings.json 的 modelProviders.openai（裸数组）与 env，并选中 OpenAI 认证与首个模型";
pub const HINT: &str = "重开终端执行 qwen 即可直接使用；也可在会话中用 /model 切换刚写入的其他模型。";

const KEY_ENV: &str = "EVANONE_CONNECT_API_KEY";

pub fn build(home: &Path, ctx: &Ctx) -> AdapterOutput {
    let path = home.join(".qwen").join("settings.json");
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
                    format!("{} 不是合法的 JSON/JSONC 对象，已跳过以免破坏原有 Qwen Code 配置。", path.display()),
                )
            }
        }
    };

    let models: Vec<String> = ctx
        .models_enabled
        .iter()
        .filter(|m| !m.trim().is_empty())
        .fold(Vec::new(), |mut acc, m| {
            if !acc.contains(m) {
                acc.push(m.clone());
            }
            acc
        });

    let mut warnings: Vec<String> = Vec::new();
    if had_comments && existed {
        warnings.push(format!("{} 含注释：写回为标准 JSON，注释会丢失（原文件已备份，可回滚）。", path.display()));
    }
    if models.is_empty() {
        warnings.push("还没有启用任何模型：已写入 Key 与接口地址，但 model.name 暂为空，请先在「模型列表」启用模型再导入。".into());
    }

    // 官方当前 schema：modelProviders.<protocol> 为裸 ModelConfig[] 数组（旧 {protocol, models} 包装已废弃）
    let our_entries: Vec<Value> = models
        .iter()
        .map(|m| {
            json!({
                "id": m,
                "name": m,
                "baseUrl": ctx.base_openai,
                "envKey": KEY_ENV,
                "wireApi": "chat-completions"
            })
        })
        .collect();

    let obj = root.as_object_mut().unwrap();
    let mp = obj.entry("modelProviders").or_insert_with(|| json!({}));
    let Some(mp_obj) = mp.as_object_mut() else {
        return AdapterOutput::err(ID, NAME, "settings.json 的 modelProviders 不是对象，已跳过。");
    };
    let prev_openai = mp_obj.get("openai").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    // 只替换由本工具写入（envKey == KEY_ENV）的条目，保留用户其它 OpenAI 兼容供应商模型
    let mut merged_openai: Vec<Value> = prev_openai
        .iter()
        .filter(|it| it.get("envKey").and_then(|v| v.as_str()) != Some(KEY_ENV))
        .cloned()
        .collect();
    let kept_other_count = merged_openai.len();
    merged_openai.extend(our_entries.clone());
    mp_obj.insert("openai".into(), Value::Array(merged_openai));

    let env_slot = obj.entry("env").or_insert_with(|| json!({}));
    let Some(env_obj) = env_slot.as_object_mut() else {
        return AdapterOutput::err(ID, NAME, "settings.json 的 env 不是对象，已跳过。");
    };
    let prev_key = env_obj.get(KEY_ENV).and_then(|v| v.as_str()).unwrap_or("").to_string();
    env_obj.insert(KEY_ENV.into(), json!(ctx.key));

    let sec = obj.entry("security").or_insert_with(|| json!({}));
    let Some(sec_obj) = sec.as_object_mut() else {
        return AdapterOutput::err(ID, NAME, "settings.json 的 security 不是对象，已跳过。");
    };
    let auth_slot = sec_obj.entry("auth").or_insert_with(|| json!({}));
    let Some(auth_obj) = auth_slot.as_object_mut() else {
        return AdapterOutput::err(ID, NAME, "settings.json 的 security.auth 不是对象，已跳过。");
    };
    auth_obj.insert("selectedType".into(), json!("openai"));

    let mut changes: Vec<FieldChange> = Vec::new();
    if prev_key != ctx.key {
        changes.push(FieldChange {
            field: format!("env.{KEY_ENV}"),
            before: mask(&prev_key),
            after: mask(&ctx.key),
        });
    }
    changes.push(FieldChange {
        field: "modelProviders.openai".into(),
        before: format!("{} 个原有条目（保留其中非本工具条目 {kept_other_count} 个）", prev_openai.len()),
        after: format!("写入 {} 个模型（baseUrl = {}）", models.len(), ctx.base_openai),
    });

    if let Some(first) = models.first() {
        let model_slot = obj.entry("model").or_insert_with(|| json!({}));
        if let Some(model_obj) = model_slot.as_object_mut() {
            let prev_name = model_obj.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if prev_name != *first {
                changes.push(FieldChange {
                    field: "model.name".into(),
                    before: if prev_name.is_empty() { "（未设置）".into() } else { prev_name },
                    after: first.clone(),
                });
            }
            model_obj.insert("name".into(), json!(first));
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
                note: Some("只更新 modelProviders.openai 中本工具的条目、env 对应变量、security.auth.selectedType 与 model.name，其余供应商与设置保留".into()),
            }],
            warnings,
            hint: Some(HINT.into()),
        },
        writes,
    }
}
