use super::{AdapterOutput, Ctx, WriteJob, SLUG};
use crate::fsutil::{json_set_str, read_opt};
use crate::model::{FieldChange, FilePlan, TargetPlan};
use serde_json::{json, Value};
use std::path::Path;
use toml_edit::{value, DocumentMut, Table};

pub const ID: &str = "codex";
pub const NAME: &str = "Codex";
pub const DESC: &str = "写入 ~/.codex/config.toml 的 [model_providers.evanone]、auth.json 与模型目录 evanone-model-catalog.json（CLI / 桌面版 / Codex++ 共用）";
pub const HINT: &str = "完全退出并重新打开 Codex 后生效（app-server 只在启动时读模型目录，Codex++ 也需重开）。";

const CATALOG_FILE: &str = "evanone-model-catalog.json";
const CATALOG_TEMPLATE: &str = include_str!("../resources/codex_native_responses_template.json");

/// 按启用的模型列表克隆 Codex 原生 Responses 模板生成目录。
/// Codex 的目录解析器把 `base_instructions` 视为必填字段，所以必须基于完整模板克隆。
fn build_catalog(models: &[String]) -> Value {
    let template: Value = serde_json::from_str(CATALOG_TEMPLATE).unwrap_or_else(|_| json!({}));
    let entries: Vec<Value> = models
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let mut entry = template.clone();
            if let Some(obj) = entry.as_object_mut() {
                obj.insert("slug".into(), json!(m));
                obj.insert("display_name".into(), json!(m));
                obj.insert("description".into(), json!(m));
                obj.insert("visibility".into(), json!("list"));
                obj.insert("priority".into(), json!(1000 + i));
                obj.insert("context_window".into(), json!(262144));
                obj.insert("max_context_window".into(), json!(262144));
                obj.insert("additional_speed_tiers".into(), json!([]));
                obj.insert("service_tiers".into(), json!([]));
                obj.insert("availability_nux".into(), Value::Null);
                obj.insert("upgrade".into(), Value::Null);
            }
            entry
        })
        .collect();
    json!({ "models": entries })
}

fn toml_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// toml_edit 在新增顶层键时可能丢掉文件头独立注释，这里原样补回
fn preserve_leading_comments(old: &str, mut content: String) -> String {
    let leading: String = old
        .lines()
        .take_while(|l| l.trim().is_empty() || l.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n");
    let trimmed = leading.trim();
    if !trimmed.is_empty() && !content.starts_with(trimmed) {
        content = format!("{leading}\n{content}");
    }
    content
}

fn wire_api_of(ctx: &Ctx) -> &'static str {
    if ctx.codex_wire_api.trim().eq_ignore_ascii_case("chat") { "chat" } else { "responses" }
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
    s.push_str(&format!("wire_api = \"{}\"\nrequires_openai_auth = true\n", wire_api_of(ctx)));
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

    // 顶层 model 必须出现在模型目录里，否则 Codex 读目录后找不到当前模型
    let enabled = &ctx.models_enabled;
    let preferred = ctx.codex_model.trim();
    let model = if enabled.is_empty() {
        preferred.to_string()
    } else if !preferred.is_empty() && enabled.iter().any(|m| m == preferred) {
        preferred.to_string()
    } else {
        enabled[0].clone()
    };
    if !model.is_empty() {
        let prev_model = doc.get("model").and_then(|i| i.as_str()).unwrap_or("").to_string();
        if prev_model != model {
            cfg_changes.push(FieldChange {
                field: "model".into(),
                before: if prev_model.is_empty() { "（未设置）".into() } else { prev_model },
                after: model.clone(),
            });
        }
        let mut item = value(model);
        if let Some(prefix) = doc.get("model").and_then(|i| i.as_value()).and_then(|v| v.decor().prefix().cloned()) {
            item.as_value_mut().unwrap().decor_mut().set_prefix(prefix);
        }
        doc.insert("model", item);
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
        set_tbl_str(t, "wire_api", &format!("model_providers.{SLUG}.wire_api"), wire_api_of(ctx), &mut cfg_changes);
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
        t.insert("wire_api", value(wire_api_of(ctx)));
        t.insert("requires_openai_auth", value(true));
        providers.insert(SLUG, toml_edit::Item::Table(t));
        cfg_changes.push(FieldChange {
            field: format!("model_providers.{SLUG}"),
            before: "（不存在）".into(),
            after: format!("新增：base_url = {}，wire_api = {}", ctx.base_openai, wire_api_of(ctx)),
        });
    }

    // ---------- model_catalog_json ----------
    let catalog_path = dir.join(CATALOG_FILE);
    let mut catalog_plan: Option<(FilePlan, Option<WriteJob>)> = None;
    if !enabled.is_empty() {
        let prev_pointer = doc
            .get("model_catalog_json")
            .and_then(|i| i.as_str())
            .unwrap_or("")
            .to_string();
        let is_ours = prev_pointer.is_empty()
            || prev_pointer == CATALOG_FILE
            || prev_pointer == catalog_path.to_string_lossy()
            || prev_pointer.ends_with(&format!("/{CATALOG_FILE}"))
            || prev_pointer.ends_with(&format!("\\{CATALOG_FILE}"));
        if is_ours {
            if prev_pointer != CATALOG_FILE {
                cfg_changes.push(FieldChange {
                    field: "model_catalog_json".into(),
                    before: if prev_pointer.is_empty() { "（未设置）".into() } else { prev_pointer },
                    after: CATALOG_FILE.into(),
                });
                let mut item = value(CATALOG_FILE);
                if let Some(prefix) = doc
                    .get("model_catalog_json")
                    .and_then(|i| i.as_value())
                    .and_then(|v| v.decor().prefix().cloned())
                {
                    item.as_value_mut().unwrap().decor_mut().set_prefix(prefix);
                }
                doc.insert("model_catalog_json", item);
            }
            let catalog_existed = catalog_path.exists();
            let old_catalog = read_opt(&catalog_path).unwrap_or_default();
            let content = serde_json::to_string_pretty(&build_catalog(enabled)).unwrap_or_default() + "\n";
            let unchanged = catalog_existed && content == old_catalog;
            let cchanges = if unchanged {
                vec![]
            } else {
                vec![FieldChange {
                    field: "models".into(),
                    before: if catalog_existed { "（已有目录）".into() } else { "（不存在）".into() },
                    after: format!("{} 个模型（基于 Codex 原生 Responses 模板）", enabled.len()),
                }]
            };
            catalog_plan = Some((
                FilePlan {
                    path: catalog_path.display().to_string(),
                    action: if unchanged {
                        "unchanged"
                    } else if catalog_existed {
                        "modify"
                    } else {
                        "create"
                    }
                    .into(),
                    changes: cchanges,
                    note: Some("只生成 evanone 自有目录文件，含 Codex 必需的 base_instructions 等字段".into()),
                },
                if unchanged {
                    None
                } else {
                    Some(WriteJob::File { path: catalog_path, content })
                },
            ));
        } else {
            warnings.push(format!(
                "config.toml 的 model_catalog_json 指向你的自定义目录（{prev_pointer}），本次保留不改，也不生成 evanone 目录。"
            ));
        }
    } else if doc.get("model_catalog_json").and_then(|i| i.as_str()).is_some() {
        warnings.push("还没有启用任何模型：Codex 模型目录未更新，仍保留上次生成的目录与指针。".into());
    }

    let cfg_content = preserve_leading_comments(&old_cfg, doc.to_string());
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
    if let Some((plan, write)) = catalog_plan {
        files.push(plan);
        if let Some(w) = write {
            writes.push(w);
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
