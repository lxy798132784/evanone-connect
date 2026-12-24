use super::{AdapterOutput, Ctx, WriteJob, SLUG};
use crate::fsutil::{mask, read_opt};
use crate::model::{FieldChange, FilePlan, TargetPlan};
use std::path::{Path, PathBuf};
use toml_edit::{value, DocumentMut, Item, Table};

pub const ID: &str = "kimi";
pub const NAME: &str = "Kimi Code";
pub const DESC: &str = "写入 ~/.kimi-code/config.toml 的 [providers.evanone]、[models.\"evanone/*\"] 与 default_model";
pub const HINT: &str = "重新启动 Kimi Code 后生效；可用 /model 选择 evanone 的模型。";

fn data_dir(home: &Path) -> PathBuf {
    std::env::var_os("KIMI_CODE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".kimi-code"))
}

fn set_str(t: &mut Table, key: &str, label: &str, val: &str, changes: &mut Vec<FieldChange>) {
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

pub fn build(home: &Path, ctx: &Ctx) -> AdapterOutput {
    let path = data_dir(home).join("config.toml");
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

    let mut warnings: Vec<String> = Vec::new();
    let models = ctx.models_enabled.clone();
    if models.is_empty() {
        warnings.push("还没有启用任何模型：provider 会写入，但 Kimi Code 里暂时看不到可选模型。".into());
    }

    let mut changes: Vec<FieldChange> = Vec::new();

    // ---------- [providers.evanone] ----------
    if let Some(item) = doc.get("providers") {
        if !item.is_table_like() {
            return AdapterOutput::err(ID, NAME, "config.toml 里的 providers 不是表，已跳过。");
        }
    } else {
        let mut t = Table::new();
        t.set_implicit(false);
        doc.insert("providers", Item::Table(t));
    }
    let providers = doc.get_mut("providers").unwrap().as_table_like_mut().unwrap();
    let mut prov = Table::new();
    if let Some(existing) = providers.get(SLUG).and_then(|i| i.as_table_like()) {
        for (k, v) in existing.iter() {
            prov.insert(k, v.clone());
        }
    }
    // 与 api_key 冲突的旧字段清理掉
    for conflict in ["oauth", "api_key_env"] {
        if prov.remove(conflict).is_some() {
            changes.push(FieldChange {
                field: format!("providers.{SLUG}.{conflict}").into(),
                before: "（已移除冲突鉴权引用）".into(),
                after: "（未设置）".into(),
            });
        }
    }
    set_str(&mut prov, "type", &format!("providers.{SLUG}.type"), "openai", &mut changes);
    set_str(&mut prov, "base_url", &format!("providers.{SLUG}.base_url"), &ctx.base_openai, &mut changes);
    let prev_key = prov.get("api_key").and_then(|i| i.as_str()).unwrap_or("").to_string();
    if prev_key != ctx.key {
        changes.push(FieldChange {
            field: format!("providers.{SLUG}.api_key"),
            before: mask(&prev_key),
            after: mask(&ctx.key),
        });
    }
    prov.insert("api_key", value(&ctx.key));
    providers.insert(SLUG, Item::Table(prov));

    // ---------- [models."evanone/<id>"] ----------
    let models_item = doc.entry("models").or_insert_with(|| {
        let mut t = Table::new();
        t.set_implicit(false);
        Item::Table(t)
    });
    let Some(models_tbl) = models_item.as_table_like_mut() else {
        return AdapterOutput::err(ID, NAME, "config.toml 里的 models 不是表，已跳过。");
    };
    let owned_prefix = format!("{SLUG}/");
    let old_owned: Vec<String> = models_tbl
        .iter()
        .filter(|(k, v)| {
            k.starts_with(&owned_prefix)
                || v.as_table_like().and_then(|t| t.get("provider").and_then(|p| p.as_str())) == Some(SLUG)
        })
        .map(|(k, _)| k.to_string())
        .collect();
    for k in &old_owned {
        models_tbl.remove(k);
    }
    let mut added = Vec::new();
    for m in &models {
        let mut mt = Table::new();
        mt.insert("provider", value(SLUG));
        mt.insert("model", value(m));
        mt.insert("max_context_size", value(200_000));
        let key = format!("{SLUG}/{m}");
        models_tbl.insert(&key, Item::Table(mt));
        added.push(key);
    }
    if !old_owned.is_empty() || !added.is_empty() {
        changes.push(FieldChange {
            field: "models (evanone/*)".into(),
            before: if old_owned.is_empty() { "（无）".into() } else { format!("{} 个", old_owned.len()) },
            after: if added.is_empty() { "（无）".into() } else { format!("{} 个", added.len()) },
        });
    }

    // ---------- default_model ----------
    if let Some(first) = models.first() {
        let want = format!("{SLUG}/{first}");
        let prev = doc.get("default_model").and_then(|i| i.as_str()).unwrap_or("").to_string();
        if prev != want {
            changes.push(FieldChange {
                field: "default_model".into(),
                before: if prev.is_empty() { "（未设置）".into() } else { prev },
                after: want.clone(),
            });
        }
        let mut item = value(want);
        if let Some(prefix) = doc
            .get("default_model")
            .and_then(|i| i.as_value())
            .and_then(|v| v.decor().prefix().cloned())
        {
            item.as_value_mut().unwrap().decor_mut().set_prefix(prefix);
        }
        doc.insert("default_model", item);
    }

    let mut content = doc.to_string();
    // toml_edit 在新增顶层表时可能丢掉文件头部的独立注释，这里原样补回
    let leading: String = old
        .lines()
        .take_while(|l| l.trim().is_empty() || l.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n");
    let leading_trimmed = leading.trim();
    if !leading_trimmed.is_empty() && !content.starts_with(leading_trimmed) {
        content = format!("{leading}\n{content}");
    }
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
                note: Some("只改 providers.evanone、models 里 evanone/* 条目与 default_model，其余 TOML 块与注释保留".into()),
            }],
            warnings,
            hint: Some(HINT.into()),
        },
        writes: if unchanged {
            vec![]
        } else {
            vec![WriteJob::File { path, content }]
        },
    }
}
