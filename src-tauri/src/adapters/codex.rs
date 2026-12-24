use super::{AdapterOutput, Ctx, WriteJob, SLUG};
use crate::fsutil::{json_set_str, read_opt};
use crate::model::{FieldChange, FilePlan, TargetPlan};
use serde_json::{json, Value};
use std::path::Path;
use toml_edit::{value, DocumentMut, Table};

pub const ID: &str = "codex";
pub const NAME: &str = "Codex";
pub const DESC: &str = "写入 ~/.codex/config.toml 的 [model_providers.evanone] 与 ~/.codex/auth.json（CLI / 桌面版 / Codex++ 共用）";
pub const HINT: &str = "完全退出并重新打开 Codex 后生效。";

fn toml_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// 独立的最小 Codex 配置文本（给 CC Switch 的 settings_config 用）
pub fn provider_toml(ctx: &Ctx) -> String {
    let mut s = format!("model_provider = \"{SLUG}\"\n");
    let m = ctx.codex_model.trim();
    if !m.is_empty() {
        s.push_str(&format!("model = \"{}\"\n", toml_escape(m)));
    }
    s.push('\n');
    s.push_str(&format!("[model_providers.{SLUG}]\n"));
    s.push_str(&format!("name = \"{}\"\n", toml_escape(&ctx.provider_name)));
    s.push_str(&format!("base_url = \"{}\"\n", toml_escape(&ctx.base_openai)));
    s.push_str("wire_api = \"responses\"\nrequires_openai_auth = true\n");
    s
}

fn set_tbl_str(t: &mut Table, key: &str, label: &str, val: &str, changes: &mut Vec<FieldChange>) {
    let prev = t.get(key).and_then(|i| i.as_str()).unwrap_or("").to_string();
    if prev != val {
        changes.push(FieldChange {
            field: label.into(),
            before: if prev.is_empty() { "（未设置）".into() } else { prev },
            after: val.into(),
        });
    }
    t.insert(key, value(val));
}

fn set_tbl_bool(t: &mut Table, key: &str, label: &str, val: bool, changes: &mut Vec<FieldChange>) {
    let prev = t.get(key).and_then(|i| i.as_bool());
    if prev != Some(val) {
        changes.push(FieldChange {
            field: label.into(),
            before: match prev {
                Some(b) => b.to_string(),
                None => "（未设置）".into(),
            },
            after: val.to_string(),
        });
    }
    t.insert(key, value(val));
}

