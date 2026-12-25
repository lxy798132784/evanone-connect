use super::{AdapterOutput, Ctx, WriteJob};
use crate::fsutil::{mask, read_opt, strip_jsonc};
use crate::model::{CustomFilePreview, FieldChange, FilePlan, TargetCustomPreview, TargetDraft, TargetFileRule, TargetOverride, TargetPlan};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use toml_edit::{DocumentMut, Item, Table};

/// 展开 ~、%VAR% 环境变量；相对路径以 home 为基准
pub fn expand_path(home: &Path, raw: &str) -> PathBuf {
    let mut s = raw.trim().to_string();
    // %VAR% 展开（环境变量缺失时回退常见目录）
    while let Some(start) = s.find('%') {
        let Some(rest) = s[start + 1..].find('%') else { break };
        let end = start + 1 + rest;
        let name = &s[start + 1..end];
        let replacement = std::env::var(name).ok().or_else(|| match name.to_ascii_uppercase().as_str() {
            "LOCALAPPDATA" => Some(home.join("AppData/Local").display().to_string()),
            "APPDATA" => Some(home.join("AppData/Roaming").display().to_string()),
            "USERPROFILE" | "HOME" => Some(home.display().to_string()),
            _ => None,
        });
        let Some(rep) = replacement else { break };
        s.replace_range(start..=end, &rep);
    }
    if s == "~" || s.starts_with("~/") || s.starts_with("~\\") {
        let rest = s[1..].trim_start_matches(['/', '\\']);
        return if rest.is_empty() { home.to_path_buf() } else { home.join(rest) };
    }
    let p = PathBuf::from(&s);
    if p.is_absolute() {
        p
    } else {
        home.join(p)
    }
}

/// 替换模板占位符
pub fn subst_vars(text: &str, ctx: &Ctx) -> String {
    let models_json = serde_json::to_string(&ctx.models_enabled).unwrap_or_else(|_| "[]".into());
    let default_model = [&ctx.claude_model, &ctx.codex_model, &ctx.gemini_model]
        .into_iter()
        .map(|s| s.trim())
        .find(|s| !s.is_empty())
        .map(|s| s.to_string())
        .or_else(|| ctx.models_enabled.first().cloned())
        .unwrap_or_default();
    text.replace("{{key}}", &ctx.key)
        .replace("{{base_anthropic}}", &ctx.base_anthropic)
        .replace("{{base_openai}}", &ctx.base_openai)
        .replace("{{provider_name}}", &ctx.provider_name)
        .replace("{{claude_model}}", &ctx.claude_model)
        .replace("{{codex_model}}", &ctx.codex_model)
        .replace("{{codex_wire_api}}", &ctx.codex_wire_api)
        .replace("{{gemini_model}}", &ctx.gemini_model)
        .replace("{{model}}", &default_model)
        .replace("{{models_json}}", &models_json)
        .replace("{{site_base}}", &ctx.site_base)
}

pub fn detect_format(path: &Path, explicit: &str) -> String {
    let e = explicit.trim().to_ascii_lowercase();
    if !e.is_empty() {
        return match e.as_str() {
            "json" | "jsonc" | "json5" => "json".into(),
            "toml" => "toml".into(),
            "yaml" | "yml" => "yaml".into(),
            _ => "text".into(),
        };
    }
    match path.extension().and_then(|x| x.to_str()).unwrap_or("").to_ascii_lowercase().as_str() {
        "json" | "jsonc" | "json5" => "json".into(),
        "toml" => "toml".into(),
        "yaml" | "yml" => "yaml".into(),
        _ => "text".into(),
    }
}

fn parse_json_loose(s: &str) -> Result<Value, String> {
    let t = s.trim();
    if t.is_empty() {
        return Ok(json!({}));
    }
    if let Ok(v) = serde_json::from_str::<Value>(t) {
        return Ok(v);
    }
    let stripped = strip_jsonc(t);
    json5::from_str::<Value>(&stripped).map_err(|e| format!("JSON 解析失败：{e}"))
}

/// 深度合并 JSON：对象按键合并，值为 null 表示删除该键，其余（数组/标量）整体替换
pub fn merge_json(target: &mut Value, patch: &Value) {
    match (target, patch) {
        (Value::Object(t), Value::Object(p)) => {
            for (k, pv) in p {
                if pv.is_null() {
                    t.remove(k);
                } else if let Some(tv) = t.get_mut(k) {
                    merge_json(tv, pv);
                } else {
                    t.insert(k.clone(), pv.clone());
                }
            }
        }
        (t, p) => *t = p.clone(),
    }
}

