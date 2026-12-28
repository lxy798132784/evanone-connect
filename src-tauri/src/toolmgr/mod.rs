//! 应用一键安装 / 无感更新 / 卸载模块：区分 Desktop 与 CLI、支持自定义目录与后台任务进度轮询。
pub mod launch;
pub mod versions;
pub mod plans;
pub(crate) mod runtime;
mod uninstall;
pub mod plugins;

pub(crate) use runtime::json_http_agent;

use crate::AppState;
use plans::*;
use runtime::*;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/* ------------------------------ 数据结构 ------------------------------ */

#[derive(Clone, Debug, Serialize)]
pub struct EditionStatus {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub method_label: String,
    pub supports_custom_dir: bool,
    pub default_dir: String,
    pub large_download: bool,
    pub note: String,
    pub installed: bool,
    pub local_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub running: bool,
    pub task_status: String,
    pub task_percent: f64,
    pub task_stage: String,
    /// 插件宿主（VS Code / 兼容的 VS 2022）是否就绪；非插件恒为 true
    pub host_ready: bool,
    pub host_info: String,
    /// Visual Studio 插件可选实例列表（含每个实例是否兼容）
    pub vs_instances: Vec<plugins::VsInstanceOption>,
}

#[derive(Clone, Debug, Serialize)]
pub struct InspectResult {
    pub app_id: String,
    pub name: String,
    pub editions: Vec<EditionStatus>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ToolTaskSnapshot {
    pub task_id: String,
    pub app_id: String,
    pub edition_id: String,
    pub edition_label: String,
    pub mode: String,
    pub status: String, // running | done | error
    pub stage: String,
    pub percent: f64,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub logs: Vec<String>,
    pub error: Option<String>,
    pub version_before: String,
    pub version_after: String,
    pub install_dir: String,
    pub started_at: u64,
    pub finished_at: Option<u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct InstallRecord {
    pub app_id: String,
    pub edition_id: String,
    pub method: String,
    pub version: String,
    pub install_dir: String,
    pub bin_path: String,
    pub updated_at: u64,
}

impl Default for InstallRecord {
    fn default() -> Self {
        Self {
            app_id: String::new(),
            edition_id: String::new(),
            method: String::new(),
            version: String::new(),
            install_dir: String::new(),
            bin_path: String::new(),
            updated_at: 0,
        }
    }
}

static TASKS: LazyLock<Mutex<HashMap<String, ToolTaskSnapshot>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static ACTIVE_KEYS: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

fn task_key(app_id: &str, edition_id: &str) -> String {
    format!("{app_id}::{edition_id}")
}

fn load_records(data_dir: &Path) -> Vec<InstallRecord> {
    let p = data_dir.join("tool_installs.json");
    fs::read_to_string(p).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn save_record(data_dir: &Path, rec: InstallRecord) {
    let mut all = load_records(data_dir);
    all.retain(|r| !(r.app_id == rec.app_id && r.edition_id == rec.edition_id));
    all.push(rec);
    fs::create_dir_all(data_dir).ok();
    if let Ok(raw) = serde_json::to_string_pretty(&all) {
        let _ = fs::write(data_dir.join("tool_installs.json"), raw);
    }
}

fn update_task<F: FnOnce(&mut ToolTaskSnapshot)>(task_id: &str, f: F) {
    if let Ok(mut map) = TASKS.lock() {
        if let Some(t) = map.get_mut(task_id) {
            f(t);
            if t.logs.len() > 400 {
                let excess = t.logs.len() - 400;
                t.logs.drain(0..excess);
            }
        }
    }
}

/* ------------------------------ 探测逻辑 ------------------------------ */

fn clean_path_str(p: &Path) -> String {
    let s = p.to_string_lossy().to_string();
    #[cfg(target_os = "windows")]
    { s.replace('/', "\\") }
    #[cfg(not(target_os = "windows"))]
    { s }
}

fn default_dir_with_existing(home: &Path, app_id: &str, ed: &EditionSpec, local: &LocalInstall, recorded_dirs: &[PathBuf]) -> PathBuf {
    // 已安装桌面应用时，默认目录预填实际检测到的安装目录（方便原地更新）
    if local.installed && ed.supports_custom_dir && !local.install_dir.is_empty() {
        let p = PathBuf::from(&local.install_dir);
        // 排除 MSI / WindowsApps 等不适合便携覆盖或不在常规目录的情况之外，都可原地更新
        if !local.install_dir.to_ascii_lowercase().contains("windowsapps") {
            return p;
        }
    }
    if let Some(d) = recorded_dirs.first() {
        return d.clone();
    }
    default_dir_for(home, app_id, ed)
}

fn build_inspect(home: &Path, data_dir: &Path, app_id: &str, edition_id: Option<&str>, mirror: bool) -> Result<InspectResult, String> {
    let specs: Vec<EditionSpec> = editions_for(app_id)
        .into_iter()
        .filter(|ed| edition_id.map(|want| ed.id == want).unwrap_or(true))
        .collect();
    if specs.is_empty() {
        return Err(match edition_id {
            Some(eid) => format!("暂不支持安装该版本：{app_id} / {eid}"),
            None => format!("暂不支持安装该应用：{app_id}"),
        });
    }
    let mut cache = DetectCache::new();
    let records = load_records(data_dir);
    let mut locals: Vec<LocalInstall> = Vec::with_capacity(specs.len());
    for ed in &specs {
        let rec_dirs: Vec<PathBuf> = records
            .iter()
            .filter(|r| r.app_id == app_id && r.edition_id == ed.id && !r.install_dir.is_empty())
            .map(|r| PathBuf::from(&r.install_dir))
            .collect();
        let local = cache.detect_local(home, app_id, ed, &rec_dirs);
        locals.push(local);
    }

    // 并行获取各 edition 的最新版本，避免串行网络请求叠加超时
    let latest_results: Vec<Option<String>> = std::thread::scope(|s| {
        let handles: Vec<_> = specs
            .iter()
            .map(|ed| s.spawn(move || fetch_latest_version(home, app_id, ed, mirror)))
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().ok().and_then(|r| r.ok()).flatten().unwrap_or_default())
            .map(|s| if s.is_empty() { None } else { Some(s) })
            .collect()
    });

    let tasks_map = TASKS.lock().map(|m| m.clone()).unwrap_or_default();
    let mut out = Vec::with_capacity(specs.len());
    for (idx, ed) in specs.iter().enumerate() {
        let local = &locals[idx];
        let rec_dirs: Vec<PathBuf> = records
            .iter()
            .filter(|r| r.app_id == app_id && r.edition_id == ed.id && !r.install_dir.is_empty())
            .map(|r| PathBuf::from(&r.install_dir))
            .collect();
        let default_dir = default_dir_with_existing(home, app_id, ed, local, &rec_dirs);
        let latest_version = latest_results.get(idx).cloned().flatten().unwrap_or_default();
        let is_msix = matches!(ed.method, MethodKind::WingetMsix { .. });
        let update_available = local.installed && !latest_version.is_empty() && is_remote_newer(&local.version, &latest_version, is_msix);

        let running_task = tasks_map
            .values()
            .filter(|t| t.app_id == app_id && t.edition_id == ed.id && t.status == "running")
            .max_by_key(|t| t.started_at);
        let last_task = tasks_map
            .values()
            .filter(|t| t.app_id == app_id && t.edition_id == ed.id)
            .max_by_key(|t| t.started_at);

        let (running, t_status, t_pct, t_stage) = match running_task {
            Some(t) => (true, t.status.clone(), t.percent, t.stage.clone()),
            None => match last_task {
                Some(t) if now_ms().saturating_sub(t.finished_at.unwrap_or(0)) < 60_000 => {
                    (false, t.status.clone(), t.percent, t.stage.clone())
                }
                _ => (false, String::new(), 0.0, String::new()),
            },
        };

        let (host_ready, host_info, vs_instances) = match &ed.method {
            MethodKind::VsCodeExt { .. } => match plugins::locate_code_cmd(home) {
                Some(cc) => (true, format!("宿主已就绪：Visual Studio Code（{}）", cc.display()), Vec::new()),
                None => (false, "未检测到 Visual Studio Code 命令行（code.cmd）。请先安装 Visual Studio Code 后再安装此插件。".to_string(), Vec::new()),
            },
            MethodKind::VsExt { max_vs_major, .. } => {
                let opts = plugins::vs_host_options(*max_vs_major);
                let compat_n = opts.iter().filter(|o| o.compatible).count();
                if compat_n > 0 {
                    let txt = format!("已检测到 {compat_n} 个兼容的 Visual Studio 2022（17.x）实例（共 {} 个 VS 实例）。安装/卸载前请关闭 Visual Studio。", opts.len());
                    (true, txt, opts)
                } else if opts.is_empty() {
                    (false, "未检测到 Visual Studio 实例。此插件仅支持 Visual Studio 2022（17.x），且不支持在 VS Code 中安装。".to_string(), opts)
                } else {
                    (false, "检测到 Visual Studio 实例但均不兼容（本插件仅支持 Visual Studio 2022 17.x，不支持 VS 2026）。可选兼容项已禁用。".to_string(), opts)
                }
            }
            _ => (true, String::new(), Vec::new()),
        };

        out.push(EditionStatus {
            id: ed.id.to_string(),
            label: ed.label.to_string(),
            kind: ed.kind.to_string(),
            method_label: ed.method_label.to_string(),
            supports_custom_dir: ed.supports_custom_dir,
            default_dir: clean_path_str(&default_dir),
            large_download: ed.large_download,
            note: ed.note.to_string(),
            installed: local.installed,
            local_version: local.version.clone(),
            latest_version,
            update_available,
            running,
            task_status: t_status,
            task_percent: t_pct,
            task_stage: t_stage,
            host_ready,
            host_info,
            vs_instances,
        });
    }
    Ok(InspectResult { app_id: app_id.to_string(), name: crate::adapters::display_name(app_id), editions: out })
}

/* ------------------------------ 后台执行 ------------------------------ */

pub fn start_task_inner(
    home: PathBuf,
    data_dir: PathBuf,
    app_id: String,
    edition_id: String,
    dir_input: String,
    mode: String,
    mirror: bool,
) -> Result<ToolTaskSnapshot, String> {
    start_task_with_opts(home, data_dir, app_id, edition_id, dir_input, mode, mirror, None)
}

pub fn start_task_with_opts(
    home: PathBuf,
    data_dir: PathBuf,
    app_id: String,
    edition_id: String,
    dir_input: String,
    mode: String,
    mirror: bool,
    instance_id: Option<String>,
) -> Result<ToolTaskSnapshot, String> {
    let ed = find_edition(&app_id, &edition_id).ok_or_else(|| format!("未知应用或版本选项：{app_id} / {edition_id}"))?;
    match &ed.method {
        MethodKind::VsCodeExt { .. } => {
            if plugins::locate_code_cmd(&home).is_none() {
                return Err("未检测到 Visual Studio Code 命令行（code.cmd），请先安装 VS Code。".into());
            }
        }
        MethodKind::VsExt { max_vs_major, .. } => {
            if plugins::is_devenv_running() {
                return Err("检测到 Visual Studio 正在运行（devenv.exe），请先完全关闭 Visual Studio 后再安装/更新此插件。".into());
            }
            let insts = plugins::list_vs_instances();
            if let Some(iid) = instance_id.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
                let inst = insts.iter().find(|i| i.instance_id == iid).ok_or_else(|| format!("未找到所选 Visual Studio 实例（{iid}），请刷新后重试"))?;
                if !plugins::vs_is_compatible(&inst.version, *max_vs_major) {
                    return Err(format!("所选「{}」不兼容：{}", inst.display_name, plugins::vs_incompat_note(&inst.version, *max_vs_major)));
                }
            } else if !insts.iter().any(|i| plugins::vs_is_compatible(&i.version, *max_vs_major)) {
                return Err("未检测到兼容的 Visual Studio 2022（17.x）实例，本插件不支持 VS 2026 或其他版本。".into());
            }
        }
        _ => {}
    }
    let install_root = if ed.supports_custom_dir {
        if dir_input.trim().is_empty() {
            default_dir_for(&home, &app_id, &ed)
        } else {
            expand_dir_path(&dir_input, &home)?
        }
    } else {
        // 插件（装到宿主扩展目录）或 MSIX 系统目录管理：空目录
        PathBuf::new()
    };
    let initial_place = match &ed.method {
        MethodKind::VsCodeExt { .. } => "VS Code 扩展目录".to_string(),
        MethodKind::VsExt { .. } => "Visual Studio 扩展目录".to_string(),
        _ => "Windows 系统应用目录".to_string(),
    };

    let key = task_key(&app_id, &edition_id);
    {
        let mut active = ACTIVE_KEYS.lock().map_err(|_| "任务锁异常")?;
        if active.contains(&key) {
            return Err(format!("{}（{}）正在安装中，请稍候", crate::adapters::display_name(&app_id), ed.label));
        }
        active.insert(key.clone());
    }

    let task_id = format!("tt-{}-{}", now_ms(), &uuid::Uuid::new_v4().simple().to_string()[..8]);
    let mode_str = if mode == "update" { "update".to_string() } else { "install".to_string() };
    let snapshot = ToolTaskSnapshot {
        task_id: task_id.clone(),
        app_id: app_id.clone(),
        edition_id: edition_id.clone(),
        edition_label: ed.label.to_string(),
        mode: mode_str.clone(),
        status: "running".into(),
        stage: "准备安装环境".into(),
        percent: 1.0,
        downloaded_bytes: 0,
        total_bytes: None,
        logs: vec![],
        error: None,
        version_before: String::new(),
        version_after: String::new(),
        install_dir: if install_root.as_os_str().is_empty() { initial_place } else { install_root.to_string_lossy().to_string() },
        started_at: now_ms(),
        finished_at: None,
    };
    if let Ok(mut map) = TASKS.lock() {
        map.insert(task_id.clone(), snapshot.clone());
        // 防止任务表无限增长：仅保留最近 40 个任务
        if map.len() > 40 {
            let mut finished: Vec<(u64, String)> = map
                .values()
                .filter(|t| t.status != "running")
                .map(|t| (t.finished_at.unwrap_or(0), t.task_id.clone()))
                .collect();
            finished.sort_by_key(|(ts, _)| *ts);
            let remove_n = map.len().saturating_sub(40);
            for (_, id) in finished.into_iter().take(remove_n) {
                map.remove(&id);
            }
        }
    }

    let tid = task_id.clone();
    std::thread::spawn(move || {
        let tmp_dir = data_dir.join("tool-downloads").join(&tid);
        let log_fn = |line: &str| {
            let l = line.trim_end();
            if !l.is_empty() {
                update_task(&tid, |t| t.logs.push(l.to_string()));
            }
        };
        let progress_fn = |stage: &str, percent: f64, d: u64, total: Option<u64>| {
            update_task(&tid, |t| {
                t.stage = stage.to_string();
                t.percent = percent.clamp(0.0, 99.0);
                t.downloaded_bytes = d;
                if total.is_some() {
                    t.total_bytes = total;
                }
            });
        };

        let version_before = {
            let mut cache = DetectCache::new();
            cache.detect_local_scoped(&home, &app_id, &ed, if install_root.as_os_str().is_empty() { &[] } else { std::slice::from_ref(&install_root) }, true).version
        };
        update_task(&tid, |t| {
            t.version_before = version_before.clone();
            t.logs.push(format!("开始{} {}（{}）", if mode_str == "update" { "更新" } else { "安装" }, crate::adapters::display_name(&app_id), ed.label));
            if !install_root.as_os_str().is_empty() {
                t.logs.push(format!("目标目录：{}", install_root.display()));
            }
        });

        let ctx = ExecCtx {
            home: &home,
            data_dir: &data_dir,
            dir: install_root.clone(),
            mirror,
            log: &log_fn,
            progress: &progress_fn,
            instance_id: instance_id.clone(),
            tmp_dir: &tmp_dir,
        };
        let result = execute_install(&ctx, &app_id, &ed);

        // 清理临时下载目录
        fs::remove_dir_all(&tmp_dir).ok();

        match result {
            Ok((ver_from_exec, bin_path)) => {
                // 安装后再探测一次实际版本与真实安装目录（插件目录取宿主扩展目录而非空 install_root）。
                // NSIS / MSIX 偶发安装器主进程先退出、注册表或 AppX 晚几百毫秒~数秒才刷新：
                // 在最多 5 秒预算内短轮询确认本机版本已落盘（一旦变化或达到目标版本立即返回，不拖慢正常情况）。
                let loc = {
                    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
                    let mut cur = versions::probe_local_once(&home, &app_id, &ed, &install_root);
                    let mut attempt = 0u32;
                    while attempt < 8 && std::time::Instant::now() < deadline {
                        if versions::local_version_settled(&cur.version, &version_before, &ver_from_exec) {
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(600));
                        cur = versions::probe_local_once(&home, &app_id, &ed, &install_root);
                        attempt += 1;
                    }
                    cur
                };
                let mut after_ver = ver_from_exec.clone();
                let mut after_dir = if install_root.as_os_str().is_empty() { String::new() } else { install_root.to_string_lossy().to_string() };
                if loc.installed {
                    if !loc.install_dir.is_empty() {
                        after_dir = loc.install_dir.clone();
                    }
                    // 若本机探测值仍停留在更新前的旧版本，而安装器明确安装了新版本，优先采用目标版本而非旧注册表残留
                    let still_before = !version_before.is_empty()
                        && versions::normalize_ver(&loc.version) == versions::normalize_ver(&version_before)
                        && versions::normalize_ver(&ver_from_exec) != versions::normalize_ver(&version_before);
                    if !loc.version.is_empty()
                        && (after_ver.is_empty()
                            || (!still_before
                                && matches!(ed.method,
                                    MethodKind::WingetNsis { .. } | MethodKind::WingetInno { .. } | MethodKind::AntigravityDesktop
                                    | MethodKind::ZcodeDesktop | MethodKind::CcswitchZip | MethodKind::OpenCodeDesktop
                                    |                                     MethodKind::QoderCnInno | MethodKind::CodexPlusSetup | MethodKind::DshNextSetup | MethodKind::DshDesktopSetup
                                    | MethodKind::WingetMsix { .. } | MethodKind::VsCodeExt { .. } | MethodKind::VsExt { .. })))
                    {
                        after_ver = loc.version.clone();
                    }
                }
                let rec_dir = if !after_dir.is_empty() { after_dir.clone() } else { "系统目录".into() };
                save_record(
                    &data_dir,
                    InstallRecord {
                        app_id: app_id.clone(),
                        edition_id: edition_id.clone(),
                        method: ed.method_label.to_string(),
                        version: after_ver.clone(),
                        install_dir: rec_dir,
                        bin_path: bin_path.clone(),
                        updated_at: now_ms(),
                    },
                );
                let item_label = if ed.kind == "plugin" { "插件目录" } else if ed.kind == "desktop" { "安装位置" } else { "可执行文件" };
                update_task(&tid, |t| {
                    t.status = "done".into();
                    t.percent = 100.0;
                    t.stage = "完成".into();
                    if !after_dir.is_empty() {
                        t.install_dir = after_dir;
                    }
                    if !after_ver.is_empty() {
                        t.version_after = after_ver;
                    } else {
                        t.version_after = t.version_before.clone();
                    }
                    t.finished_at = Some(now_ms());
                    t.logs.push("✔ 安装完成".to_string());
                    if !bin_path.is_empty() {
                        t.logs.push(format!("{item_label}：{bin_path}"));
                    }
                });
            }
            Err(e) => {
                update_task(&tid, |t| {
                    t.status = "error".into();
                    t.stage = "安装失败".into();
                    t.error = Some(e.clone());
                    t.finished_at = Some(now_ms());
                    t.logs.push(format!("✘ 安装失败：{e}"));
                });
            }
        }
        if let Ok(mut active) = ACTIVE_KEYS.lock() {
            active.remove(&key);
        }
    });

    Ok(snapshot)
}

/* ------------------------------ 目录选择器 ------------------------------ */

fn pick_folder_blocking(default_dir: &str) -> Result<Option<String>, String> {
    #[cfg(target_os = "windows")]
    {
        let script = format!(
            "$default = {}; Add-Type -AssemblyName System.Windows.Forms | Out-Null; $dlg = New-Object System.Windows.Forms.FolderBrowserDialog; $dlg.Description = '选择安装目录'; $dlg.ShowNewFolderButton = $true; if ($default -and (Test-Path -LiteralPath $default)) {{ $dlg.SelectedPath = $default }}; $owner = New-Object System.Windows.Forms.Form; $owner.TopMost = $true; $owner.StartPosition = 'CenterScreen'; $owner.Size = New-Object System.Drawing.Size(1,1); $owner.Opacity = 0; $owner.ShowInTaskbar = $false; $owner.Show(); $res = $dlg.ShowDialog($owner); $owner.Close(); if ($res -eq [System.Windows.Forms.DialogResult]::OK) {{ Write-Output ('PICKED:' + $dlg.SelectedPath) }}",
            ps_quote_single(default_dir)
        );
        let args = vec![
            "-NoLogo".to_string(),
            "-NoProfile".to_string(),
            "-STA".to_string(),
            "-ExecutionPolicy".to_string(),
            "Bypass".to_string(),
            "-Command".to_string(),
            format!("[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; {script}"),
        ];
        let (code, out) = run_process(&powershell_path(), &args, None, &[], None, Duration::from_secs(300), &|_| {})?;
        if code != 0 {
            return Err(format!("打开文件夹选择窗口失败：{}", out.lines().take(5).collect::<Vec<_>>().join(" ")));
        }
        for line in out.lines().rev() {
            if let Some(p) = line.trim().strip_prefix("PICKED:") {
                if !p.is_empty() {
                    return Ok(Some(p.to_string()));
                }
            }
        }
        Ok(None)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = default_dir;
        Err("当前系统请直接输入安装目录路径".into())
    }
}

/* ------------------------------ Tauri 命令 ------------------------------ */

#[tauri::command]
pub async fn inspect_tool_install(
    state: tauri::State<'_, AppState>,
    app_id: String,
    edition_id: Option<String>,
    mirror: Option<bool>,
) -> Result<InspectResult, String> {
    let home = state.home.clone();
    let data_dir = state.data_dir.clone();
    let app_id_c = app_id.clone();
    tauri::async_runtime::spawn_blocking(move || build_inspect(&home, &data_dir, &app_id_c, edition_id.as_deref(), mirror.unwrap_or(false)))
        .await
        .map_err(|e| format!("后台探测异常：{e}"))?
}

#[tauri::command]
pub async fn uninstall_tool_app(state: tauri::State<'_, AppState>, target_id: String) -> Result<ToolTaskSnapshot, String> {
    let home = state.home.clone();
    let data_dir = state.data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || uninstall::start_uninstall_inner(home, data_dir, target_id))
        .await
        .map_err(|e| format!("后台卸载任务启动异常：{e}"))?
}

