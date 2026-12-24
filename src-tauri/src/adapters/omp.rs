use super::{AdapterOutput, Ctx, WriteJob, SLUG};
use crate::fsutil::{mask, read_opt};
use crate::model::{FieldChange, FilePlan, TargetPlan};
use serde_yaml::{Mapping, Value as Yaml};
use std::path::{Path, PathBuf};

pub const ID: &str = "omp";
pub const NAME: &str = "Oh My Pi (omp)";
pub const DESC: &str = "写入 ~/.omp/agent/models.yml 的 providers.evanone";
pub const HINT: &str = "重启 omp 后生效；默认模型由 config.yml 的 modelRoles.default 控制，可在 omp 内选择 evanone/<模型>。";

fn agent_dir(home: &Path) -> PathBuf {
    let root = std::env::var_os("PI_CONFIG_DIR")
        .filter(|v| !v.is_empty())
        .map(|d| {
            let p = PathBuf::from(&d);
            if p.is_absolute() { p } else { home.join(d) }
        })
        .unwrap_or_else(|| home.join(".omp"));
    root.join("agent")
}

fn models_path(home: &Path) -> PathBuf {
    let dir = agent_dir(home);
    for name in ["models.yml", "models.yaml"] {
        let p = dir.join(name);
        if p.exists() {
            return p;
        }
    }
    dir.join("models.yml")
}

fn ystr(s: &str) -> Yaml {
    Yaml::String(s.to_string())
}

pub fn build(home: &Path, ctx: &Ctx) -> AdapterOutput {
    let path = models_path(home);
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
        warnings.push("omp 配置是 YAML：写回为标准 YAML，原有注释与空行会丢失（原文件已备份，可回滚）。".into());
    }
    let models = ctx.models_enabled.clone();
    if models.is_empty() {
        warnings.push("还没有启用任何模型：供应商会写入，但 models 列表为空。".into());
    }

    let map = doc.as_mapping_mut().unwrap();
    let providers = map
        .entry(ystr("providers"))
        .or_insert_with(|| Yaml::Mapping(Mapping::new()));
    if !providers.is_mapping() {
        return AdapterOutput::err(ID, NAME, "models.yml 里的 providers 不是映射，已跳过。");
    }
    let providers = providers.as_mapping_mut().unwrap();
    let prev = providers.get(ystr(SLUG)).cloned();

    let mut pm = Mapping::new();
    pm.insert(ystr("baseUrl"), ystr(&ctx.base_openai));
    pm.insert(ystr("api"), ystr("openai-completions"));
    pm.insert(ystr("apiKey"), ystr(&ctx.key));
    pm.insert(
        ystr("models"),
        Yaml::Sequence(
            models
                .iter()
                .map(|m| {
                    let mut mm = Mapping::new();
                    mm.insert(ystr("id"), ystr(m));
                    mm.insert(ystr("name"), ystr(m));
                    Yaml::Mapping(mm)
                })
                .collect(),
        ),
    );
    providers.insert(ystr(SLUG), Yaml::Mapping(pm));

    let mut changes: Vec<FieldChange> = Vec::new();
    match &prev {
        None => changes.push(FieldChange {
            field: format!("providers.{SLUG}"),
            before: "（不存在）".into(),
            after: format!("新增：baseUrl = {}，apiKey = {}，模型 {} 个", ctx.base_openai, mask(&ctx.key), models.len()),
        }),
        Some(p) => {
            let prev_key = p.get("apiKey").and_then(|v| v.as_str()).unwrap_or("");
            if prev_key != ctx.key {
                changes.push(FieldChange {
                    field: format!("providers.{SLUG}.apiKey"),
                    before: mask(prev_key),
                    after: mask(&ctx.key),
                });
            }
            let prev_base = p.get("baseUrl").and_then(|v| v.as_str()).unwrap_or("");
            if prev_base != ctx.base_openai {
                changes.push(FieldChange {
                    field: format!("providers.{SLUG}.baseUrl"),
                    before: if prev_base.is_empty() { "（未设置）".into() } else { prev_base.to_string() },
                    after: ctx.base_openai.clone(),
                });
            }
            let prev_n = p.get("models").and_then(|v| v.as_sequence()).map(|s| s.len()).unwrap_or(0);
            if prev_n != models.len() {
                changes.push(FieldChange {
                    field: format!("providers.{SLUG}.models"),
                    before: format!("{prev_n} 个"),
                    after: format!("{} 个", models.len()),
                });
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
                note: Some("只替换 providers.evanone，其余 provider 保留".into()),
            }],
            warnings,
            hint: Some(HINT.into()),
        },
        writes: if unchanged { vec![] } else { vec![WriteJob::File { path, content }] },
    }
}
