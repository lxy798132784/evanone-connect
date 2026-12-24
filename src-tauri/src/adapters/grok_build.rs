use super::{AdapterOutput, Ctx, WriteJob, SLUG};
use crate::fsutil::{mask, read_opt};
use crate::model::{FieldChange, FilePlan, TargetPlan};
use std::path::{Path, PathBuf};
use toml_edit::{value, DocumentMut, Item, Table};

pub const ID: &str = "grok_build";
pub const NAME: &str = "Grok Build";
pub const DESC: &str = "写入 ~/.grok/config.toml 的 [models].default 与 [model.\"evanone/*\"]";
pub const HINT: &str = "重启 Grok Build 后会默认使用 evanone 的模型。";

fn config_path(home: &Path) -> PathBuf {
    std::env::var_os("GROK_CONFIG_DIR")
        .filter(|v| !v.is_empty())
        .map(|d| PathBuf::from(d).join("config.toml"))
        .unwrap_or_else(|| home.join(".grok").join("config.toml"))
}

fn set_str(t: &mut Table, key: &str, val: &str, label: &str, changes: &mut Vec<FieldChange>) {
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

fn set_key(t: &mut Table, val: &str, label: &str, changes: &mut Vec<FieldChange>) {
    let prev = t.get("api_key").and_then(|i| i.as_str()).unwrap_or("").to_string();
    if prev != val {
        changes.push(FieldChange {
            field: label.into(),
            before: mask(&prev),
            after: mask(val),
        });
    }
    t.insert("api_key", value(val));
}

fn set_int(t: &mut Table, key: &str, val: i64, label: &str, changes: &mut Vec<FieldChange>) {
    let prev = t.get(key).and_then(|i| i.as_integer());
    if prev != Some(val) {
        changes.push(FieldChange {
            field: label.into(),
            before: prev.map(|n| n.to_string()).unwrap_or_else(|| "（未设置）".into()),
            after: val.to_string(),
        });
    }
    t.insert(key, value(val));
}

pub fn build(home: &Path, ctx: &Ctx) -> AdapterOutput {
    let path = config_path(home);
    let existed = path.exists();
    let old = read_opt(&path).unwrap_or_default();
    let mut doc: DocumentMut = if old.trim().is_empty() {
        DocumentMut::new()
    } else {
        match old.parse::<DocumentMut>() {
            Ok(d) => d,
            Err(e) => {
                return AdapterOutput::err(
                    ID,
                    NAME,
                    format!("{} 解析失败（{e}），已跳过以免破坏原有配置。", path.display()),
                )
            }
        }
    };

    let models = ctx.models_enabled.clone();
    let mut warnings: Vec<String> = Vec::new();
    if models.is_empty() {
        warnings.push("还没有启用任何模型：本次不会写入 [model.*] 条目，也不会改默认模型。".into());
    }

    let mut changes: Vec<FieldChange> = Vec::new();

    // ---------- 清理旧的 [model."evanone/*"] 与 [model.evanone] ----------
    if let Some(item) = doc.get("model") {
        if !item.is_table_like() {
            return AdapterOutput::err(ID, NAME, "config.toml 里的 model 不是表，已跳过。");
        }
        let owned: Vec<String> = item
            .as_table_like()
            .unwrap()
            .iter()
            .filter(|(k, _)| *k == SLUG || k.starts_with(&format!("{SLUG}/")))
            .map(|(k, _)| k.to_string())
            .collect();
        let tbl = doc.get_mut("model").unwrap().as_table_like_mut().unwrap();
        for k in owned {
            tbl.remove(&k);
        }
    } else {
        let mut t = Table::new();
        t.set_implicit(false);
        doc.insert("model", Item::Table(t));
    }

    let model_tbl = doc.get_mut("model").unwrap().as_table_like_mut().unwrap();
    for m in &models {
        let key = format!("{SLUG}/{m}");
        let mut t = Table::new();
        set_str(&mut t, "model", m, &format!("model.{key}.model"), &mut changes);
        set_str(&mut t, "base_url", &ctx.base_openai, &format!("model.{key}.base_url"), &mut changes);
        set_str(&mut t, "name", &format!("{} / {m}", ctx.provider_name), &format!("model.{key}.name"), &mut changes);
        set_key(&mut t, &ctx.key, &format!("model.{key}.api_key"), &mut changes);
        set_str(&mut t, "api_backend", "responses", &format!("model.{key}.api_backend"), &mut changes);
        set_int(&mut t, "context_window", 200_000, &format!("model.{key}.context_window"), &mut changes);
        model_tbl.insert(&key, Item::Table(t));
    }
    if !models.is_empty() {
        changes.push(FieldChange {
            field: "model (evanone/*)".into(),
            before: "（本次重建）".into(),
            after: format!("{} 个模型条目", models.len()),
        });
    }

    // ---------- [models].default ----------
    if let Some(first) = models.first() {
        let want = format!("{SLUG}/{first}");
        if let Some(item) = doc.get("models") {
            if !item.is_table_like() {
                return AdapterOutput::err(ID, NAME, "config.toml 里的 models 不是表，已跳过。");
            }
        } else {
            let mut t = Table::new();
            t.set_implicit(false);
            doc.insert("models", Item::Table(t));
        }
        let tbl = doc.get_mut("models").unwrap().as_table_like_mut().unwrap();
        let prev = tbl.get("default").and_then(|i| i.as_str()).unwrap_or("").to_string();
        if prev != want {
            changes.push(FieldChange {
                field: "models.default".into(),
                before: if prev.is_empty() { "（未设置）".into() } else { prev },
                after: want.clone(),
            });
        }
        tbl.insert("default", value(want));
    }

    let content = doc.to_string();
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
                note: Some("只改 [models].default 与 [model] 里 evanone/* 条目，其余 TOML 块与注释保留".into()),
            }],
            warnings,
            hint: Some(HINT.into()),
        },
        writes: if unchanged { vec![] } else { vec![WriteJob::File { path, content }] },
    }
}