fn expand_config_hint_dir(home: &Path, hint: &str) -> Option<PathBuf> {
    let first = hint.split(" + ").next().unwrap_or(hint).trim().trim_matches('"');
    if first.is_empty() {
        return None;
    }
    let local = local_appdata(home);
    let roaming = home.join("AppData/Roaming");
    let mut s = first
        .replace("%LOCALAPPDATA%", &local.to_string_lossy())
        .replace("%APPDATA%", &roaming.to_string_lossy())
        .replace("%USERPROFILE%", &home.to_string_lossy());
    if s == "~" || s.starts_with("~/") || s.starts_with("~\\") {
        s = format!("{}{}", home.display(), &s[1..]);
    }
    if !s.contains('\\') && !s.contains('/') {
        // 例如 ~/.claude.json 或未展开的家目录文件名
        return None;
    }
    let p = PathBuf::from(&s);
    let is_file_like = p.extension().map(|e| {
        let e = e.to_string_lossy().to_ascii_lowercase();
        matches!(e.as_str(), "json" | "toml" | "yaml" | "yml" | "db" | "json5" | "txt") || p.file_name().map(|n| n.to_string_lossy().starts_with(".env")).unwrap_or(false)
    }).unwrap_or(false);
    if is_file_like || p.is_file() {
        p.parent().map(|x| x.to_path_buf())
    } else {
        Some(p)
    }
}

