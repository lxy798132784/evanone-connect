//! 卡片版本号批量探测（参考 CC Switch Apps 页）：已安装卡片显示当前版本号，有可用更新时同时展示新版本号。
//! 本机版本复用 DetectCache::detect_local，最新版本复用 fetch_latest_version，更新判定复用 is_remote_newer（含 MSIX 主版本保护）。

use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};

use super::plans::{fetch_latest_version, find_edition, is_remote_newer, version_cmp, DetectCache, LocalInstall, MethodKind};
use super::{load_records, now_ms};
use crate::AppState;

/// 安装/更新成功后把已落盘的新版本记入最新版本缓存，避免卡片仍提示「有新版本（旧目标）」。
pub fn record_installed_latest(app_id: &str, edition_id: &str, version: &str) {
    let v = normalize_ver(version);
    if v.is_empty() {
        return;
    }
    if let Ok(mut map) = LATEST_CACHE.lock() {
        map.insert((app_id.to_string(), edition_id.to_string()), (v, now_ms()));
    }
}

/// 判断安装后探测到的本机版本是否已落盘：已变化（相对更新前），或已达到安装器声明的目标版本。
pub fn local_version_settled(loc_version: &str, before_version: &str, expected_version: &str) -> bool {
    let lv = normalize_ver(loc_version);
    if lv.is_empty() {
        return false;
    }
    let bv = normalize_ver(before_version);
    let ev = normalize_ver(expected_version);
    if !ev.is_empty() && version_cmp(&lv, &ev).is_eq() {
        return true;
    }
    lv != bv
}

/// 最新版本查询缓存有效期：10 分钟（本机版本每次实时探测，不写缓存）
const LATEST_CACHE_TTL_MS: u64 = 10 * 60 * 1000;
/// 并行探测线程数上限：兼顾子进程（--version / PowerShell）与网络请求速度
const PROBE_WORKERS: usize = 6;

static LATEST_CACHE: LazyLock<Mutex<HashMap<(String, String), (String, u64)>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct TargetVersionInfo {
    /// 目标应用卡片 id（44 张独立卡之一）
    pub id: String,
    pub installed: bool,
    pub local_version: String,
    pub latest_version: String,
    pub update_available: bool,
    /// 本次是否已查询过最新版本（仅对已安装卡查询；查询失败时为 false）
    pub latest_checked: bool,
}

/// 归一化版本号：去掉常见的 v/V 前缀，便于比较与展示
pub fn normalize_ver(v: &str) -> String {
    let t = v.trim();
    if (t.starts_with('v') || t.starts_with('V')) && t.chars().nth(1).map(|c| c.is_ascii_digit()).unwrap_or(false) {
        t[1..].trim().to_string()
    } else {
        t.to_string()
    }
}

/// 纯函数：根据本机版本与官方最新版本计算更新提示（未知本机版本时不误报更新）
pub fn compute_version_status(installed: bool, local_version: &str, latest_version: &str, is_msix: bool) -> (String, bool) {
    let lv = normalize_ver(local_version);
    let rv = normalize_ver(latest_version);
    let upd = installed && is_remote_newer(&lv, &rv, is_msix);
    (lv, upd)
}

struct ProbeItem {
    id: String,
    app_id: String,
    edition_id: String,
    installed: bool,
    rec_dirs: Vec<PathBuf>,
}

