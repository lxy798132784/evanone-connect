mod adapters;
mod fsutil;
mod model;
mod net;
mod presets;
mod selfupdate;
mod toolmgr;
#[cfg(test)]
mod tests;

use adapters::{Ctx, WriteJob};
use model::*;
use std::path::PathBuf;
use tauri::Manager;

pub struct AppState {
    pub home: PathBuf,
    pub data_dir: PathBuf,
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn error_plan(id: &str, msg: &str) -> TargetPlan {
    TargetPlan {
        id: id.into(),
        name: adapters::display_name(id),
        ok: false,
        error: Some(msg.into()),
        files: vec![],
        warnings: vec![],
        hint: None,
    }
}

#[tauri::command]
fn detect_targets(state: tauri::State<AppState>) -> Vec<TargetInfo> {
    adapters::detect_all_in(&state.home, Some(&state.data_dir))
}

#[tauri::command]
fn fetch_models(key: String, settings: Settings) -> Result<ModelsResult, String> {
    net::fetch_models(
        &settings.base_openai,
        &settings.base_anthropic,
        &key,
        &settings.models_url,
        &settings.api_format,
    )
}

#[tauri::command]
fn site_login(site: String, user: String, pass: String) -> Result<SiteLogin, String> {
    net::site_login(&site, &user, &pass)
}

/// 用系统默认浏览器打开外部网址（只允许 http/https，避免 WebView 内跳转或执行本地协议）
#[tauri::command]
fn open_external(url: String) -> Result<(), String> {
    open_external_impl(&url)
}

fn open_external_impl(url: &str) -> Result<(), String> {
    let u = url.trim();
    if u.len() > 2048 || u.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("网址不合法".into());
    }
    let rest = u.strip_prefix("https://").or_else(|| u.strip_prefix("http://")).ok_or("只允许打开 http:// 或 https:// 网址")?;
    if rest.is_empty() || rest.starts_with('/') || rest.contains('"') || rest.contains('\\') {
        return Err("网址格式不正确".into());
    }
    #[cfg(target_os = "windows")]
    {
        use std::process::{Command, Stdio};
        Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", u])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("打开浏览器失败：{e}"))?;
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg(u).spawn().map_err(|e| format!("打开浏览器失败：{e}"))?;
        return Ok(());
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open").arg(u).spawn().map_err(|e| format!("打开浏览器失败：{e}"))?;
        return Ok(());
    }
    #[allow(unreachable_code)]
    Err("当前系统不支持打开外部浏览器".into())
}

#[tauri::command]
fn get_target_draft(state: tauri::State<AppState>, id: String, key: String, settings: Settings) -> TargetDraft {
    let ctx = Ctx::from(&key, &settings);
    adapters::custom::draft_for(&state.home, &id, &ctx)
}

#[tauri::command]
fn preview_target_override(
    state: tauri::State<AppState>,
    id: String,
    key: String,
    override_cfg: TargetOverride,
    settings: Settings,
) -> TargetCustomPreview {
    let ctx = Ctx::from(&key, &settings);
    adapters::custom::preview_detail(&state.home, &id, &ctx, &override_cfg)
}

#[tauri::command]
fn app_info(state: tauri::State<AppState>) -> serde_json::Value {
    serde_json::json!({
        "home": state.home.display().to_string(),
        "data_dir": state.data_dir.display().to_string(),
        "version": env!("CARGO_PKG_VERSION"),
    })
}

#[tauri::command]
fn load_settings(state: tauri::State<AppState>) -> Settings {
    load_settings_impl(&state.data_dir)
}

#[tauri::command]
fn save_settings(state: tauri::State<AppState>, settings: Settings) -> Result<(), String> {
    save_settings_impl(&state.data_dir, settings)
}

