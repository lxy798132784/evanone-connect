use super::{claude, codex, AdapterOutput, CcRow, Ctx, WriteJob, SLUG};
use crate::model::{FieldChange, FilePlan, TargetPlan};
use rusqlite::types::Value as SqlValue;
use rusqlite::{params, params_from_iter, Connection};
use serde_json::{json, Map, Value};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub const ID: &str = "ccswitch";
pub const NAME: &str = "CC Switch";
pub const DESC: &str = "把 Evanone 写入 CC Switch 的供应商列表（Claude + Codex 两组），在 CC Switch 里点启用";
pub const HINT: &str = "打开 CC Switch，在 Claude / Codex 分组里选择 Evanone 并启用；如果它本来就在运行，请先退出再重新打开。";

const REQUIRED_COLS: &[&str] = &[
    "id",
    "app_type",
    "name",
    "settings_config",
    "website_url",
    "category",
    "created_at",
    "sort_index",
    "notes",
    "icon",
    "icon_color",
    "meta",
    "is_current",
    "in_failover_queue",
    "cost_multiplier",
    "limit_daily_usd",
    "limit_monthly_usd",
    "provider_type",
];

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn open(db: &Path) -> Result<Connection, String> {
    let conn = Connection::open(db).map_err(|e| format!("打开 CC Switch 数据库失败：{e}"))?;
    conn.busy_timeout(std::time::Duration::from_millis(4000))
        .map_err(|e| format!("设置数据库超时失败：{e}"))?;
    Ok(conn)
}

fn ensure_schema(conn: &Connection) -> Result<(), String> {
    let mut stmt = conn
        .prepare("PRAGMA table_info(providers)")
        .map_err(|e| format!("读取 CC Switch 数据库失败：{e}"))?;
    let cols: Vec<String> = stmt
        .query_map([], |r| r.get::<_, String>(1))
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();
    if cols.is_empty() {
        return Err("CC Switch 数据库里没有 providers 表（版本可能不兼容），已跳过。".into());
    }
    let missing: Vec<&str> = REQUIRED_COLS.iter().filter(|c| !cols.iter().any(|x| x == *c)).cloned().collect();
    if !missing.is_empty() {
        return Err(format!(
            "CC Switch 数据库结构与预期不一致（缺少字段：{}），可能版本已更新。已跳过以免写坏数据；可先在 CC Switch 里手动添加。",
            missing.join("、")
        ));
    }
    Ok(())
}

fn sql_to_json(v: SqlValue) -> Value {
    match v {
        SqlValue::Null => Value::Null,
        SqlValue::Integer(i) => json!(i),
        SqlValue::Real(f) => json!(f),
        SqlValue::Text(s) => Value::String(s),
        SqlValue::Blob(b) => Value::String(format!("<blob:{}>", b.len())),
    }
}

fn json_to_sql(v: &Value) -> SqlValue {
    match v {
        Value::Null => SqlValue::Null,
        Value::Bool(b) => SqlValue::Integer(if *b { 1 } else { 0 }),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                SqlValue::Integer(i)
            } else {
                SqlValue::Real(n.as_f64().unwrap_or(0.0))
            }
        }
        Value::String(s) => SqlValue::Text(s.clone()),
        other => SqlValue::Text(other.to_string()),
    }
}

fn fetch_row(conn: &Connection, id: &str, app_type: &str) -> Result<Option<Value>, String> {
    let mut stmt = conn
        .prepare("SELECT * FROM providers WHERE id = ?1 AND app_type = ?2")
        .map_err(|e| format!("查询 CC Switch 供应商失败：{e}"))?;
    let col_names: Vec<String> = stmt.column_names().iter().map(|s| s.to_string()).collect();
    let mut rows = stmt
        .query(params![id, app_type])
        .map_err(|e| format!("查询 CC Switch 供应商失败：{e}"))?;
    match rows.next().map_err(|e| e.to_string())? {
        Some(r) => {
            let mut obj = Map::new();
            for (i, name) in col_names.iter().enumerate() {
                let v: SqlValue = r.get(i).map_err(|e| e.to_string())?;
                obj.insert(name.clone(), sql_to_json(v));
            }
            Ok(Some(Value::Object(obj)))
        }
        None => Ok(None),
    }
}