fn open_dir_in_explorer(dir: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::process::{Command, Stdio};
        Command::new("explorer.exe")
            .arg(dir.as_os_str())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("打开资源管理器失败：{e}"))?;
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg(dir).spawn().map_err(|e| format!("打开目录失败：{e}"))?;
        return Ok(());
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open").arg(dir).spawn().map_err(|e| format!("打开目录失败：{e}"))?;
        return Ok(());
    }
    #[allow(unreachable_code)]
    Err("当前系统不支持打开本地目录".into())
}

#[tauri::command]
pub async fn open_target_location(state: tauri::State<'_, AppState>, target_id: String) -> Result<String, String> {
    let home = state.home.clone();
    let data_dir = state.data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let t = crate::adapters::detect_all_in(&home, Some(&data_dir))
            .into_iter()
            .find(|x| x.id == target_id)
            .ok_or_else(|| format!("未知目标卡片：{target_id}"))?;

        let mut candidates: Vec<PathBuf> = Vec::new();
        // MSIX 桌面版优先取系统包安装目录
        if t.kind == "desktop" && matches!(t.id.as_str(), "claude_desktop" | "codex_desktop") {
            if let Some(a) = find_msix_local(&t.app_id, &query_appx_packages()) {
                if !a.install_location.is_empty() {
                    candidates.push(PathBuf::from(a.install_location));
                }
            }
        }
        if !t.install_dir.is_empty() && !t.install_dir.eq_ignore_ascii_case("系统目录") {
            candidates.push(PathBuf::from(&t.install_dir));
        }
        if let Some(cfg_dir) = expand_config_hint_dir(&home, &t.path_hint) {
            candidates.push(cfg_dir);
        }

        for dir in candidates {
            if dir.is_dir() {
                open_dir_in_explorer(&dir)?;
                return Ok(dir.to_string_lossy().to_string());
            }
        }
        if let Some(cfg_dir) = expand_config_hint_dir(&home, &t.path_hint) {
            fs::create_dir_all(&cfg_dir).map_err(|e| format!("创建配置目录失败：{e}"))?;
            open_dir_in_explorer(&cfg_dir)?;
            return Ok(cfg_dir.to_string_lossy().to_string());
        }
        Err("未能定位该应用的本地安装目录或配置目录".into())
    })
    .await
    .map_err(|e| format!("打开目录任务异常：{e}"))?
}

