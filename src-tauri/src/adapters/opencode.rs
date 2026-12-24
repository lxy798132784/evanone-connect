use super::{AdapterOutput, Ctx, WriteJob, SLUG};
use crate::fsutil::{mask, read_opt, strip_jsonc};
use crate::model::{FieldChange, FilePlan, TargetPlan};
use serde_json::{json, Map, Value};
use std::path::Path;

pub const ID: &str = "opencode";
pub const NAME: &str = "OpenCode";
pub const DESC: &str = "在 ~/.config/opencode/opencode.json 注册 evanone 供应商并设为默认模型";
pub const HINT: &str = "OpenCode 会自动热加载配置；新开会话后在 /models 里选择 evanone 的模型即可。";

/// 尝试运行 `opencode --version` 判断主版本：返回 0 表示未知（按 v2 处理）
fn detect_major() -> u32 {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        if let Ok(out) = std::process::Command::new("opencode")
            .arg("--version")
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            let s = String::from_utf8_lossy(&out.stdout);
            let s = s.trim();
            let first: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(n) = first.parse::<u32>() {
                return n;
            }
        }
    }
    0
}

fn prev_str(prev: &Option<Value>, keys: &[&str], field: &str) -> String {
    let mut cur = prev.as_ref();
    for k in keys {
        cur = cur.and_then(|v| v.get(*k));
    }
    match cur {
        Some(Value::String(s)) => s.clone(),
        _ if field.is_empty() => String::new(),
        _ => String::new(),
    }
}

fn fmt_or_unset(s: &str) -> String {
    if s.is_empty() {
        "（未设置）".into()
    } else {
        s.to_string()
    }
}