fn next_sort_index(conn: &Connection, app_type: &str) -> i64 {
    conn.query_row(
        "SELECT COALESCE(MAX(sort_index), 0) + 1 FROM providers WHERE app_type = ?1",
        params![app_type],
        |r| r.get::<_, Option<i64>>(0),
    )
    .ok()
    .flatten()
    .unwrap_or(1)
}

#[cfg(windows)]
fn is_running(image: &str) -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let out = std::process::Command::new("tasklist")
        .args(["/FI", &format!("IMAGENAME eq {image}"), "/NH"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    match out {
        Ok(o) => String::from_utf8_lossy(&o.stdout).to_lowercase().contains(&image.to_lowercase()),
        Err(_) => false,
    }
}

#[cfg(not(windows))]
fn is_running(_image: &str) -> bool {
    false
}

fn plan_row(conn: &Connection, row: &CcRow, label: &str, changes: &mut Vec<FieldChange>) -> Result<(), String> {
    let existing = fetch_row(conn, &row.id, &row.app_type)?;
    let field = format!("providers[{}]", row.id);
    match existing {
        Some(old) => {
            let same_name = old.get("name").and_then(|v| v.as_str()) == Some(row.name.as_str());
            let same_cfg = old.get("settings_config").and_then(|v| v.as_str()) == Some(row.settings_config.as_str());
            if same_name && same_cfg {
                return Ok(());
            }
            changes.push(FieldChange {
                field,
                before: format!("已存在（{}）", old.get("name").and_then(|v| v.as_str()).unwrap_or("未命名")),
                after: format!("更新为 {}（{label}）", row.name),
            });
        }
        None => changes.push(FieldChange {
            field,
            before: "（不存在）".into(),
            after: format!("新增 {}（{label}）", row.name),
        }),
    }
    Ok(())
}

pub fn default_db(home: &Path) -> std::path::PathBuf {
    home.join(".cc-switch").join("cc-switch.db")
}

pub fn build(home: &Path, ctx: &Ctx) -> AdapterOutput {
    build_at(default_db(home), ctx)
}

pub fn build_at(db: std::path::PathBuf, ctx: &Ctx) -> AdapterOutput {
    if !db.is_file() {
        return AdapterOutput::err(
            ID,
            NAME,
            format!("未找到 CC Switch 的数据库（{}）。请先安装并启动一次 CC Switch，或填写正确的数据库路径。", db.display()),
        );
    }
    let mut warnings: Vec<String> = Vec::new();
    if is_running("cc-switch.exe") {
        warnings.push("检测到 CC Switch 正在运行：导入后请重启 CC Switch，新的供应商才会出现。".into());
    }
    let conn = match open(&db) {
        Ok(c) => c,
        Err(e) => return AdapterOutput::err(ID, NAME, e),
    };
    if let Err(e) = ensure_schema(&conn) {
        return AdapterOutput::err(ID, NAME, e);
    }

    let mut env_map = Map::new();
    for (k, v) in claude::desired_env(ctx) {
        env_map.insert(k, Value::String(v));
    }
    let claude_cfg = json!({ "env": Value::Object(env_map) }).to_string();
    let row_claude = CcRow {
        id: format!("{SLUG}-claude"),
        app_type: "claude".into(),
        name: ctx.provider_name.clone(),
        settings_config: claude_cfg,
        meta: "{}".into(),
        website_url: "https://evanone.com".into(),
    };

    let codex_cfg = json!({
        "auth": { "OPENAI_API_KEY": ctx.key },
        "config": codex::provider_toml(ctx)
    })
    .to_string();
    let row_codex = CcRow {
        id: format!("{SLUG}-codex"),
        app_type: "codex".into(),
        name: ctx.provider_name.clone(),
        settings_config: codex_cfg,
        meta: "{}".into(),
        website_url: "https://evanone.com".into(),
    };

    let mut changes: Vec<FieldChange> = Vec::new();
    for (row, label) in [(&row_claude, "Claude Code 分组"), (&row_codex, "Codex 分组")] {
        if let Err(e) = plan_row(&conn, row, label, &mut changes) {
            return AdapterOutput::err(ID, NAME, e);
        }
    }

    let action = if changes.is_empty() { "unchanged" } else { "db" };
    let plan = TargetPlan {
        id: ID.into(),
        name: NAME.into(),
        ok: true,
        error: None,
        files: vec![FilePlan {
            path: db.display().to_string(),
            action: action.into(),
            changes,
            note: Some("写入位置：CC Switch 数据库的 providers 表（evanone-claude / evanone-codex）".into()),
        }],
        warnings,
        hint: Some(HINT.into()),
    };
    let writes = if action == "unchanged" {
        vec![]
    } else {
        vec![WriteJob::CcRows { db, rows: vec![row_claude, row_codex] }]
    };
    AdapterOutput { plan, writes }
}

/// 写入（或更新）供应商行；返回用于回滚的 undo 数据
pub fn apply_rows(db: &Path, rows: &[CcRow], tx_dir: &Path) -> Result<Value, String> {
    let conn = open(db)?;
    ensure_schema(&conn)?;

    // 尽力做一份数据库快照（只读备份，主要供人工兜底）
    let _ = std::fs::create_dir_all(tx_dir);
    let snap = tx_dir.join(format!("cc-switch-{}-{}.db", SLUG, now_ms()));
    let _ = conn.execute("VACUUM INTO ?1", params![snap.to_string_lossy().to_string()]);

    let tx = conn.unchecked_transaction().map_err(|e| format!("开启数据库事务失败：{e}"))?;
    let mut old_rows: Vec<Value> = Vec::new();
    let mut deleted: Vec<Value> = Vec::new();

    for row in rows {
        match fetch_row(&tx, &row.id, &row.app_type)? {
            Some(old) => {
                tx.execute(
                    "UPDATE providers SET name = ?1, settings_config = ?2, meta = ?3, website_url = ?4 WHERE id = ?5 AND app_type = ?6",
                    params![row.name, row.settings_config, row.meta, row.website_url, row.id, row.app_type],
                )
                .map_err(|e| format!("更新 CC Switch 供应商失败：{e}"))?;
                old_rows.push(old);
            }
            None => {
                let sort_index = next_sort_index(&tx, &row.app_type);
                tx.execute(
                    "INSERT INTO providers (id, app_type, name, settings_config, website_url, category, created_at, sort_index, notes, icon, icon_color, meta, is_current, in_failover_queue, cost_multiplier, limit_daily_usd, limit_monthly_usd, provider_type) \
                     VALUES (?1, ?2, ?3, ?4, ?5, NULL, ?6, ?7, NULL, NULL, NULL, ?8, 0, 0, '1.0', NULL, NULL, NULL)",
                    params![
                        row.id,
                        row.app_type,
                        row.name,
                        row.settings_config,
                        row.website_url,
                        now_ms() as i64,
                        sort_index,
                        row.meta
                    ],
                )
                .map_err(|e| format!("写入 CC Switch 供应商失败：{e}"))?;
                deleted.push(json!({ "id": row.id, "app_type": row.app_type }));
            }
        }
    }
    tx.commit().map_err(|e| format!("提交 CC Switch 数据库事务失败：{e}"))?;
    Ok(json!({ "old_rows": old_rows, "deleted": deleted }))
}

/// 按 undo 数据撤销一次写入
pub fn undo(db: &Path, undo: &Value) -> Result<(), String> {
    let conn = open(db)?;
    ensure_schema(&conn)?;

    if let Some(old_rows) = undo.get("old_rows").and_then(|v| v.as_array()) {
        for row in old_rows {
            let Some(obj) = row.as_object() else { continue };
            let cols: Vec<&String> = obj.keys().collect();
            let placeholders: Vec<String> = (1..=cols.len()).map(|i| format!("?{i}")).collect();
            let sql = format!(
                "INSERT OR REPLACE INTO providers ({}) VALUES ({})",
                cols.iter().map(|c| format!("\"{c}\"")).collect::<Vec<_>>().join(","),
                placeholders.join(",")
            );
            let vals: Vec<SqlValue> = cols.iter().map(|c| json_to_sql(&obj[*c])).collect();
            conn.execute(&sql, params_from_iter(vals))
                .map_err(|e| format!("恢复 CC Switch 旧数据失败：{e}"))?;
        }
    }
    if let Some(list) = undo.get("deleted").and_then(|v| v.as_array()) {
        for it in list {
            let id = it.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let at = it.get("app_type").and_then(|v| v.as_str()).unwrap_or("");
            conn.execute("DELETE FROM providers WHERE id = ?1 AND app_type = ?2", params![id, at])
                .map_err(|e| format!("删除 CC Switch 供应商失败：{e}"))?;
        }
    }
    Ok(())
}