#[tauri::command]
pub fn start_tool_install(
    state: tauri::State<'_, AppState>,
    app_id: String,
    edition_id: String,
    dir: Option<String>,
    mode: Option<String>,
    mirror: Option<bool>,
    instance_id: Option<String>,
) -> Result<ToolTaskSnapshot, String> {
    start_task_with_opts(
        state.home.clone(),
        state.data_dir.clone(),
        app_id,
        edition_id,
        dir.unwrap_or_default(),
        mode.unwrap_or_else(|| "install".into()),
        mirror.unwrap_or(false),
        instance_id,
    )
}

#[tauri::command]
pub fn get_tool_task(task_id: String) -> Option<ToolTaskSnapshot> {
    TASKS.lock().ok().and_then(|m| m.get(&task_id).cloned())
}

/// 返回当前正在运行的任务，以及最近 15 分钟内完成的任务（供卡片状态与完成提醒使用）。
#[tauri::command]
pub fn list_tool_tasks() -> Vec<ToolTaskSnapshot> {
    let now = now_ms();
    let mut out: Vec<ToolTaskSnapshot> = TASKS
        .lock()
        .map(|m| {
            m.values()
                .filter(|t| t.status == "running" || now.saturating_sub(t.finished_at.unwrap_or(0)) < 15 * 60_000)
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    out.sort_by_key(|t| std::cmp::Reverse(t.started_at));
    out.truncate(20);
    out
}

#[tauri::command]
pub async fn pick_install_dir(default_dir: Option<String>) -> Result<Option<String>, String> {
    let def = default_dir.unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || pick_folder_blocking(&def))
        .await
        .map_err(|e| format!("目录选择异常：{e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cmp::Ordering;

    #[test]
    fn catalog_covers_all_20_apps() {
        for id in APP_IDS {
            let eds = editions_for(id);
            assert!(!eds.is_empty(), "app {id} must have at least one edition");
        }
        assert_eq!(APP_IDS.len(), 25);
    }

    #[test]
    fn winget_dir_mapping() {
        assert_eq!(winget_dir_for("Anthropic.Claude"), "a/Anthropic/Claude");
        assert_eq!(winget_dir_for("Tencent.WorkBuddy"), "t/Tencent/WorkBuddy");
        assert_eq!(winget_dir_for("OpenAI.ChatGPT"), "o/OpenAI/ChatGPT");
    }

    #[test]
    fn version_comparison_rules() {
        assert_eq!(version_cmp("2.43.0", "2.43.1"), Ordering::Less);
        assert_eq!(version_cmp("2.43.1-12345", "2.43.1"), Ordering::Less);
        assert!(is_remote_newer("2.43.0", "2.43.1-4643", false));
        assert!(is_remote_newer("26.1218.5643.0", "26.1218.6710.0", true));
        // Claude 本地 1.18xxx 与远端 19.x 编号体系不同，不误报升级
        assert!(!is_remote_newer("1.18286.0.0", "19.39161.7", true));
        assert_eq!(extract_version_token("2.11.0\n").as_deref(), Some("2.11.0"));
        assert_eq!(extract_version_token("2.1.358 (Claude Code)").as_deref(), Some("2.1.358"));
        assert_eq!(extract_version_token("hermes 0.19.0-win").as_deref(), Some("0.19.0-win"));
    }

    #[test]
    fn winget_yaml_installer_selection() {
        let y = r#"
PackageIdentifier: Test.Pkg
PackageVersion: 1.2.3
InstallerType: inno
Installers:
  - Architecture: x64
    Scope: user
    InstallerType: inno
    InstallerUrl: https://example.com/user.exe
    InstallerSha256: ABCD
  - Architecture: x64
    Scope: machine
    InstallerType: inno
    InstallerUrl: https://example.com/machine.exe
  - Architecture: x64
    InstallerType: msix
    InstallerUrl: https://example.com/pkg.msix
"#;
        let (ver, list) = parse_winget_installer_yaml(y, "inno").unwrap();
        assert_eq!(ver, "1.2.3");
        assert_eq!(list.len(), 2);
        let (_, msix) = parse_winget_installer_yaml(y, "msix").unwrap();
        assert_eq!(msix.len(), 1);
    }

    #[test]
    fn winget_yaml_top_level_type_and_msixbundle() {
        // 复刻 OpenAI.ChatGPT 26.1218+ 结构：InstallerType 只在顶层，条目只有 Architecture / URL / Sha256
        let y = r#"
PackageIdentifier: OpenAI.ChatGPT
PackageVersion: 26.1218.6710.0
InstallerType: msix
Installers:
- Architecture: x64
  InstallerUrl: https://example.com/ChatGPT-x64.msix
  InstallerSha256: D98AC5
- Architecture: arm64
  InstallerUrl: https://example.com/ChatGPT-arm64.msix
  InstallerSha256: 4009BD
"#;
        let (ver, list) = parse_winget_installer_yaml(y, "msix").unwrap();
        assert_eq!(ver, "26.1218.6710.0");
        assert_eq!(list.len(), 2);
        let chosen = super::plans::pick_winget_candidate(&list, "x64", "msix").expect("x64 msix should be found");
        assert_eq!(chosen.get("InstallerUrl").and_then(|v| v.as_str()), Some("https://example.com/ChatGPT-x64.msix"));
        assert!(parse_winget_installer_yaml(y, "inno").unwrap().1.is_empty());
        assert!(super::plans::pick_winget_candidate(&list, "arm64", "msix").is_some());

        // msixbundle 也视为 msix 兼容包；条目显式声明 exe 时优先于顶层 msix，不误选
        let y2 = r#"
PackageIdentifier: Demo.Bundle
PackageVersion: 2.0.0
InstallerType: msix
Installers:
- Architecture: neutral
  InstallerType: msixbundle
  InstallerUrl: https://example.com/Demo.msixbundle
- Architecture: x64
  InstallerType: exe
  InstallerUrl: https://example.com/Demo.exe
"#;
        let (_, bundles) = parse_winget_installer_yaml(y2, "msix").unwrap();
        assert_eq!(bundles.len(), 1);
        let b = super::plans::pick_winget_candidate(&bundles, "x64", "msix").unwrap();
        assert_eq!(b.get("InstallerUrl").and_then(|v| v.as_str()), Some("https://example.com/Demo.msixbundle"));
    }

    #[test]
    fn winget_scope_inheritance_arch_preference_and_html_tree() {
        // 顶层 Scope: user（如 Tencent.CodeBuddy）应继承到条目并随 scope 返回
        let y = r#"
PackageIdentifier: Tencent.CodeBuddy
PackageVersion: 1.106.1
InstallerType: inno
Scope: user
Installers:
- Architecture: x64
  InstallerUrl: https://example.com/user.exe
"#;
        let (_, list) = parse_winget_installer_yaml(y, "inno").unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].get("Scope").and_then(|v| v.as_str()), Some("user"));
        let chosen = super::plans::pick_winget_candidate(&list, "x64", "inno").unwrap();
        assert_eq!(chosen.get("Scope").and_then(|v| v.as_str()), Some("user"));

        // neutral 排在前面时也应优先选择精确 x64
        let y2 = r#"
PackageVersion: 1.0.0
InstallerType: nullsoft
Installers:
- Architecture: neutral
  Scope: user
  InstallerUrl: https://example.com/neutral.exe
- Architecture: x64
  Scope: user
  InstallerUrl: https://example.com/x64.exe
"#;
        let (_, list2) = parse_winget_installer_yaml(y2, "nullsoft").unwrap();
        let c2 = super::plans::pick_winget_candidate(&list2, "x64", "nullsoft").unwrap();
        assert_eq!(c2.get("InstallerUrl").and_then(|v| v.as_str()), Some("https://example.com/x64.exe"));

        // HTML 内嵌 embeddedData 解析：忽略父级/兄弟厂商目录与文件条目
        let html = r#"<html><script type="application/json" data-target="react-app.embeddedData">{"payload":{"codeViewTreeRoute":{"tree":{"items":[{"name":"9.99.9","contentType":"directory"},{"name":"1.2.3","contentType":"directory"},{"name":"999.0.0","contentType":"file"}]}}},"codeViewFileTreeLayoutRoute":{"fileTree":{"manifests":{"items":[{"name":"888.0.0","contentType":"directory"}]}}}}</script><div "name":"777.0.0"></div></html>"#;
        let names = super::plans::winget_versions_from_html(html);
        assert_eq!(max_semver(names).as_deref(), Some("9.99.9"));

        // CodeBuddy 原生包下载基址：去掉末尾 /latest 再拼 /download/<ver>
        assert_eq!(
            super::plugins::codebuddy_native_download_base("https://cos.example.com/pkg/releases/latest", "2.192.0"),
            "https://cos.example.com/pkg/releases/download/2.192.0"
        );
        assert_eq!(
            super::plugins::codebuddy_native_download_base("https://cos.example.com/pkg/releases/", "v2.192.0"),
            "https://cos.example.com/pkg/releases/download/2.192.0"
        );
    }

    #[test]
    #[ignore]
    fn live_all_winget_packages_selection() {
        for (pkg, ty) in [
            ("Anthropic.Claude", "msix"),
            ("OpenAI.ChatGPT", "msix"),
            ("Tencent.WorkBuddy", "nullsoft"),
            ("Tencent.CodeBuddy", "inno"),
            ("MoonshotAI.KimiCodeDesktop", "nullsoft"),
            ("Alibaba.QoderIDE", "inno"),
            ("xAI.GrokBot", "nullsoft"),
        ] {
            let w = super::plans::winget_installer(pkg, ty).unwrap_or_else(|e| panic!("{pkg} ({ty}) resolve failed: {e}"));
            println!("{pkg}: ver={} scope={} url={}", w.version, w.scope, w.url);
            assert!(w.url.starts_with("https://"));
        }
        // CodeBuddy 原生包真实 zip 与 checksums 可达性（只读前 4 字节和 checksums 文本）
        let repo = "https://acc-1258344699.cos.accelerate.myqcloud.com/@tencent-ai/codebuddy-code/releases/latest";
        let ver = super::plugins::fetch_codebuddy_native_version().expect("native version");
        let base = super::plugins::codebuddy_native_download_base(repo, &ver);
        let zip_url = format!("{base}/codebuddy-code_Windows_x86_64.zip");
        let agent = super::runtime::http_agent().unwrap();
        let r = agent.get(&zip_url).set("Range", "bytes=0-3").call().expect("native zip reachable");
        assert_eq!(r.status(), 206);
        let sums = super::runtime::get_text(&format!("{base}/checksums.txt"), 15).expect("checksums.txt");
        assert!(super::plans::parse_sha256_for_file(&sums, "codebuddy-code_Windows_x86_64.zip").is_some());
    }

    #[test]
    #[ignore]
    fn live_openai_chatgpt_msix_selection() {
        let w = super::plans::winget_installer("OpenAI.ChatGPT", "msix").expect("resolve OpenAI.ChatGPT msix");
        println!("OpenAI.ChatGPT resolved {} scope={} url={}", w.version, w.scope, w.url);
        assert!(w.url.to_lowercase().contains("x64"));
        assert!(w.url.ends_with(".msix") || w.url.ends_with(".msixbundle"));
    }

    #[test]
    fn parse_download_urls_from_html() {
        let ag = r#"{"url":"https://storage.googleapis.com/antigravity-public/antigravity-hub/2.43.1-999/windows-x64/Antigravity-x64.exe"}"#;
        let (v, u) = antigravity_desktop_link(ag).unwrap();
        assert_eq!(v, "2.43.1-999");
        assert!(u.ends_with("Antigravity-x64.exe"));

        let zc = r#"https://cdn-zcode.z.ai/zcode/electron/releases/4.2.0/windows-x64/ZCode-4.2.0-win-x64.exe" "https://cdn-zcode.z.ai/zcode/electron/releases/4.2.1/windows-x64/ZCode-4.2.1-win-x64.exe""#;
        let (vz, _) = zcode_desktop_link(zc).unwrap();
        assert_eq!(vz, "4.2.1");
    }

    #[test]
    fn expand_dir_validates_and_expands() {
        let home = PathBuf::from("C:\\Users\\test");
        assert_eq!(expand_dir_path("~\\tools\\cli", &home).unwrap(), PathBuf::from("C:\\Users\\test\\tools\\cli"));
        assert!(expand_dir_path("relative\\dir", &home).is_err());
        assert!(expand_dir_path("D:\\bad<name>", &home).is_err());
        assert!(expand_dir_path("   ", &home).is_err());
    }

    #[test]
    #[ignore]
    fn real_network_and_detect_smoke() {
        let home = PathBuf::from(std::env::var("USERPROFILE").unwrap());
        let tmp = std::env::temp_dir().join(format!("evanone-smoke-{}", uuid::Uuid::new_v4()));
        let res = build_inspect(&home, &tmp, "codex", None, false).unwrap();
        for e in &res.editions {
            println!("codex/{}: installed={} local={} latest={} update={} dir={}", e.id, e.installed, e.local_version, e.latest_version, e.update_available, e.default_dir);
        }

        let ag = build_inspect(&home, &tmp, "agy", None, false).unwrap();
        for e in &ag.editions {
            println!("agy/{}: installed={} local={} latest={} update={} dir={}", e.id, e.installed, e.local_version, e.latest_version, e.update_available, e.default_dir);
        }
        let cl = build_inspect(&home, &tmp, "claude_desktop", None, false).unwrap();
        for e in &cl.editions {
            println!("claude_desktop/{}: installed={} local={} latest={} update={}", e.id, e.installed, e.local_version, e.latest_version, e.update_available);
        }
        let mut ok_count = 0;
        let mut total_with_expect = 0;
        std::thread::scope(|s| {
            let home_ref = &home;
            let handles: Vec<_> = APP_IDS.iter().flat_map(|app| editions_for(app).into_iter().map(|ed| (app.to_string(), ed))).map(|(app, ed)| { let h = home_ref; s.spawn(move || {
                let v = fetch_latest_version(h, &app, &ed, false);
                (app, ed.id, ed.method_label, v)
            }) }).collect();
            for h in handles {
                let (app, eid, label, v) = h.join().unwrap();
                if !label.contains("OMP") && !label.contains("脚本") {
                    total_with_expect += 1;
                }
                match v {
                    Ok(Some(ver)) => { println!("LATEST OK  {app}/{eid} = {ver}"); ok_count += 1; }
                    Ok(None) => println!("LATEST N/A {app}/{eid}"),
                    Err(e) => println!("LATEST ERR {app}/{eid} -> {e}"),
                }
            }
        });
        println!("latest resolved count = {ok_count}, expected non-omp ~ {total_with_expect}");
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    #[ignore]
    fn real_isolated_cli_install_smoke() {
        let home = PathBuf::from(std::env::var("USERPROFILE").unwrap());
        let data_dir = std::env::temp_dir().join(format!("evanone-data-test-{}", uuid::Uuid::new_v4()));
        let base_dir = std::env::temp_dir().join(format!("evanone-install-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&base_dir).unwrap();

        // 1) Kimi 原生二进制安装到自定义目录（含空格与中文）
        let kimi_dir = base_dir.join("kimi cli test");
        let t1 = start_task_inner(home.clone(), data_dir.clone(), "kimi".into(), "cli".into(), kimi_dir.to_string_lossy().to_string(), "install".into(), false).unwrap();
        loop {
            std::thread::sleep(Duration::from_millis(500));
            let snap = get_task_for_test(&t1.task_id);
            if snap.status != "running" {
                println!("KIMI status={} ver={} err={:?}", snap.status, snap.version_after, snap.error);
                if snap.status == "error" { for l in snap.logs.iter().rev().take(20) { println!("  log: {l}"); } }
                break;
            }
        }
        let kimi_exe = kimi_dir.join("kimi.exe");
        let kimi_exists = kimi_exe.is_file();
        let (kc, kout) = if kimi_exists { run_process(&kimi_exe, &["--version".to_string()], None, &[], None, Duration::from_secs(20), &|_| {}).unwrap_or((-1, String::new())) } else { (-1, String::new()) };
        println!("installed kimi --version: code={kc} out={}", kout.trim());

        // 2) Npm Pi 安装（触发便携 Node 下载 + npm --prefix）
        let pi_dir = base_dir.join("pi-cli");
        let t2 = start_task_inner(home.clone(), data_dir.clone(), "pi".into(), "cli".into(), pi_dir.to_string_lossy().to_string(), "install".into(), true).unwrap();
        loop {
            std::thread::sleep(Duration::from_millis(1000));
            let snap = get_task_for_test(&t2.task_id);
            if snap.status != "running" {
                println!("PI status={} ver={} err={:?}", snap.status, snap.version_after, snap.error);
                if snap.status == "error" { for l in snap.logs.iter().rev().take(30) { println!("  log: {l}"); } }
                break;
            }
        }
        let ver_info = find_bin_in_dir(&pi_dir, "", "pi").map(|b| query_bin_version(&b, &home).unwrap_or_default()).unwrap_or_default();
        println!("installed pi --version: {ver_info}");
        assert!(!ver_info.is_empty());

        // 清理 User PATH 中本次测试添加的目录（pi_dir、kimi_dir 与托管 Node 目录）
        let managed_node_str = managed_node_dir(&data_dir).to_string_lossy().to_string();
        let clean_ps = format!(
            "$p = [Environment]::GetEnvironmentVariable('Path', 'User'); $bad = @({}, {}, {}); $parts = $p -split ';' | Where-Object {{ $s = $_.TrimEnd('\\'); -not ($bad | Where-Object {{ $s -ieq $_.TrimEnd('\\') }}) }}; [Environment]::SetEnvironmentVariable('Path', ($parts -join ';'), 'User'); Write-Output 'CLEANED'",
            ps_quote_single(&pi_dir.to_string_lossy()),
            ps_quote_single(&kimi_dir.to_string_lossy()),
            ps_quote_single(&managed_node_str)
        );
        let _ = run_ps_snippet(&clean_ps, Duration::from_secs(20));
        let _ = fs::remove_dir_all(&base_dir);
        let _ = fs::remove_dir_all(&data_dir);
        println!("cleanup done");
        assert!(kimi_exists && kc == 0, "kimi install failed");
        assert!(!ver_info.is_empty(), "pi version query failed");
    }

    fn get_task_for_test(id: &str) -> ToolTaskSnapshot {
        TASKS.lock().unwrap().get(id).unwrap().clone()
    }

    #[test]
    fn ps_script_arg_keeps_named_switches_unquoted() {
        assert_eq!(super::runtime::ps_script_arg("-Binary"), "-Binary");
        assert_eq!(super::runtime::ps_script_arg("-NonInteractive"), "-NonInteractive");
        assert_eq!(super::runtime::ps_script_arg("C:\\My Dir\\a.ps1"), "'C:\\My Dir\\a.ps1'");
        assert_eq!(super::runtime::ps_script_arg("-1"), "'-1'");
    }

    #[test]
    fn msix_install_script_uses_path_with_wildcard_escape() {
        let s = plans::msix_install_script(r"C:\Users\a[1]\ChatGPT-x64.msix");
        assert!(s.contains("Add-AppxPackage -Path 'C:\\Users\\a`[1`]\\ChatGPT-x64.msix'"), "{s}");
        assert!(!s.contains("-LiteralPath"), "{s}");
        assert!(s.contains("-ForceApplicationShutdown"), "{s}");
    }

    #[test]
    fn npm_shim_entry_parser_works() {
        let shim = r#"@IF EXIST "%~dp0\node.exe" ( "%~dp0\node.exe" "%~dp0\node_modules\@earendil-works\pi-coding-agent\dist\bundle\cli.js" %* )"#;
        assert_eq!(extract_npm_entry_from_shim(shim).as_deref(), Some("node_modules/@earendil-works/pi-coding-agent/dist/bundle/cli.js"));
    }
}