fn load_settings_impl(data_dir: &std::path::Path) -> Settings {
    let p = data_dir.join("settings.json");
    let mut s: Settings = std::fs::read_to_string(&p)
        .ok()
        .and_then(|raw| serde_json::from_str::<Settings>(&raw).ok())
        .unwrap_or_default();
    if !s.remember_key {
        s.saved_key.clear();
        s.thirdparty_key.clear();
    }
    if !matches!(s.login_mode.as_str(), "account" | "manual" | "thirdparty") {
        s.login_mode = "manual".into();
    }
    // 停用列表只保留仍在模型列表里的项
    let known = s.models.clone();
    s.disabled_models.retain(|m| known.contains(m));
    s
}

fn save_settings_impl(data_dir: &std::path::Path, mut settings: Settings) -> Result<(), String> {
    if !settings.remember_key {
        settings.saved_key.clear();
        settings.thirdparty_key.clear();
    }
    if !matches!(settings.login_mode.as_str(), "account" | "manual" | "thirdparty") {
        settings.login_mode = "manual".into();
    }
    std::fs::create_dir_all(data_dir).map_err(|e| format!("创建数据目录失败：{e}"))?;
    let p = data_dir.join("settings.json");
    fsutil::atomic_write(
        &p,
        &serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())?,
    )
}

/// 选一个真正可写的数据目录：优先 app_data_dir，其次 LocalAppData、用户目录，最后临时目录
fn resolve_data_dir(primary: PathBuf, home: &std::path::Path) -> PathBuf {
    let candidates = [
        primary,
        home.join("AppData").join("Local").join("com.evanone.connect"),
        home.join(".evanone-connect"),
    ];
    for c in candidates.iter() {
        if std::fs::create_dir_all(c).is_err() {
            continue;
        }
        let probe = c.join(".write-probe");
        match std::fs::write(&probe, b"ok") {
            Ok(()) => {
                let _ = std::fs::remove_file(&probe);
                return c.clone();
            }
            Err(_) => continue,
        }
    }
    let fallback = std::env::temp_dir().join("evanone-connect");
    let _ = std::fs::create_dir_all(&fallback);
    fallback
}

#[tauri::command]
fn preview_import(state: tauri::State<AppState>, key: String, settings: Settings, targets: Vec<String>) -> Vec<TargetPlan> {
    let ctx = Ctx::from(&key, &settings);
    if let Some(err) = ctx.validation_error() {
        return targets.iter().map(|t| error_plan(t, &err)).collect();
    }
    targets
        .iter()
        .map(|t| adapters::build(&state.home, t, &ctx).plan)
        .collect()
}

#[tauri::command]
fn apply_import(state: tauri::State<AppState>, key: String, settings: Settings, targets: Vec<String>) -> ApplyResult {
    do_apply(&state, key, settings, targets)
}