fn json_to_toml_item(v: &Value) -> Option<Item> {
    match v {
        Value::Null => None,
        Value::Bool(b) => Some(toml_edit::value(*b)),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Some(toml_edit::value(i))
            } else {
                Some(toml_edit::value(n.as_f64().unwrap_or(0.0)))
            }
        }
        Value::String(s) => Some(toml_edit::value(s.clone())),
        Value::Array(arr) => {
            let mut a = toml_edit::Array::new();
            for x in arr {
                if let Some(Item::Value(val)) = json_to_toml_item(x) {
                    a.push(val);
                }
            }
            Some(Item::Value(toml_edit::Value::Array(a)))
        }
        Value::Object(map) => {
            let mut t = Table::new();
            for (k, val) in map {
                if let Some(item) = json_to_toml_item(val) {
                    t.insert(k, item);
                }
            }
            Some(Item::Table(t))
        }
    }
}

fn merge_toml_table(table: &mut Table, patch: &Map<String, Value>) {
    for (k, pv) in patch {
        if pv.is_null() {
            table.remove(k);
            continue;
        }
        if let Value::Object(pobj) = pv {
            let need_new = !table.get(k).map(|i| i.is_table()).unwrap_or(false);
            if need_new {
                if let Some(item) = json_to_toml_item(pv) {
                    table.insert(k, item);
                }
            } else if let Some(t) = table.get_mut(k).and_then(|i| i.as_table_mut()) {
                merge_toml_table(t, pobj);
            }
        } else if let Some(item) = json_to_toml_item(pv) {
            table.insert(k, item);
        }
    }
}

fn toml_val_json(v: &toml_edit::Value) -> Value {
    if let Some(s) = v.as_str() {
        return Value::String(s.to_string());
    }
    if let Some(i) = v.as_integer() {
        return json!(i);
    }
    if let Some(f) = v.as_float() {
        return json!(f);
    }
    if let Some(b) = v.as_bool() {
        return json!(b);
    }
    if let Some(a) = v.as_array() {
        return Value::Array(a.iter().map(toml_val_json).collect());
    }
    if let Some(t) = v.as_inline_table() {
        let mut m = Map::new();
        for (k, val) in t.iter() {
            m.insert(k.to_string(), toml_val_json(val));
        }
        return Value::Object(m);
    }
    Value::String(v.to_string().trim().to_string())
}

fn toml_item_json(item: &Item) -> Value {
    if let Some(t) = item.as_table() {
        let mut m = Map::new();
        for (k, v) in t.iter() {
            m.insert(k.to_string(), toml_item_json(v));
        }
        return Value::Object(m);
    }
    if let Some(v) = item.as_value() {
        return toml_val_json(v);
    }
    Value::Null
}

fn yaml_to_json(y: &serde_yaml::Value) -> Value {
    match y {
        serde_yaml::Value::Null => Value::Null,
        serde_yaml::Value::Bool(b) => json!(b),
        serde_yaml::Value::Number(n) => serde_json::to_value(n).unwrap_or(Value::Null),
        serde_yaml::Value::String(s) => Value::String(s.clone()),
        serde_yaml::Value::Sequence(seq) => Value::Array(seq.iter().map(yaml_to_json).collect()),
        serde_yaml::Value::Mapping(m) => {
            let mut obj = Map::new();
            for (k, v) in m {
                let key = k.as_str().map(|s| s.to_string()).unwrap_or_else(|| serde_yaml::to_string(k).unwrap_or_default());
                obj.insert(key, yaml_to_json(v));
            }
            Value::Object(obj)
        }
        serde_yaml::Value::Tagged(t) => yaml_to_json(&t.value),
    }
}

fn merge_yaml(target: &mut serde_yaml::Value, patch: &serde_yaml::Value) {
    match (target, patch) {
        (serde_yaml::Value::Mapping(t), serde_yaml::Value::Mapping(p)) => {
            for (k, pv) in p {
                if pv.is_null() {
                    t.remove(k);
                } else if let Some(tv) = t.get_mut(k) {
                    merge_yaml(tv, pv);
                } else {
                    t.insert(k.clone(), pv.clone());
                }
            }
        }
        (t, p) => *t = p.clone(),
    }
}

