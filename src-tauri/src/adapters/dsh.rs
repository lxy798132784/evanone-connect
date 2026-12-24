use super::{AdapterOutput, Ctx, WriteJob, SLUG};
use crate::fsutil::{mask, read_opt};
use crate::model::{FieldChange, FilePlan, TargetPlan};
use serde_yaml::{Mapping, Value as Yaml};
use std::path::{Path, PathBuf};

pub const ID: &str = "dsh";
pub const NAME: &str = "DeepSeek Harness";
pub const DESC: &str = "写入 ~/.dsh/.credentials.yaml 与各 profile 的 cordis.patch.yml（llm-pi-ai 供应商）";
pub const HINT: &str = "重启 DeepSeek Harness 会话后生效；Key 保存在 .credentials.yaml，配置文件只引用变量名。";

const KEY_REF: &str = "EVANONE_CONNECT_API_KEY";

fn data_dir(home: &Path) -> PathBuf {
    std::env::var_os("DSH_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".dsh"))
}

fn ystr(s: &str) -> Yaml {
    Yaml::String(s.to_string())
}

fn ymap(pairs: Vec<(&str, Yaml)>) -> Yaml {
    let mut m = Mapping::new();
    for (k, v) in pairs {
        m.insert(Yaml::String(k.to_string()), v);
    }
    Yaml::Mapping(m)
}

fn has_yaml_extras(text: &str) -> bool {
    // 锚点 / 别名 / 合并键 / 显式 tag 用 serde_yaml 回写会丢语义，宁可跳过
    if text.contains("!!") || text.contains("<<:") {
        return true;
    }
    let bytes = text.as_bytes();
    for i in 1..bytes.len() {
        let prev = bytes[i - 1] as char;
        if !prev.is_whitespace() && !matches!(prev, '[' | '{' | ',' | ':' | '-') {
            continue;
        }
        let c = bytes[i] as char;
        if (c == '&' || c == '*') && i + 1 < bytes.len() && (bytes[i + 1] as char).is_ascii_alphabetic() {
            return true;
        }
    }
    false
}

fn patch_targets(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let profiles = dir.join("profiles");
    if let Ok(rd) = std::fs::read_dir(&profiles) {
        let mut dirs: Vec<PathBuf> = rd
            .flatten()
            .filter(|e| e.path().is_dir())
            .map(|e| e.path().join("cordis.patch.yml"))
            .filter(|p| p.is_file())
            .collect();
        dirs.sort();
        out.extend(dirs);
    }
    if out.is_empty() {
        out.push(dir.join("cordis.patch.yml"));
    }
    out
}

fn provider_yaml(ctx: &Ctx, models: &[String]) -> Yaml {
    let models_seq = Yaml::Sequence(
        models
            .iter()
            .map(|m| {
                ymap(vec![
                    ("id", ystr(m)),
                    ("name", ystr(m)),
                    ("input", Yaml::Sequence(vec![ystr("text")])),
                ])
            })
            .collect(),
    );
    ymap(vec![
        ("displayName", ystr(&ctx.provider_name)),
        ("api", ystr("openai-completions")),
        ("baseURL", ystr(&ctx.base_openai)),
        ("apiKeyEnv", ystr(KEY_REF)),
        ("models", models_seq),
    ])
}

pub fn build(home: &Path, ctx: &Ctx) -> AdapterOutput {
    let dir = data_dir(home);
    let cred_path = dir.join(".credentials.yaml");
    let cred_existed = cred_path.exists();
    let cred_raw = read_opt(&cred_path).unwrap_or_default();

    let mut cred_doc: Yaml = if cred_raw.trim().is_empty() {
        ymap(vec![
            ("version", Yaml::Number(1.into())),
            ("refs", Yaml::Mapping(Mapping::new())),
        ])
    } else {
        match serde_yaml::from_str::<Yaml>(&cred_raw) {
            Ok(v) if v.is_mapping() => v,
            _ => {
                return AdapterOutput::err(
                    ID,
                    NAME,
                    format!("{} 不是合法 YAML 映射，已跳过以免破坏凭据库。", cred_path.display()),
                )
            }
        }
    };
    if cred_doc.get("version").and_then(|v| v.as_u64()) != Some(1) {
        return AdapterOutput::err(ID, NAME, ".credentials.yaml 的 version 不是 1，已跳过。");
    }
    if cred_doc.get("refs").is_some() && !cred_doc.get("refs").unwrap().is_mapping() {
        return AdapterOutput::err(ID, NAME, ".credentials.yaml 的 refs 不是映射，已跳过。");
    }
    let mut warnings: Vec<String> = Vec::new();
    if cred_existed && has_yaml_extras(&cred_raw) {
        return AdapterOutput::err(
            ID,
            NAME,
            ".credentials.yaml 含 YAML 锚点或标签，已跳过以免破坏凭据库；请在 DeepSeek Harness 内编辑。",
        );
    }
    if cred_existed && cred_raw.contains('#') {
        warnings.push(".credentials.yaml 含注释：写回为标准 YAML，注释会丢失（原文件已备份）。".into());
    }
    let prev_key = cred_doc
        .get("refs")
        .and_then(|r| r.get(KEY_REF))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let mut changes: Vec<FieldChange> = Vec::new();
    if prev_key != ctx.key {
        changes.push(FieldChange {
            field: format!("refs.{KEY_REF}"),
            before: mask(&prev_key),
            after: mask(&ctx.key),
        });
    }
    let refs = cred_doc
        .as_mapping_mut()
        .unwrap()
        .entry(Yaml::String("refs".into()))
        .or_insert_with(|| Yaml::Mapping(Mapping::new()));
    if !refs.is_mapping() {
        return AdapterOutput::err(ID, NAME, ".credentials.yaml 的 refs 不是映射，已跳过。");
    }
    refs.as_mapping_mut()
        .unwrap()
        .insert(Yaml::String(KEY_REF.into()), ystr(&ctx.key));
    let cred_content = serde_yaml::to_string(&cred_doc).unwrap_or_default();

    let models = ctx.models_enabled.clone();
    if models.is_empty() {
        warnings.push("还没有启用任何模型：凭据与供应商会写入，但 models 列表为空。".into());
    }
    let provider = provider_yaml(ctx, &models);

    let mut files: Vec<FilePlan> = Vec::new();
    let mut writes: Vec<WriteJob> = Vec::new();

    let cred_unchanged = cred_existed && cred_content == cred_raw && prev_key == ctx.key;
    if !cred_unchanged {
        writes.push(WriteJob::File { path: cred_path.clone(), content: cred_content });
    }
    files.push(FilePlan {
        path: cred_path.display().to_string(),
        action: if cred_unchanged { "unchanged" } else if cred_existed { "modify" } else { "create" }.into(),
        changes: if cred_unchanged { vec![] } else { changes },
        note: Some("只在 refs 中新增/更新 EVANONE_CONNECT_API_KEY，其他凭据引用保留".into()),
    });

    for path in patch_targets(&dir) {
        let existed = path.exists();
        let raw = read_opt(&path).unwrap_or_default();
        if existed && has_yaml_extras(&raw) {
            return AdapterOutput::err(
                ID,
                NAME,
                format!("{} 含 YAML 锚点、别名或标签，已跳过以免破坏 profile 补丁；请手动编辑。", path.display()),
            );
        }
        let mut seq: Vec<Yaml> = if raw.trim().is_empty() || raw.trim() == "[]" {
            Vec::new()
        } else {
            match serde_yaml::from_str::<Yaml>(&raw) {
                Ok(Yaml::Sequence(v)) => v,
                _ => {
                    return AdapterOutput::err(
                        ID,
                        NAME,
                        format!("{} 不是 YAML 列表，已跳过以免破坏 profile 补丁。", path.display()),
                    )
                }
            }
        };
        if existed && raw.contains('#') && !raw.contains("EVANONE_CONNECT_API_KEY") {
            warnings.push(format!("{} 含注释：写回后注释会丢失（原文件已备份）。", path.display()));
        }
        let mut pchanges: Vec<FieldChange> = Vec::new();
        let idx = seq.iter().position(|e| e.get("id").and_then(|v| v.as_str()) == Some("llm-pi-ai"));
        let mut entry = match idx {
            Some(i) => seq.remove(i),
            None => ymap(vec![("id", ystr("llm-pi-ai"))]),
        };
        if !entry.is_mapping() {
            return AdapterOutput::err(ID, NAME, "cordis.patch.yml 里的 llm-pi-ai 补丁不是映射，已跳过。");
        }
        let map = entry.as_mapping_mut().unwrap();
        let config = map
            .entry(Yaml::String("config".into()))
            .or_insert_with(|| Yaml::Mapping(Mapping::new()));
        if !config.is_mapping() {
            return AdapterOutput::err(ID, NAME, "cordis.patch.yml 的 llm-pi-ai.config 不是映射，已跳过。");
        }
        let providers = config
            .as_mapping_mut()
            .unwrap()
            .entry(Yaml::String("providers".into()))
            .or_insert_with(|| Yaml::Mapping(Mapping::new()));
        if !providers.is_mapping() {
            return AdapterOutput::err(ID, NAME, "cordis.patch.yml 的 llm-pi-ai.config.providers 不是映射，已跳过。");
        }
        let existed_prov = providers.as_mapping_mut().unwrap().insert(ystr(SLUG), provider.clone());
        pchanges.push(FieldChange {
            field: "llm-pi-ai.config.providers.evanone".into(),
            before: if existed_prov.is_some() { "（已有 evanone 条目）".into() } else { "（不存在）".into() },
            after: format!("baseURL = {}，apiKeyEnv = {}，模型 {} 个", ctx.base_openai, KEY_REF, models.len()),
        });
        seq.push(entry);
        let content = serde_yaml::to_string(&Yaml::Sequence(seq)).unwrap_or_default();
        let unchanged = existed && content == raw && existed_prov.is_some();
        if !unchanged {
            writes.push(WriteJob::File { path: path.clone(), content });
        } else {
            pchanges.clear();
        }
        files.push(FilePlan {
            path: path.display().to_string(),
            action: if unchanged { "unchanged" } else if existed { "modify" } else { "create" }.into(),
            changes: pchanges,
            note: Some("只替换 llm-pi-ai 补丁里的 providers.evanone，其余补丁原样保留".into()),
        });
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