pub fn probe_target_versions_inner(home: &Path, data_dir: &Path, force_latest: bool, card_ids: Option<&[String]>) -> Vec<TargetVersionInfo> {
    if let Some(ids) = card_ids {
        if ids.is_empty() {
            return Vec::new();
        }
    }
    let targeted = card_ids.is_some();
    let cards = crate::adapters::detect_all_in(home, Some(data_dir));
    let records = load_records(data_dir);
    let mut items: Vec<ProbeItem> = Vec::with_capacity(cards.len());
    for c in cards {
        // 仅探测支持 toolmgr 安装/版本查询的 44 张独立卡
        if c.app_id.is_empty() || find_edition(&c.app_id, &c.edition_id).is_none() {
            continue;
        }
        if let Some(ids) = card_ids {
            if !ids.contains(&c.id) {
                continue;
            }
        }
        let rec_dirs: Vec<PathBuf> = records
            .iter()
            .filter(|r| r.app_id == c.app_id && r.edition_id == c.edition_id && !r.install_dir.is_empty())
            .map(|r| PathBuf::from(&r.install_dir))
            .collect();
        items.push(ProbeItem {
            id: c.id,
            app_id: c.app_id,
            edition_id: c.edition_id,
            installed: c.installed,
            rec_dirs,
        });
    }

    let results: Vec<Mutex<Option<TargetVersionInfo>>> = items.iter().map(|_| Mutex::new(None)).collect();
    let next_idx = AtomicUsize::new(0);
    let cache = Mutex::new(DetectCache::new());

    std::thread::scope(|s| {
        for _ in 0..PROBE_WORKERS {
            s.spawn(|| {
                loop {
                    let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                    if idx >= items.len() {
                        break;
                    }
                    let it = &items[idx];
                    if !it.installed {
                        *results[idx].lock().unwrap() = Some(TargetVersionInfo {
                            id: it.id.clone(),
                            installed: false,
                            local_version: String::new(),
                            latest_version: String::new(),
                            update_available: false,
                            latest_checked: false,
                        });
                        continue;
                    }

                    let Some(ed) = find_edition(&it.app_id, &it.edition_id) else { continue };
                    let is_msix = matches!(ed.method, MethodKind::WingetMsix { .. });

                    // 1) 本机版本：实时探测（Registry / AppX / package.json / --version）
                    let local_ver = {
                        let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
                        guard.detect_local(home, &it.app_id, &ed, &it.rec_dirs).version
                    };

                    // 2) 官方最新版本：优先读缓存（10 分钟 TTL），未命中或强刷时联网查询
                    let key = (it.app_id.clone(), it.edition_id.clone());
                    let mut cached_hit: Option<String> = None;
                    if !force_latest {
                        if let Ok(map) = LATEST_CACHE.lock() {
                            if let Some((v, ts)) = map.get(&key) {
                                // 定向单卡复查优先秒回：缓存未过期即可用；缓存已过期但非强刷且非定向时才联网
                                if targeted || now_ms().saturating_sub(*ts) < LATEST_CACHE_TTL_MS {
                                    cached_hit = Some(v.clone());
                                }
                            }
                        }
                    }
                    let mut latest_checked = false;
                    let latest_ver = if let Some(v) = cached_hit {
                        latest_checked = true;
                        v
                    } else {
                        match fetch_latest_version(home, &it.app_id, &ed, false).ok().flatten() {
                            Some(v) => {
                                let v = v.trim().to_string();
                                if !v.is_empty() {
                                    latest_checked = true;
                                    if let Ok(mut map) = LATEST_CACHE.lock() {
                                        map.insert(key, (v.clone(), now_ms()));
                                    }
                                }
                                v
                            }
                            None => String::new(),
                        }
                    };

                    let (local_norm, update_available) = compute_version_status(true, &local_ver, &latest_ver, is_msix);
                    let latest_norm = normalize_ver(&latest_ver);
                    *results[idx].lock().unwrap() = Some(TargetVersionInfo {
                        id: it.id.clone(),
                        installed: true,
                        local_version: local_norm,
                        latest_version: latest_norm,
                        update_available,
                        latest_checked,
                    });
                }
            });
        }
    });

    results
        .into_iter()
        .filter_map(|m| m.into_inner().unwrap_or(None))
        .collect()
}

#[tauri::command]
pub async fn probe_target_versions(
    state: tauri::State<'_, AppState>,
    force_latest: Option<bool>,
    card_ids: Option<Vec<String>>,
) -> Result<Vec<TargetVersionInfo>, String> {
    let home = state.home.clone();
    let data_dir = state.data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        probe_target_versions_inner(&home, &data_dir, force_latest.unwrap_or(false), card_ids.as_deref())
    })
    .await
    .map_err(|e| format!("版本探测后台任务异常：{e}"))
}