/// 文本 / .env 按 KEY=VALUE 行合并（保留注释与原顺序）
fn merge_text_lines(existing: &str, patch: &str) -> String {
    let mut lines: Vec<String> = existing.lines().map(|s| s.to_string()).collect();
    let mut keys_pos: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for (i, l) in lines.iter().enumerate() {
        let trimmed = l.trim_start();
        if trimmed.starts_with('#') || !trimmed.contains('=') {
            continue;
        }
        let key = trimmed.split('=').next().unwrap_or("").trim().to_string();
        if !key.is_empty() {
            keys_pos.entry(key).or_insert(i);
        }
    }
    for pl in patch.lines() {
        let trimmed = pl.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some((k, _)) = trimmed.split_once('=') {
            let key = k.trim().to_string();
            if let Some(&idx) = keys_pos.get(&key) {
                lines[idx] = pl.to_string();
                continue;
            }
            keys_pos.insert(key, lines.len());
        }
        lines.push(pl.to_string());
    }
    lines.join("\n") + "\n"
}

fn short_repr(v: &Value, key: &str) -> String {
    let raw = match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    let raw = if !key.is_empty() { raw.replace(key, &mask(key)) } else { raw };
    let mut chars = raw.chars();
    let head: String = chars.by_ref().take(120).collect();
    if chars.next().is_some() { format!("{head}…") } else { head }
}

fn is_sensitive_field(field: &str) -> bool {
    let f = field.to_ascii_lowercase();
    f.contains("token") || f.contains("secret") || f.contains("password") || f.contains("api_key") || f.contains("apikey") || f.ends_with(".key") || f == "key"
}

fn fmt_change_val(field: &str, v: Option<&Value>, key: &str) -> String {
    match v {
        None => "（未设置）".into(),
        Some(v) if is_sensitive_field(field) => {
            let s = v.as_str().map(|x| x.to_string()).unwrap_or_else(|| v.to_string());
            mask(&s)
        }
        Some(v) => short_repr(v, key),
    }
}

/// 递归对比 before / after，生成字段级变更表（最多 40 条）
pub fn diff_values(before: Option<&Value>, after: Option<&Value>, prefix: &str, key: &str, out: &mut Vec<FieldChange>) {
    if out.len() >= 40 {
        return;
    }
    match (before, after) {
        (Some(Value::Object(b)), Some(Value::Object(a))) => {
            let mut keys: std::collections::BTreeSet<&String> = b.keys().collect();
            keys.extend(a.keys());
            for k in keys {
                if out.len() >= 40 {
                    break;
                }
                let p = if prefix.is_empty() { k.clone() } else { format!("{prefix}.{k}") };
                diff_values(b.get(k), a.get(k), &p, key, out);
            }
        }
        _ => {
            if before != after {
                let field = if prefix.is_empty() { "内容".to_string() } else { prefix.to_string() };
                let after_s = match after {
                    None => "（已删除）".to_string(),
                    Some(v) => fmt_change_val(prefix, Some(v), key),
                };
                out.push(FieldChange { field, before: fmt_change_val(prefix, before, key), after: after_s });
            }
        }
    }
}

fn mask_text(s: &str, key: &str) -> String {
    if key.is_empty() { s.to_string() } else { s.replace(key, &mask(key)) }
}

struct RenderedFile {
    path: PathBuf,
    content: String,
    format: String,
    merge: bool,
    existed: bool,
    unchanged: bool,
    action: String,
    before_raw: String,
    after_json: Option<Value>,
    before_json: Option<Value>,
}

