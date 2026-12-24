use std::fs;
use std::path::Path;

/// 读取文件；不存在返回 None
pub fn read_opt(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok()
}

/// 备份到事务目录；原文件不存在返回 Ok(None)
pub fn backup_to(tx_dir: &Path, path: &Path, idx: usize) -> Result<Option<String>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let bytes = fs::read(path).map_err(|e| format!("读取 {} 失败：{}", path.display(), e))?;
    fs::create_dir_all(tx_dir).map_err(|e| format!("创建备份目录失败：{}", e))?;
    let name = format!("{idx}.bak");
    fs::write(tx_dir.join(&name), &bytes).map_err(|e| format!("备份 {} 失败：{}", path.display(), e))?;
    Ok(Some(name))
}

/// 原子写入：同目录临时文件 + rename
pub fn atomic_write(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建目录 {} 失败：{}", parent.display(), e))?;
    }
    let file_name = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "config".into());
    let tmp = path.with_file_name(format!(".{}.evanone-tmp", file_name));
    fs::write(&tmp, content.as_bytes()).map_err(|e| format!("写入临时文件失败：{}", e))?;
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("替换 {} 失败：{}", path.display(), e));
    }
    Ok(())
}

/// 敏感值打码
pub fn mask(s: &str) -> String {
    let n = s.chars().count();
    if n == 0 {
        return "（未设置）".into();
    }
    if n <= 10 {
        return "••••".into();
    }
    let head: String = s.chars().take(4).collect();
    let tail: String = s.chars().skip(n - 4).collect();
    format!("{head}••••{tail}")
}

/// 去掉 JSONC 里的注释与尾逗号（opencode.jsonc 之类带注释的配置）
pub fn strip_jsonc(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0usize;
    let mut in_str = false;
    let mut escaped = false;
    while i < chars.len() {
        let c = chars[i];
        if in_str {
            out.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if c == '"' {
            in_str = true;
            out.push(c);
            i += 1;
            continue;
        }
        if c == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            i = (i + 2).min(chars.len());
            continue;
        }
        if c == ',' {
            // 向前看：后面（跳过空白）若是 } 或 ] 则为尾逗号，丢弃
            let mut j = i + 1;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            if j < chars.len() && (chars[j] == '}' || chars[j] == ']') {
                i += 1;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

/// 把值插进 JSON 对象并记录一条变更（值没变则不记录）
pub fn json_set_str(
    obj: &mut serde_json::Map<String, serde_json::Value>,
    key: &str,
    label: &str,
    new_val: &str,
    sensitive: bool,
    changes: &mut Vec<crate::model::FieldChange>,
) {
    let before = match obj.get(key) {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Null) | None => String::new(),
        Some(v) => v.to_string(),
    };
    if before == new_val {
        return;
    }
    let fmt = |s: &str| -> String {
        if s.is_empty() {
            "（未设置）".into()
        } else if sensitive {
            mask(s)
        } else {
            s.to_string()
        }
    };
    changes.push(crate::model::FieldChange {
        field: label.to_string(),
        before: fmt(&before),
        after: fmt(new_val),
    });
    obj.insert(key.to_string(), serde_json::Value::String(new_val.to_string()));
}
