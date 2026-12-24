use super::{AdapterOutput, Ctx, WriteJob};
use crate::fsutil::{mask, read_opt};
use crate::model::{FieldChange, FilePlan, TargetPlan};
use std::path::Path;

pub const ID: &str = "gemini_cli";
pub const NAME: &str = "Gemini CLI";
pub const DESC: &str = "写入 ~/.gemini/.env：GEMINI_API_KEY、GOOGLE_GEMINI_BASE_URL、GEMINI_MODEL";
pub const HINT: &str = "新开一个终端后运行 gemini 即可；.env 在 Gemini CLI 启动时读取。";

/// 宽松解析一行 KEY=VALUE（兼容 `export ` 前缀、引号）
fn parse_env_line(line: &str) -> Option<(String, String)> {
    let t = line.trim();
    if t.is_empty() || t.starts_with('#') {
        return None;
    }
    let t = t.strip_prefix("export ").unwrap_or(t).trim_start();
    let (k, v) = t.split_once('=')?;
    let key = k.trim().to_string();
    let val = v.trim().trim_matches('"').trim_matches('\'').to_string();
    if key.is_empty() {
        None
    } else {
        Some((key, val))
    }
}

pub fn build(home: &Path, ctx: &Ctx) -> AdapterOutput {
    let path = home.join(".gemini").join(".env");
    let existed = path.exists();
    let old = read_opt(&path).unwrap_or_default();

    let mut desired: Vec<(String, String, bool)> = vec![
        ("GEMINI_API_KEY".to_string(), ctx.key.clone(), true),
        ("GOOGLE_GEMINI_BASE_URL".to_string(), ctx.base_anthropic.clone(), false),
    ];
    if !ctx.gemini_model.is_empty() {
        desired.push(("GEMINI_MODEL".to_string(), ctx.gemini_model.clone(), false));
    }

    let mut lines: Vec<String> = old.lines().map(|l| l.to_string()).collect();
    let mut changes: Vec<FieldChange> = Vec::new();
    for (k, v, sensitive) in &desired {
        let pos = lines
            .iter()
            .position(|l| parse_env_line(l).map(|(kk, _)| kk == *k).unwrap_or(false));
        let before = pos
            .and_then(|i| parse_env_line(&lines[i]).map(|(_, vv)| vv))
            .unwrap_or_default();
        if before == *v {
            continue;
        }
        let fmt = |s: &str| -> String {
            if s.is_empty() {
                "（未设置）".into()
            } else if *sensitive {
                mask(s)
            } else {
                s.to_string()
            }
        };
        changes.push(FieldChange {
            field: k.clone(),
            before: fmt(&before),
            after: fmt(v),
        });
        let new_line = format!("{k}={v}");
        match pos {
            Some(i) => lines[i] = new_line,
            None => lines.push(new_line),
        }
    }

    let mut content = if lines.is_empty() { String::new() } else { lines.join("\n") + "\n" };
    if content.is_empty() {
        content = String::new();
    }
    let unchanged = existed && content == old;
    let action = if unchanged {
        "unchanged"
    } else if existed {
        "modify"
    } else {
        "create"
    };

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
                note: Some("保留 .env 里的其他变量".into()),
            }],
            warnings: vec![],
            hint: Some(HINT.into()),
        },
        writes: if unchanged {
            vec![]
        } else {
            vec![WriteJob::File { path, content }]
        },
    }
}