fn render_rule(home: &Path, ctx: &Ctx, rule: &TargetFileRule) -> Result<RenderedFile, String> {
    if rule.path.trim().is_empty() {
        return Err("写入位置（文件路径）不能为空".into());
    }
    let path = expand_path(home, &rule.path);
    if path.is_dir() {
        return Err(format!("写入位置指向了一个文件夹，请填写具体文件路径：{}", path.display()));
    }
    let format = detect_format(&path, &rule.format);
    let subst = subst_vars(&rule.content, ctx);
    if subst.trim().is_empty() {
        return Err(format!("写入内容不能为空：{}", path.display()));
    }
    let existed = path.is_file();
    let before_raw = if existed { read_opt(&path).unwrap_or_default() } else { String::new() };

    let (content, before_json, after_json) = match (format.as_str(), rule.merge) {
        ("json", false) => {
            let v = parse_json_loose(&subst).map_err(|e| format!("{} 的内容不是合法 JSON：{}", path.display(), e))?;
            if existed {
                if let Ok(bv) = parse_json_loose(&before_raw) {
                    if bv.is_object() && !v.is_object() {
                        return Err(format!("{} 原内容是 JSON 对象，新内容也必须是对象（{{...}}），已拒绝覆盖。", path.display()));
                    }
                }
            }
            let bj = parse_json_loose(&before_raw).ok();
            (subst, bj, Some(v))
        }
        ("json", true) => {
            let mut root = if before_raw.trim().is_empty() {
                Value::Object(Map::new())
            } else {
                parse_json_loose(&before_raw).map_err(|e| format!("原文件 {} 不是合法 JSON，已跳过以免破坏配置：{}", path.display(), e))?
            };
            let patch = parse_json_loose(&subst).map_err(|e| format!("合并片段 JSON 格式错误：{e}"))?;
            merge_json(&mut root, &patch);
            let bj = parse_json_loose(&before_raw).ok();
            let after_json = Some(root.clone());
            let text = serde_json::to_string_pretty(&root).map_err(|e| e.to_string())? + "\n";
            (text, bj, after_json)
        }
        ("toml", false) => {
            let doc = subst.parse::<DocumentMut>().map_err(|e| format!("{} 的内容不是合法 TOML：{}", path.display(), e))?;
            let bj = before_raw.parse::<DocumentMut>().ok().map(|d| toml_item_json(d.as_item()));
            let aj = Some(toml_item_json(doc.as_item()));
            (subst, bj, aj)
        }
        ("toml", true) => {
            let mut doc: DocumentMut = if before_raw.trim().is_empty() {
                DocumentMut::new()
            } else {
                before_raw.parse::<DocumentMut>().map_err(|e| format!("原文件 {} 不是合法 TOML，已跳过：{}", path.display(), e))?
            };
            let patch_doc = subst.parse::<DocumentMut>().map_err(|e| format!("合并片段 TOML 格式错误：{e}"))?;
            let pv = toml_item_json(patch_doc.as_item());
            if let Some(pm) = pv.as_object() {
                merge_toml_table(doc.as_table_mut(), pm);
            }
            let after_json = Some(toml_item_json(doc.as_item()));
            let bj = if before_raw.trim().is_empty() {
                None
            } else {
                before_raw.parse::<DocumentMut>().ok().map(|d| toml_item_json(d.as_item()))
            };
            let mut text = doc.to_string();
            if !text.ends_with('\n') {
                text.push('\n');
            }
            (text, bj, after_json)
        }
        ("yaml", false) => {
            let v: serde_yaml::Value = serde_yaml::from_str(&subst).map_err(|e| format!("{} 的内容不是合法 YAML：{}", path.display(), e))?;
            let bj = serde_yaml::from_str::<serde_yaml::Value>(&before_raw).ok().map(|y| yaml_to_json(&y));
            (subst, bj, Some(yaml_to_json(&v)))
        }
        ("yaml", true) => {
            let mut doc: serde_yaml::Value = if before_raw.trim().is_empty() {
                serde_yaml::Value::Mapping(serde_yaml::Mapping::new())
            } else {
                serde_yaml::from_str(&before_raw).map_err(|e| format!("原文件 {} 不是合法 YAML，已跳过：{}", path.display(), e))?
            };
            let patch: serde_yaml::Value = serde_yaml::from_str(&subst).map_err(|e| format!("合并片段 YAML 格式错误：{e}"))?;
            merge_yaml(&mut doc, &patch);
            let after_json = Some(yaml_to_json(&doc));
            let bj = serde_yaml::from_str::<serde_yaml::Value>(&before_raw).ok().map(|y| yaml_to_json(&y));
            let mut text = serde_yaml::to_string(&doc).map_err(|e| e.to_string())?;
            if let Some(stripped) = text.strip_prefix("---\n") {
                text = stripped.to_string();
            }
            (text, bj, after_json)
        }
        (_, false) => (subst.clone(), None, None),
        (_, true) => {
            let text = merge_text_lines(&before_raw, &subst);
            (text, None, None)
        }
    };

    let unchanged = existed && content == before_raw;
    let action = if unchanged {
        "unchanged"
    } else if existed {
        "modify"
    } else {
        "create"
    };

    Ok(RenderedFile { path, content, format, merge: rule.merge, existed, unchanged, action: action.into(), before_raw, after_json, before_json })
}

