use super::{AdapterOutput, Ctx, WriteJob, SLUG};
use crate::fsutil::{mask, read_opt};
use crate::model::{FieldChange, FilePlan, TargetPlan};
use serde_json::json;
use serde_yaml::{Mapping, Value as Yaml};
use std::path::{Path, PathBuf};

pub const ID: &str = "mcode";
pub const NAME: &str = "MCode";
pub const DESC: &str = "写入 ~/.minimax/config.yaml 的 custom_provider.evanone";
pub const HINT: &str = "重启 MCode 后生效；模型名前缀为 custom_provider:evanone/。";

fn config_path(home: &Path) -> PathBuf {
    std::env::var_os("MINIMAX_CONFIG_DIR")
        .filter(|v| !v.is_empty())
        .map(|d| PathBuf::from(d).join("config.yaml"))
        .unwrap_or_else(|| home.join(".minimax").join("config.yaml"))
}

fn ystr(s: &str) -> Yaml {
    Yaml::String(s.to_string())
}

pub fn build(home: &Path, ctx: &Ctx) -> AdapterOutput {
    let path = config_path(home);
    let existed = path.exists();
    let old = read_opt(&path).unwrap_or_default();
    let mut doc: Yaml = if old.trim().is_empty() {
        Yaml::Mapping(Mapping::new())
    } else {
        match serde_yaml::from_str::<Yaml>(&old) {
            Ok(v) if v.is_mapping() => v,
            _ => {
                return AdapterOutput::err(
                    ID,
                    NAME,
                    format!("{} 不是合法的 YAML 映射，已跳过以免破坏原有配置。", path.display()),
                )
            }
        }
    };

    let mut warnings: Vec<String> = Vec::new();
    if existed {
        warnings.push("MCode 配置是 YAML：写回为标准 YAML，原有注释与空行会丢失（原文件已备份，可回滚）。".into());
    }
    let models = ctx.models_enabled.clone();
    if models.is_empty() {
        warnings.push("还没有启用任何模型：供应商会写入，但 models 为空。".into());
    }

    let mut model_map = serde_json::Map::new();
    for m in &models {
        model_map.insert(m.clone(), json!({ "name": m }));
    }
    let provider_json = json!({
        "name": ctx.provider_name,
        "kind": "custom",
        "enabled": true,
        "api": "openai-completions",
        "options": { "baseURL": ctx.base_openai, "apiKey": ctx.key },
        "models": model_map
    });
    let provider_yaml: Yaml = serde_yaml::to_value(&provider_json).unwrap_or(Yaml::Null);

    let root = doc.as_mapping_mut().unwrap();
    let custom = root
        .entry(ystr("custom_provider"))
        .or_insert_with(|| Yaml::Mapping(Mapping::new()));
    if !custom.is_mapping() {
        return AdapterOutput::err(ID, NAME, "config.yaml 里的 custom_provider 不是映射，已跳过。");
    }
    let custom = custom.as_mapping_mut().unwrap();
    let prev = custom.get(ystr(SLUG)).cloned();
    if prev.as_ref().and_then(|v| v.get("kind")).and_then(|v| v.as_str()).is_some_and(|k| k != "custom") {
        return AdapterOutput::err(ID, NAME, "custom_provider.evanone 已被 MCode 官方账号占用，已跳过。");
    }
    custom.insert(ystr(SLUG), provider_yaml);

    let mut changes: Vec<FieldChange> = Vec::new();
    match &prev {
        None => changes.push(FieldChange {
            field: format!("custom_provider.{SLUG}"),
            before: "（不存在）".into(),
            after: format!("新增：baseURL = {}，apiKey = {}，模型 {} 个", ctx.base_openai, mask(&ctx.key), models.len()),
        }),
        Some(p) => {
            let prev_key = p
                .get("options")
                .and_then(|v| v.get("apiKey"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if prev_key != ctx.key {
                changes.push(FieldChange {
                    field: format!("custom_provider.{SLUG}.options.apiKey"),
                    before: mask(prev_key),
                    after: mask(&ctx.key),
                });
            }
            let prev_n = p.get("models").and_then(|v| v.as_mapping()).map(|m| m.len()).unwrap_or(0);
            if prev_n != models.len() {
                changes.push(FieldChange {
                    field: format!("custom_provider.{SLUG}.models"),
                    before: format!("{prev_n} 个"),
                    after: format!("{} 个", models.len()),
                });
            }
        }
    }

    // 默认模型仅在未设置或已指向我们时更新，避免覆盖用户已有选择
    if let Some(first) = models.first() {
        let want = format!("custom_provider:{SLUG}/{first}");
        let cur = root.get(ystr("defaultModel")).and_then(|v| v.as_str()).unwrap_or("");
        if cur.is_empty() || cur.starts_with(&format!("custom_provider:{SLUG}/")) {
            if cur != want {
                changes.push(FieldChange {
                    field: "defaultModel".into(),
                    before: if cur.is_empty() { "（未设置）".into() } else { cur.to_string() },
                    after: want.clone(),
                });
                root.insert(ystr("defaultModel"), ystr(&want));
            }
        }
    }

    let mut content = serde_yaml::to_string(&doc).unwrap_or_default();
    if !content.ends_with('\n') {
        content.push('\n');
    }
    let unchanged = existed && content == old && prev.is_some();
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
                note: Some("只改 custom_provider.evanone 与（未另设默认时的）defaultModel，其余配置保留".into()),
            }],
            warnings,
            hint: Some(HINT.into()),
        },
        writes: if unchanged { vec![] } else { vec![WriteJob::File { path, content }] },
    }
}