/// 单次读取本机安装：每次新建 DetectCache，避免复用安装前的注册表 / AppX 快照。
pub fn probe_local_once(home: &Path, app_id: &str, ed: &super::plans::EditionSpec, install_root: &Path) -> LocalInstall {
    let dirs: Vec<PathBuf> = if install_root.as_os_str().is_empty() { Vec::new() } else { vec![install_root.to_path_buf()] };
    let mut cache = DetectCache::new();
    cache.detect_local_scoped(home, app_id, ed, &dirs, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_status_respects_unknown_and_msix_rules() {
        assert_eq!(compute_version_status(true, "v1.2.3", "1.2.4", false), ("1.2.3".to_string(), true));
        assert_eq!(compute_version_status(true, "1.2.4", "1.2.4", false), ("1.2.4".to_string(), false));
        assert_eq!(compute_version_status(true, "1.3.0", "1.2.9", false), ("1.3.0".to_string(), false));
        // 本机版本未知时不报有更新
        assert_eq!(compute_version_status(true, "", "1.2.9", false).1, false);
        // 未安装时不报有更新
        assert_eq!(compute_version_status(false, "1.0.0", "2.0.0", false).1, false);
        // MSIX 跨编号体系不误报
        assert_eq!(compute_version_status(true, "1.18.5.0", "26.12.1", true).1, false);
        assert_eq!(compute_version_status(true, "1.18.5.0", "1.19.0.0", true).1, true);
        assert_eq!(normalize_ver("v2.0.29-next"), "2.0.29-next");
        assert_eq!(normalize_ver("Claude 1.2"), "Claude 1.2");
    }

    #[test]
    fn catalog_cards_all_resolve_editions() {
        for t in crate::adapters::detect_all_in(Path::new("C:/nonexistent-home-xyz"), None) {
            assert!(find_edition(&t.app_id, &t.edition_id).is_some(), "card {} ({}/{}) missing edition", t.id, t.app_id, t.edition_id);
        }
    }

    #[test]
    #[ignore]
    fn live_probe_prints_installed_versions_on_this_machine() {
        let home = dirs_home();
        let data = home.join("AppData/Roaming/evanone-connect");
        let out = probe_target_versions_inner(&home, &data, false, None);
        for r in out.iter().filter(|r| r.installed) {
            println!(
                "VER {}: local={} latest={} update={} checked={}",
                r.id, r.local_version, r.latest_version, r.update_available, r.latest_checked
            );
        }
        println!("installed total: {}", out.iter().filter(|r| r.installed).count());
        assert!(out.iter().any(|r| r.installed && !r.local_version.is_empty()));
    }

    #[test]
    #[ignore]
    fn live_grok_bot_winget_latest_version() {
        let ed = find_edition("grok_bot", "desktop").expect("grok_bot/desktop edition");
        let v = fetch_latest_version(&dirs_home(), "grok_bot", &ed, false).expect("fetch ok").expect("some version");
        println!("GrokBot latest from winget-pkgs = {v}");
        assert!(v.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false));
    }

    #[test]
    fn local_version_settled_logic() {
        // 已变成新版本或达到目标版本 → 立即落定，无需额外等待
        assert!(local_version_settled("5.14.0", "5.13.2", "5.14.0"));
        assert!(local_version_settled("v5.14.0", "5.13.2", "5.14.0"));
        assert!(local_version_settled("2.1.9", "2.1.9", "2.1.9")); // 本就已是最新
        // 仍是旧版本或为空 → 尚未落盘，继续短窗口等待
        assert!(!local_version_settled("5.13.2", "5.13.2", "5.14.0"));
        assert!(!local_version_settled("", "5.13.2", "5.14.0"));
        assert!(local_version_settled("1.2.4", "1.2.3", "")); // 无目标版本但本地已变化
    }

    fn dirs_home() -> PathBuf {
        PathBuf::from(std::env::var("USERPROFILE").unwrap_or_else(|_| "C:/Users/19635".into()))
    }
}