fn changes_for(r: &RenderedFile, key: &str) -> Vec<FieldChange> {
    if r.unchanged {
        return Vec::new();
    }
    let mut out = Vec::new();
    match (&r.before_json, &r.after_json) {
        (Some(b), Some(a)) => diff_values(Some(b), Some(a), "", key, &mut out),
        (_, Some(a)) if r.after_json.is_some() && r.format != "text" => {
            diff_values(None, Some(a), "", key, &mut out)
        }
        _ => {}
    }
    if out.is_empty() {
        out.push(FieldChange {
            field: if r.existed { "文件内容".into() } else { "新建文件".into() },
            before: if r.existed { format!("原有文件（{} 字符）", r.before_raw.chars().count()) } else { "（不存在）".into() },
            after: format!("写入新内容（{} 字符）", r.content.chars().count()),
        });
    }
    out
}

fn name_for(id: &str) -> String {
    super::display_name(id)
}

fn hint_for(id: &str) -> Option<String> {
    match id {
        "claude_code" => Some("重新打开 Claude Code（或新开一个终端）后生效。".into()),
        "codex" => Some("彻底退出并重新打开 Codex / Codex++ 后生效。".into()),
        "gemini_cli" => Some("重新打开 Gemini CLI 会话后生效。".into()),
        _ => Some("重启对应的客户端后生效；可通过「导入记录」随时回滚。".into()),
    }
}

pub fn build_override(home: &Path, id: &str, ctx: &Ctx, ov: &TargetOverride) -> AdapterOutput {
    if id == "codebuddy_vs" {
        return super::codebuddy_vs_noop();
    }
    if id == "grok_bot" {
        return super::grok_bot_noop();
    }
    let name = name_for(id);
    if id == super::ccswitch::ID {
        let db = if ov.db_path.trim().is_empty() {
            super::ccswitch::default_db(home)
        } else {
            expand_path(home, &ov.db_path)
        };
        let mut out = super::ccswitch::build_at(db, ctx);
        if out.plan.ok {
            out.plan.warnings.push("正在使用自定义数据库路径。".into());
        }
        return out;
    }

    if ov.files.is_empty() {
        return AdapterOutput::err(id, &name, "自定义写入已开启，但没有任何文件条目；请在「编辑」里添加文件或恢复默认适配器。");
    }

    let mut files = Vec::new();
    let mut writes = Vec::new();
    let mut warnings = vec!["当前使用「自定义写入」规则，未运行内置适配器的额外检查。".to_string()];

    for rule in &ov.files {
        match render_rule(home, ctx, rule) {
            Ok(r) => {
                if r.format != "text" && r.merge {
                    // JSON 合并可能丢失原 JSONC 注释，给出提示
                    if r.format == "json" && r.before_raw.contains("//") {
                        warnings.push(format!("{} 原文件包含注释，JSON 合并写回后注释会丢失（原文件已备份可回滚）。", r.path.display()));
                    }
                }
                let changes = changes_for(&r, &ctx.key);
                let note = Some(format!("自定义规则：{}；格式 {}", if r.merge { "合并到现有文件" } else { "整文件覆盖（含预填的原有配置）" }, r.format));
                files.push(FilePlan { path: r.path.display().to_string(), action: r.action.clone(), changes, note });
                if !r.unchanged {
                    writes.push(WriteJob::File { path: r.path, content: r.content });
                }
            }
            Err(e) => return AdapterOutput::err(id, &name, e),
        }
    }

    AdapterOutput {
        plan: TargetPlan { id: id.into(), name, ok: true, error: None, files, warnings, hint: hint_for(id) },
        writes,
    }
}