fn do_apply(state: &AppState, key: String, settings: Settings, targets: Vec<String>) -> ApplyResult {
    let ctx = Ctx::from(&key, &settings);
    if let Some(err) = ctx.validation_error() {
        return ApplyResult {
            tx_id: String::new(),
            results: targets
                .iter()
                .map(|t| TargetResult {
                    id: t.clone(),
                    name: adapters::display_name(t),
                    ok: false,
                    message: err.clone(),
                    details: vec![],
                })
                .collect(),
            can_rollback: false,
        };
    }

    let tx_id = format!("{}-{}", now_ms(), &uuid::Uuid::new_v4().simple().to_string()[..6]);
    let tx_dir = state.data_dir.join("backups").join(&tx_id);
    let mut entries: Vec<TxEntry> = Vec::new();
    let mut results: Vec<TargetResult> = Vec::new();
    let mut tx_targets: Vec<TxTarget> = Vec::new();

    for tid in &targets {
        let out = adapters::build(&state.home, tid, &ctx);
        let plan = out.plan;
        let name = plan.name.clone();

        if !plan.ok {
            let msg = plan.error.unwrap_or_else(|| "无法生成配置".into());
            results.push(TargetResult {
                id: tid.clone(),
                name: name.clone(),
                ok: false,
                message: msg,
                details: vec![],
            });
            tx_targets.push(TxTarget {
                id: tid.clone(),
                name,
                ok: false,
            });
            continue;
        }

        let mut details: Vec<String> = Vec::new();
        if let Some(h) = &plan.hint {
            details.push(h.clone());
        }
        details.extend(plan.warnings.iter().cloned());

        let mut failed: Option<String> = None;
        let mut written = 0usize;

        for job in out.writes {
            match job {
                WriteJob::File { path, content } => {
                    let existed = path.exists();
                    match fsutil::backup_to(&tx_dir, &path, entries.len()) {
                        Ok(backup_file) => match fsutil::atomic_write(&path, &content) {
                            Ok(()) => {
                                entries.push(TxEntry {
                                    target: tid.clone(),
                                    kind: "file".into(),
                                    path: path.display().to_string(),
                                    existed,
                                    backup_file,
                                    db_undo: None,
                                });
                                written += 1;
                            }
                            Err(e) => {
                                failed = Some(format!("写入 {} 失败：{}", path.display(), e));
                                break;
                            }
                        },
                        Err(e) => {
                            failed = Some(e);
                            break;
                        }
                    }
                }
                WriteJob::CcRows { db, rows } => match adapters::ccswitch::apply_rows(&db, &rows, &tx_dir) {
                    Ok(undo) => {
                        entries.push(TxEntry {
                            target: tid.clone(),
                            kind: "ccswitch".into(),
                            path: db.display().to_string(),
                            existed: true,
                            backup_file: None,
                            db_undo: Some(undo),
                        });
                        written += 1;
                    }
                    Err(e) => {
                        failed = Some(e);
                        break;
                    }
                },
            }
        }

        match failed {
            Some(e) => {
                let msg = if written > 0 {
                    format!("部分写入后失败：{e}（已写入的部分已记录，可回滚）")
                } else {
                    e
                };
                results.push(TargetResult {
                    id: tid.clone(),
                    name: name.clone(),
                    ok: false,
                    message: msg,
                    details,
                });
                tx_targets.push(TxTarget {
                    id: tid.clone(),
                    name,
                    ok: false,
                });
            }
            None => {
                let msg = if written == 0 && plan.files.is_empty() {
                    "未写入任何配置文件（该客户端仅支持官方账号登录，详见下方说明）。".to_string()
                } else if written == 0 {
                    "配置已经是目标状态，无需修改。".to_string()
                } else {
                    format!("已写入 {written} 处配置。")
                };
                results.push(TargetResult {
                    id: tid.clone(),
                    name: name.clone(),
                    ok: true,
                    message: msg,
                    details,
                });
                tx_targets.push(TxTarget {
                    id: tid.clone(),
                    name,
                    ok: true,
                });
            }
        }
    }

    if !entries.is_empty() {
        let manifest = TxManifest {
            id: tx_id.clone(),
            created_at: now_ms(),
            provider_name: ctx.provider_name.clone(),
            key_masked: fsutil::mask(&ctx.key),
            entries: entries.clone(),
            results: tx_targets,
            rolled_back: false,
        };
        let p = state.data_dir.join("transactions").join(format!("{tx_id}.json"));
        if let Ok(raw) = serde_json::to_string_pretty(&manifest) {
            let _ = fsutil::atomic_write(&p, &raw);
        }
    }

    ApplyResult {
        tx_id,
        results,
        can_rollback: !entries.is_empty(),
    }
}

#[tauri::command]
fn rollback_transaction(state: tauri::State<AppState>, tx: String) -> Result<Vec<TargetResult>, String> {
    do_rollback(&state, &tx)
}