pub fn build(home: &Path, ctx: &Ctx) -> AdapterOutput {
    let dir = home.join(".config").join("opencode");
    let json_path = dir.join("opencode.json");
    let jsonc_path = dir.join("opencode.jsonc");

    let mut warnings: Vec<String> = Vec::new();
    let (path, is_jsonc) = if json_path.exists() {
        (json_path, false)
    } else if jsonc_path.exists() {
        warnings.push("检测到 opencode.jsonc：写入后文件里的注释会被丢弃（原文件已备份，可一键回滚）。".into());
        (jsonc_path, true)
    } else {
        (json_path, false)
    };

    let existed = path.exists();
    let old = read_opt(&path).unwrap_or_default();
    let parse_src = if is_jsonc { strip_jsonc(&old) } else { old.clone() };
    let mut root: Value = if old.trim().is_empty() {
        json!({ "$schema": "https://opencode.ai/config.json" })
    } else {
        match serde_json::from_str::<Value>(&parse_src) {
            Ok(v @ Value::Object(_)) => v,
            _ => {
                return AdapterOutput::err(
                    ID,
                    NAME,
                    format!("{} 不是合法的 JSON 对象，已跳过以免破坏你原有的配置。", path.display()),
                )
            }
        }
    };

    let major = detect_major();
    let v2 = major == 0 || major >= 2;

    let models: Vec<String> = ctx.models_enabled.clone();
    if models.is_empty() {
        warnings.push("当前没有可用的模型（还没获取模型列表，或全部被停用）：供应商会写入，但 OpenCode 里暂时看不到可选模型。".into());
    }

    let base = ctx.opencode_base();
    let auth_field = if ctx.opencode_auth == "authToken" { "authToken" } else { "apiKey" };

    let obj = root.as_object_mut().unwrap();
    let map_key = if v2 { "providers" } else { "provider" };
    let prev_entry: Option<Value> = obj.get(map_key).and_then(|v| v.get(SLUG)).cloned();
    let prev_base = prev_str(&prev_entry, &["settings", "baseURL"], "");
    let prev_base = if prev_base.is_empty() { prev_str(&prev_entry, &["options", "baseURL"], "") } else { prev_base };
    let prev_key = prev_str(&prev_entry, &["settings", auth_field], "");
    let prev_key = if prev_key.is_empty() { prev_str(&prev_entry, &["options", auth_field], "") } else { prev_key };
    let prev_models: Vec<String> = prev_entry
        .as_ref()
        .and_then(|p| p.get("models"))
        .and_then(|m| m.as_object())
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default();
    let prev_model = obj.get("model").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let new_model = models.first().map(|m| format!("{SLUG}/{m}")).unwrap_or_default();

    let mut changes: Vec<FieldChange> = Vec::new();

    if v2 {
        let slot = obj.entry(map_key.to_string()).or_insert_with(|| json!({}));
        if !slot.is_object() {
            return AdapterOutput::err(ID, NAME, "opencode.json 里的 providers 字段不是对象，已跳过。");
        }
        let pmap = slot.as_object_mut().unwrap();
        let mut entry = Map::new();
        entry.insert("name".into(), json!(ctx.provider_name));
        entry.insert("package".into(), json!("@opencode/ai/providers/anthropic-compatible"));
        let mut settings = Map::new();
        settings.insert("baseURL".into(), json!(base));
        settings.insert(auth_field.into(), json!(ctx.key));
        entry.insert("settings".into(), Value::Object(settings));
        let mut mmap = Map::new();
        for m in &models {
            mmap.insert(m.clone(), json!({ "name": m }));
        }
        entry.insert("models".into(), Value::Object(mmap));
        pmap.insert(SLUG.to_string(), Value::Object(entry));
    } else {
        let slot = obj.entry(map_key.to_string()).or_insert_with(|| json!({}));
        if !slot.is_object() {
            return AdapterOutput::err(ID, NAME, "opencode.json 里的 provider 字段不是对象，已跳过。");
        }
        let pmap = slot.as_object_mut().unwrap();
        let mut entry = Map::new();
        entry.insert("name".into(), json!(ctx.provider_name));
        entry.insert("npm".into(), json!("@ai-sdk/anthropic"));
        let mut options = Map::new();
        options.insert("baseURL".into(), json!(base));
        options.insert(auth_field.into(), json!(ctx.key));
        entry.insert("options".into(), Value::Object(options));
        let mut mmap = Map::new();
        for m in &models {
            mmap.insert(m.clone(), json!({ "name": m }));
        }
        entry.insert("models".into(), Value::Object(mmap));
        pmap.insert(SLUG.to_string(), Value::Object(entry));
    }

    if !new_model.is_empty() {
        obj.insert("model".into(), json!(new_model));
    }

    // 变更说明
    let label = format!("{}[{}]", map_key, SLUG);
    if prev_entry.is_none() {
        changes.push(FieldChange {
            field: label.clone(),
            before: "（不存在）".into(),
            after: format!(
                "新增供应商（{}），模型：{}",
                if v2 { "anthropic-compatible" } else { "@ai-sdk/anthropic" },
                if models.is_empty() { "（无）".to_string() } else { models.join("、") }
            ),
        });
    } else {
        changes.push(FieldChange {
            field: label.clone(),
            before: "已存在同 id 供应商".into(),
            after: format!("更新为 {}（保留其它配置）", ctx.provider_name),
        });
    }
    if prev_base != base {
        changes.push(FieldChange {
            field: format!("{label}.settings.baseURL"),
            before: fmt_or_unset(&prev_base),
            after: base.clone(),
        });
    }
    if prev_key != ctx.key {
        changes.push(FieldChange {
            field: format!("{label}.settings.{auth_field}"),
            before: if prev_key.is_empty() { "（未设置）".into() } else { mask(&prev_key) },
            after: mask(&ctx.key),
        });
    }
    if prev_models != models {
        changes.push(FieldChange {
            field: format!("{label}.models"),
            before: if prev_models.is_empty() { "（无）".into() } else { prev_models.join("、") },
            after: if models.is_empty() { "（无）".into() } else { models.join("、") },
        });
    }
    if !new_model.is_empty() && prev_model != new_model {
        changes.push(FieldChange {
            field: "model".into(),
            before: fmt_or_unset(&prev_model),
            after: new_model.clone(),
        });
    }

    let content = serde_json::to_string_pretty(&root).unwrap_or_default() + "\n";
    let unchanged = existed && !is_jsonc && content == old;
    let action = if unchanged {
        "unchanged"
    } else if existed {
        "modify"
    } else {
        "create"
    };

    let plan = TargetPlan {
        id: ID.into(),
        name: NAME.into(),
        ok: true,
        error: None,
        files: vec![FilePlan { path: path.display().to_string(), action: action.into(), changes, note: None }],
        warnings,
        hint: Some(HINT.into()),
    };
    let writes = if unchanged {
        vec![]
    } else {
        vec![WriteJob::File { path, content }]
    };
    AdapterOutput { plan, writes }
}