pub fn preview_detail(home: &Path, id: &str, ctx: &Ctx, ov: &TargetOverride) -> TargetCustomPreview {
    let name = name_for(id);
    if id == super::ccswitch::ID {
        let out = build_override(home, id, ctx, ov);
        let mut details = Vec::new();
        for job in &out.writes {
            if let WriteJob::CcRows { db, rows } = job {
                let preview_rows: Vec<Value> = rows
                    .iter()
                    .map(|r| {
                        let cfg = serde_json::from_str::<Value>(&r.settings_config).unwrap_or_else(|_| Value::String(r.settings_config.clone()));
                        json!({ "id": r.id, "app_type": r.app_type, "name": r.name, "website_url": r.website_url, "settings_config": cfg })
                    })
                    .collect();
                details.push(CustomFilePreview {
                    path: db.display().to_string(),
                    action: "db".into(),
                    format: "json".into(),
                    merge: true,
                    before: "（将更新 CC Switch 数据库 providers 表中的 evanone-claude / evanone-codex 行；写入前自动备份）".into(),
                    after: mask_text(&serde_json::to_string_pretty(&preview_rows).unwrap_or_default(), &ctx.key),
                });
            }
        }
        if out.plan.ok && details.is_empty() {
            details.push(CustomFilePreview {
                path: if ov.db_path.trim().is_empty() { super::ccswitch::default_db(home).display().to_string() } else { expand_path(home, &ov.db_path).display().to_string() },
                action: "unchanged".into(),
                format: "json".into(),
                merge: true,
                before: "".into(),
                after: "CC Switch 数据库中的 Evanone 配置已经是目标状态，无需修改。".into(),
            });
        }
        return TargetCustomPreview {
            id: id.into(),
            name: name.clone(),
            ok: out.plan.ok,
            error: out.plan.error.clone(),
            files: out.plan.files,
            details,
            warnings: out.plan.warnings,
            hint: out.plan.hint,
        };
    }

    let mut details = Vec::new();
    for rule in &ov.files {
        match render_rule(home, ctx, rule) {
            Ok(r) => details.push(CustomFilePreview {
                path: r.path.display().to_string(),
                action: r.action.clone(),
                format: r.format.clone(),
                merge: r.merge,
                before: mask_text(&r.before_raw, &ctx.key),
                after: mask_text(&r.content, &ctx.key),
            }),
            Err(e) => {
                return TargetCustomPreview {
                    id: id.into(),
                    name: name.clone(),
                    ok: false,
                    error: Some(e),
                    files: vec![],
                    details,
                    warnings: vec![],
                    hint: None,
                };
            }
        }
    }
    let out = build_override(home, id, ctx, ov);
    TargetCustomPreview {
        id: id.into(),
        name,
        ok: out.plan.ok,
        error: out.plan.error,
        files: out.plan.files,
        details,
        warnings: out.plan.warnings,
        hint: out.plan.hint,
    }
}

fn fb(path: String, content: &str, merge: bool) -> TargetFileRule {
    TargetFileRule { path, content: content.trim().to_string(), format: String::new(), merge }
}