fn do_rollback(state: &AppState, tx: &str) -> Result<Vec<TargetResult>, String> {
    let manifest_path = state.data_dir.join("transactions").join(format!("{tx}.json"));
    let raw = std::fs::read_to_string(&manifest_path).map_err(|_| "找不到这次导入的记录".to_string())?;
    let mut m: TxManifest = serde_json::from_str(&raw).map_err(|e| format!("读取导入记录失败：{e}"))?;
    if m.rolled_back {
        return Err("这次导入已经回滚过了".into());
    }
    let tx_dir = state.data_dir.join("backups").join(&m.id);

    // target_id -> (name, ok, message)
    let mut outcomes: Vec<(String, String, bool, String)> = Vec::new();
    for e in m.entries.iter().rev() {
        let res: Result<(), String> = match e.kind.as_str() {
            "file" => {
                let p = PathBuf::from(&e.path);
                if e.existed {
                    let bf = e.backup_file.clone().unwrap_or_default();
                    match std::fs::read_to_string(tx_dir.join(&bf)) {
                        Ok(content) => fsutil::atomic_write(&p, &content),
                        Err(err) => Err(format!("读取备份失败：{err}")),
                    }
                } else if p.exists() {
                    std::fs::remove_file(&p).map_err(|err| format!("删除 {} 失败：{}", p.display(), err))
                } else {
                    Ok(())
                }
            }
            "ccswitch" => match &e.db_undo {
                Some(u) => adapters::ccswitch::undo(&PathBuf::from(&e.path), u),
                None => Ok(()),
            },
            _ => Ok(()),
        };
        if let Some(slot) = outcomes.iter_mut().find(|o| o.0 == e.target) {
            if let Err(err) = res {
                slot.2 = false;
                slot.3 = err;
            }
        } else {
            let name = adapters::display_name(&e.target);
            match res {
                Ok(()) => outcomes.push((e.target.clone(), name, true, String::new())),
                Err(err) => outcomes.push((e.target.clone(), name, false, err)),
            }
        }
    }

    let all_ok = outcomes.iter().all(|o| o.2);
    if all_ok {
        m.rolled_back = true;
        if let Ok(raw) = serde_json::to_string_pretty(&m) {
            let _ = fsutil::atomic_write(&manifest_path, &raw);
        }
    }

    Ok(outcomes
        .into_iter()
        .map(|(id, name, ok, msg)| TargetResult {
            id,
            name,
            ok,
            message: if ok { "已恢复到导入前的状态。".to_string() } else { msg },
            details: vec![],
        })
        .collect())
}

#[tauri::command]
fn list_transactions(state: tauri::State<AppState>) -> Vec<TxMeta> {
    let dir = state.data_dir.join("transactions");
    let mut out: Vec<TxMeta> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.extension().map(|e| e == "json").unwrap_or(false) {
                if let Ok(raw) = std::fs::read_to_string(&p) {
                    if let Ok(m) = serde_json::from_str::<TxManifest>(&raw) {
                        out.push(TxMeta {
                            id: m.id,
                            created_at: m.created_at,
                            provider_name: m.provider_name,
                            key_masked: m.key_masked,
                            rolled_back: m.rolled_back,
                            targets: m.results,
                        });
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    out.truncate(12);
    out
}

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let handle = app.handle();
            let home = handle.path().home_dir().unwrap_or_else(|_| PathBuf::from("."));
            let primary = handle
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| home.join(".evanone-connect"));
            let data_dir = resolve_data_dir(primary, &home);
            app.manage(AppState { home, data_dir });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            detect_targets,
            app_info,
            fetch_models,
            site_login,
            load_settings,
            save_settings,
            preview_import,
            apply_import,
            rollback_transaction,
            list_transactions,
            open_external,
            get_target_draft,
            preview_target_override,
            toolmgr::inspect_tool_install,
            toolmgr::versions::probe_target_versions,
            toolmgr::start_tool_install,
            toolmgr::get_tool_task,
            toolmgr::list_tool_tasks,
            toolmgr::pick_install_dir,
            toolmgr::uninstall_tool_app,
            toolmgr::open_target_location,
            toolmgr::launch::launch_target_app,
            toolmgr::launch::            restart_target_app,
            presets::list_provider_presets,
            selfupdate::check_app_update,
            selfupdate::start_app_update,
            selfupdate::get_app_update_progress
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