pub fn build(home: &Path, ctx: &Ctx) -> AdapterOutput {
    let dir = home.join(".codex");
    let cfg_path = dir.join("config.toml");
    let auth_path = dir.join("auth.json");

    let mut warnings: Vec<String> = vec![
        "如你同时使用 ChatGPT 官方登录，本次会替换 ~/.codex/auth.json 里的 OPENAI_API_KEY（原文件已备份，可随时回滚）。".into(),
    ];

    // ---------- config.toml ----------
    let existed_cfg = cfg_path.exists();
    let old_cfg = read_opt(&cfg_path).unwrap_or_default();
    let mut doc: DocumentMut = if old_cfg.trim().is_empty() {
        DocumentMut::new()
    } else {
        match old_cfg.parse::<DocumentMut>() {
            Ok(d) => d,
            Err(e) => {
                return AdapterOutput::err(
                    ID,
                    NAME,
                    format!("config.toml 解析失败（{e}），已跳过以免破坏你原有的配置。"),
                )
            }
        }
    };

    let mut cfg_changes: Vec<FieldChange> = Vec::new();

    let prev_provider = doc.get("model_provider").and_then(|i| i.as_str()).unwrap_or("").to_string();
    if prev_provider != SLUG {
        cfg_changes.push(FieldChange {
            field: "model_provider".into(),
            before: if prev_provider.is_empty() { "（未设置）".into() } else { prev_provider },
            after: SLUG.into(),
        });
    }
    doc.insert("model_provider", value(SLUG));

    let model = ctx.codex_model.trim();
    if !model.is_empty() {
        let prev_model = doc.get("model").and_then(|i| i.as_str()).unwrap_or("").to_string();
        if prev_model != model {
            cfg_changes.push(FieldChange {
                field: "model".into(),
                before: if prev_model.is_empty() { "（未设置）".into() } else { prev_model },
                after: model.into(),
            });
        }
        doc.insert("model", value(model));
    }

    if !doc.contains_key("model_providers") {
        doc.insert("model_providers", toml_edit::Item::Table(Table::new()));
    }
    let Some(providers) = doc.get_mut("model_providers").and_then(|i| i.as_table_mut()) else {
        return AdapterOutput::err(ID, NAME, "config.toml 里的 model_providers 不是表，已跳过以免破坏你原有的配置。");
    };

    if let Some(existing) = providers.get_mut(SLUG) {
        let Some(t) = existing.as_table_mut() else {
            return AdapterOutput::err(
                ID,
                NAME,
                format!("config.toml 里的 model_providers.{SLUG} 不是表，已跳过以免破坏你原有的配置。"),
            );
        };
        set_tbl_str(t, "name", &format!("model_providers.{SLUG}.name"), &ctx.provider_name, &mut cfg_changes);
        set_tbl_str(t, "base_url", &format!("model_providers.{SLUG}.base_url"), &ctx.base_openai, &mut cfg_changes);
        set_tbl_str(t, "wire_api", &format!("model_providers.{SLUG}.wire_api"), "responses", &mut cfg_changes);
        set_tbl_bool(
            t,
            "requires_openai_auth",
            &format!("model_providers.{SLUG}.requires_openai_auth"),
            true,
            &mut cfg_changes,
        );
    } else {
        let mut t = Table::new();
        t.insert("name", value(ctx.provider_name.as_str()));
        t.insert("base_url", value(ctx.base_openai.as_str()));
        t.insert("wire_api", value("responses"));
        t.insert("requires_openai_auth", value(true));
        providers.insert(SLUG, toml_edit::Item::Table(t));
        cfg_changes.push(FieldChange {
            field: format!("model_providers.{SLUG}"),
            before: "（不存在）".into(),
            after: format!("新增：base_url = {}，wire_api = responses", ctx.base_openai),
        });
    }

    let cfg_content = doc.to_string();
    let cfg_unchanged = existed_cfg && cfg_content == old_cfg;

    // ---------- auth.json ----------
    let existed_auth = auth_path.exists();
    let old_auth = read_opt(&auth_path).unwrap_or_default();
    let parsed_auth: Option<Value> = if old_auth.trim().is_empty() {
        Some(json!({}))
    } else {
        match serde_json::from_str::<Value>(&old_auth) {
            Ok(v) if v.is_object() => Some(v),
            _ => None,
        }
    };
    let do_auth = parsed_auth.is_some();
    if !do_auth {
        warnings.push("~/.codex/auth.json 不是合法的 JSON 对象，本次没有改动它（其余配置照常写入）。".into());
    }

    let mut auth_changes: Vec<FieldChange> = Vec::new();
    let mut auth_content = String::new();
    let mut auth_unchanged = true;
    if let Some(mut auth_root) = parsed_auth {
        json_set_str(
            auth_root.as_object_mut().unwrap(),
            "OPENAI_API_KEY",
            "auth.OPENAI_API_KEY",
            &ctx.key,
            true,
            &mut auth_changes,
        );
        auth_content = serde_json::to_string_pretty(&auth_root).unwrap_or_default() + "\n";
        auth_unchanged = existed_auth && auth_content == old_auth;
    }

    let mut files: Vec<FilePlan> = Vec::new();
    let mut writes: Vec<WriteJob> = Vec::new();

    files.push(FilePlan {
        path: cfg_path.display().to_string(),
        action: if cfg_unchanged { "unchanged" } else if existed_cfg { "modify" } else { "create" }.into(),
        changes: cfg_changes,
        note: None,
    });
    if !cfg_unchanged {
        writes.push(WriteJob::File { path: cfg_path, content: cfg_content });
    }

    let auth_action = if !do_auth || auth_unchanged {
        "unchanged"
    } else if existed_auth {
        "modify"
    } else {
        "create"
    };
    files.push(FilePlan {
        path: auth_path.display().to_string(),
        action: auth_action.into(),
        changes: auth_changes,
        note: if do_auth { None } else { Some("auth.json 无法解析，已跳过".into()) },
    });
    if do_auth && !auth_unchanged {
        writes.push(WriteJob::File { path: auth_path, content: auth_content });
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