/// 适配器无法直接产出可写内容时（如未安装、原文件损坏），给出可编辑的基础模板
fn fallback_rules(home: &Path, id: &str, ctx: &Ctx) -> Vec<TargetFileRule> {
    let models: Vec<Value> = ctx.models_enabled.iter().take(3).map(|m| Value::String(m.clone())).collect();
    let models_v = if models.is_empty() { json!(["gpt-4o"]) } else { Value::Array(models) };
    let provider_json = json!({
        "name": ctx.provider_name,
        "baseUrl": ctx.base_openai,
        "apiKey": "{{key}}",
        "api": "openai-completions",
        "models": models_v
    })
    .to_string();
    match id {
        "claude_code" | "claude_code_vscode" => vec![fb("~/.claude/settings.json".into(), r#"{"env":{"ANTHROPIC_BASE_URL":"{{base_anthropic}}","ANTHROPIC_AUTH_TOKEN":"{{key}}"}}"#, true)],
        "codex" | "codex_desktop" | "codex_vscode" | "codex_plus" => vec![fb(
            "~/.codex/config.toml".into(),
            &format!("model_provider = \"evanone\"\n\n[model_providers.evanone]\nname = \"{}\"\nbase_url = \"{{{{base_openai}}}}\"\nwire_api = \"{{{{codex_wire_api}}}}\"\nrequires_openai_auth = true\n", ctx.provider_name),
            true,
        )],
        "gemini_cli" | "gemini_cli_vscode" => vec![fb("~/.gemini/.env".into(), "GOOGLE_GEMINI_BASE_URL={{base_anthropic}}\nGEMINI_API_KEY={{key}}\n", true)],
        "opencode" | "opencode_vscode" | "opencode_desktop" => vec![fb("~/.config/opencode/opencode.json".into(), &json!({"provider":{"evanone":{"npm":"@ai-sdk/openai-compatible","options":{"baseURL":ctx.base_openai,"apiKey":"{{key}}"}}}}).to_string(), true)],
        "hermes" => vec![fb("%LOCALAPPDATA%\\hermes\\config.yaml".into(), &format!("model:\n  provider: evanone\ncustom_providers:\n  evanone:\n    base_url: {}\n    api_key: \"{{{{key}}}}\"\n", ctx.base_openai), true)],
        "omp" => vec![fb("~/.omp/agent/models.yml".into(), &format!("providers:\n  evanone:\n    baseUrl: {}\n    apiKey: \"{{{{key}}}}\"\n", ctx.base_openai), true)],
        "mcode" => vec![fb("~/.minimax/config.yaml".into(), &format!("custom_provider:\n  evanone:\n    base_url: {}\n    api_key: \"{{{{key}}}}\"\n", ctx.base_openai), true)],
        "kimi" | "kimi_desktop" | "kimi_vscode" => vec![fb("~/.kimi-code/config.toml".into(), &format!("[providers.evanone]\ntype = \"openai_legacy\"\nbase_url = \"{}\"\napi_key = \"{{{{key}}}}\"\n", ctx.base_openai), true)],
        "grok_build" => vec![fb("~/.grok/config.toml".into(), &format!("[model.\"evanone/grok-4\"]\nmodel = \"grok-4\"\nbase_url = \"{}\"\napi_key = \"{{{{key}}}}\"\napi_backend = \"responses\"\n", ctx.base_openai), true)],
        "pi" | "omp_models" => vec![fb("~/.pi/agent/models.json".into(), format!("{{\"providers\":{{\"evanone\":{provider_json}}}}}").as_str(), true)],
        "workbuddy" => vec![fb("~/.workbuddy/models.json".into(), "{\"models\":[]}", false)],
        "codebuddy" | "codebuddy_desktop" | "codebuddy_vscode" | "codebuddy_native" => vec![fb("~/.codebuddy/models.json".into(), "{\"models\":[]}", false)],
        "codebuddy_vs" | "grok_bot" => vec![],
        "openclaw" => vec![fb("~/.openclaw/openclaw.json".into(), &json!({"models":{"providers":{"evanone":{"baseUrl":ctx.base_openai,"apiKey":"{{key}}","api":"openai-completions"}}}}).to_string(), true)],
        "qoder" | "qoder_desktop" => vec![fb("~/.qoder/settings.json".into(), &json!({"providers":{"evanone":{"baseUrl":ctx.base_openai,"apiKey":"{{key}}"}}}).to_string(), true)],
        "qoder_cn" | "qoder_cn_desktop" => vec![fb("~/.qoder-cn/settings.json".into(), &json!({"providers":{"evanone":{"baseUrl":ctx.base_openai,"apiKey":"{{key}}"}}}).to_string(), true)],
        "zcode" => vec![fb("~/.zcode/v2/provider_config.json".into(), &json!({"schemaVersion":1,"providerConfigRules":{"providerRules":{"evanone":{"baseUrl":ctx.base_openai,"apiKey":"{{key}}"}}}}).to_string(), true)],
        "agy" | "agy_desktop" => vec![fb("~/.gemini/config/config.json".into(), &json!({"gateway":{"enabled":true,"url":ctx.base_anthropic}}).to_string(), true)],
        "copilot_cli" => vec![fb("~/.copilot/providers.json".into(), &json!({"providers":{"evanone":{"type":"openai","base_url":ctx.base_openai,"api_key":"{{key}}"}}}).to_string(), true)],
        "qwen_code" | "qwen_code_vscode" => vec![fb("~/.qwen/settings.json".into(), &json!({"modelProviders":{"openai":[{"id":"gpt-4o","baseUrl":ctx.base_openai,"envKey":"EVANONE_CONNECT_API_KEY"}]},"env":{"EVANONE_CONNECT_API_KEY":"{{key}}"},"security":{"auth":{"selectedType":"openai"}}}).to_string(), true)],
        "iflow" => vec![fb("~/.iflow/settings.json".into(), &json!({"selectedAuthType":"openai-compatible","apiKey":"{{key}}","baseUrl":ctx.base_openai,"modelName":"gpt-4o"}).to_string(), true)],
        "crush" => vec![fb("~/.config/crush/crush.json".into(), &json!({"providers":{"evanone":{"type":"openai-compat","base_url":ctx.base_openai,"api_key":"{{key}}","models":[{"id":"gpt-4o","name":"gpt-4o"}]}}}).to_string(), true)],
        "claude_desktop" => vec![fb("~/AppData/Local/Claude-3p/custom-evanone.json".into(), &provider_json, true)],
        _ => vec![fb(home.join("evanone-custom.json").display().to_string(), &provider_json, true)],
    }
}

pub fn draft_for(home: &Path, id: &str, ctx: &Ctx) -> TargetDraft {
    let name = name_for(id);
    if id == "grok_bot" {
        return TargetDraft {
            id: id.into(),
            name,
            files: vec![],
            db_path: String::new(),
            is_ccswitch: false,
            warnings: vec!["Grok Bot 仅支持官方账号登录（凭据存于云端 Vault / Secrets），不支持写入本地第三方 Key / Base URL。".into()],
            note: Some("Grok Bot 没有本地第三方 Key 配置文件，因此不提供可写的 JSON 规则；本工具可正常为它安装、更新、卸载与启动/重启。".into()),
        };
    }
    if id == "codebuddy_vs" {
        return TargetDraft {
            id: id.into(),
            name,
            files: vec![],
            db_path: String::new(),
            is_ccswitch: false,
            warnings: vec!["CodeBuddy Visual Studio 插件仅支持腾讯云官方账号登录，不支持写入第三方 Key / Base URL。".into()],
            note: Some("此插件没有第三方 Key 配置文件，因此不提供可写的 JSON 规则；本工具仍可正常为它安装、更新和卸载。".into()),
        };
    }
    if id == super::ccswitch::ID {
        let db = super::ccswitch::default_db(home).display().to_string();
        return TargetDraft {
            id: id.into(),
            name,
            files: vec![],
            db_path: db,
            is_ccswitch: true,
            warnings: vec![],
            note: Some("CC Switch 写入的是 SQLite 数据库（providers 表），不能按纯文本覆盖。你可以自定义数据库路径，下方预览会展示将写入的 JSON 配置。".into()),
        };
    }

    let out = super::build_builtin(home, id, ctx);
    let mut warnings = out.plan.warnings.clone();
    let mut rules: Vec<TargetFileRule> = Vec::new();
    for job in &out.writes {
        if let WriteJob::File { path, content } = job {
            let fmt = detect_format(path, "");
            let merge = fmt == "text" && path.extension().map(|x| x == "env").unwrap_or(false);
            rules.push(TargetFileRule {
                path: path.display().to_string(),
                content: content.clone(),
                format: fmt,
                merge,
            });
        }
    }

    let mut note = Some("以下内容按当前 Key、接口地址和模型设置预填（已包含原文件里已有的配置）。可直接修改路径或 JSON；修改 Key、接口地址后想重新生成，可点「重新载入默认模板」。".to_string());
    if rules.is_empty() {
        for f in &out.plan.files {
            if f.action == "db" {
                continue;
            }
            let p = PathBuf::from(&f.path);
            let content = read_opt(&p).unwrap_or_default();
            let fmt = detect_format(&p, "");
            rules.push(TargetFileRule { path: f.path.clone(), content, format: fmt, merge: false });
        }
        if !rules.is_empty() {
            note = Some("当前文件内容已与内置适配器的目标状态一致，下方为现有文件全文，可直接修改。".into());
        }
    }
    if rules.is_empty() {
        warnings.push("内置适配器当前未能生成内容，已填入基础模板供你手动修改（默认采用「合并」模式，写入前请预览确认）。".into());
        if let Some(err) = &out.plan.error {
            warnings.push(format!("内置适配器提示：{err}"));
        }
        rules = fallback_rules(home, id, ctx);
    }

    TargetDraft { id: id.into(), name, files: rules, db_path: String::new(), is_ccswitch: false, warnings, note }
}
