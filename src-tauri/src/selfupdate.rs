//! Evanone Connect 自身的版本号读取、GitHub 最新 Release 检查与无感升级（下载 NSIS -> 静默覆盖安装 -> 自动重启）。
use crate::toolmgr::runtime::{download_to_file, get_text, http_agent, HashExpect};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

const REPO: &str = "lxy798132784/evanone-connect";

#[derive(Clone, Debug, Serialize)]
pub struct AppUpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub tag: String,
    pub download_url: String,
    pub release_page_url: String,
    pub release_notes: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct AppUpdateProgress {
    pub status: String, // idle | running | installing | done | error
    pub percent: f64,
    pub stage: String,
    pub message: String,
}

impl Default for AppUpdateProgress {
    fn default() -> Self {
        Self {
            status: "idle".into(),
            percent: 0.0,
            stage: String::new(),
            message: String::new(),
        }
    }
}

fn progress_cell() -> &'static Mutex<AppUpdateProgress> {
    static CELL: OnceLock<Mutex<AppUpdateProgress>> = OnceLock::new();
    CELL.get_or_init(|| Mutex::new(AppUpdateProgress::default()))
}

fn set_progress(status: &str, percent: f64, stage: impl Into<String>, message: impl Into<String>) {
    if let Ok(mut g) = progress_cell().lock() {
        g.status = status.to_string();
        g.percent = percent.clamp(0.0, 100.0);
        g.stage = stage.into();
        g.message = message.into();
    }
}

pub fn version_parts(v: &str) -> Vec<u64> {
    let core = v.trim().trim_start_matches('v').split(['-', '+']).next().unwrap_or("");
    core.split('.').map(|p| p.trim().parse::<u64>().unwrap_or(0)).collect()
}

pub fn is_newer_version(latest: &str, current: &str) -> bool {
    let a = version_parts(latest);
    let b = version_parts(current);
    let n = a.len().max(b.len());
    for i in 0..n {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        if x != y {
            return x > y;
        }
    }
    false
}

/// 从 `<hash>  <filename>` 或 `*<filename>` 格式的 SHA256SUMS.txt 中查找目标文件哈希。
pub fn sha256_for_asset(sums: &str, asset_name: &str) -> Option<String> {
    for line in sums.lines() {
        let hash = match line.split_whitespace().next() {
            Some(h) => h,
            None => continue,
        };
        let after_hash = line.get(hash.len()..).unwrap_or("").trim();
        let fname = after_hash.trim_start_matches('*');
        if fname == asset_name && hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()) {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

/// 从 CHANGELOG.md 中提取 `## vX.Y.Z` 到下一个二级/一级标题之间的内容。
pub fn parse_changelog_section(md: &str, version: &str) -> String {
    let want = version.trim().trim_start_matches('v');
    let mut in_target = false;
    let mut out: Vec<&str> = Vec::new();
    for line in md.lines() {
        let t = line.trim_end();
        if t.starts_with("## ") || t.starts_with("# ") {
            if in_target {
                break;
            }
            let head_body = t.trim_start_matches('#').trim();
            let first_tok = head_body.split_whitespace().next().unwrap_or("").trim_start_matches('v');
            if first_tok == want {
                in_target = true;
            }
            continue;
        }
        if in_target {
            out.push(t);
        }
    }
    out.join("\n").trim().to_string()
}

fn fetch_release_notes(tag: &str, ver: &str) -> String {
    // 首选 tag 上的 CHANGELOG.md（raw.githubusercontent 无 API 限流，且为纯 Markdown 纯文本；404 不重试直接走备选）
    if let Ok(agent) = http_agent() {
        let raw_url = format!("https://raw.githubusercontent.com/{REPO}/{tag}/CHANGELOG.md");
        if let Ok(resp) = agent.get(&raw_url).timeout(Duration::from_secs(12)).call() {
            if (200..300).contains(&resp.status()) {
                if let Ok(md) = resp.into_string() {
                    let sec = parse_changelog_section(&md, ver);
                    if !sec.is_empty() {
                        return sec;
                    }
                }
            }
        }
    }
    // 备选：GitHub Release 正文（JSON API，60 次/小时未认证额度足够本机少量检查）
    let api = format!("https://api.github.com/repos/{REPO}/releases/tags/{tag}");
    if let Ok(agent) = http_agent() {
        if let Ok(resp) = agent.get(&api).set("Accept", "application/vnd.github+json").timeout(Duration::from_secs(12)).call() {
            if let Ok(val) = resp.into_json::<serde_json::Value>() {
                if let Some(body) = val.get("body").and_then(|b| b.as_str()) {
                    let cleaned = strip_html_comments(body).trim().to_string();
                    if !cleaned.is_empty() {
                        return cleaned;
                    }
                }
            }
        }
    }
    format!("- 版本 v{ver} 的详细条目暂未拉取到，可点击下方「查看完整更新说明」在 GitHub 查看。")
}

fn strip_html_comments(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(pos) = rest.find("<!--") {
        out.push_str(&rest[..pos]);
        match rest[pos..].find("-->") {
            Some(end) => rest = &rest[pos + end + 3..],
            None => {
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    out
}

fn fetch_latest_info_inner() -> Result<AppUpdateInfo, String> {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let page = format!("https://github.com/{REPO}/releases/latest");
    let agent = http_agent()?;
    let mut last_err = String::new();
    for attempt in 0..2 {
        match agent.get(&page).timeout(Duration::from_secs(20)).call() {
            Ok(resp) => {
                let final_url = resp.get_url().to_string();
                let pos = match final_url.find("/releases/tag/") {
                    Some(p) => p,
                    None => {
                        last_err = format!("未能从 Release 跳转地址解析版本号：{final_url}");
                        continue;
                    }
                };
                let repo_base = &final_url[..pos];
                let tag = final_url[pos + "/releases/tag/".len()..]
                    .split(['?', '#'])
                    .next()
                    .unwrap_or("")
                    .trim_end_matches('/')
                    .to_string();
                if tag.is_empty() {
                    last_err = format!("跳转地址中 tag 为空：{final_url}");
                    continue;
                }
                let ver = tag.trim_start_matches('v').to_string();
                let asset_name = format!("Evanone.Connect_{ver}_x64-setup.exe");
                let dl_base = format!("{repo_base}/releases/download/{tag}");
                let release_notes = fetch_release_notes(&tag, &ver);
                return Ok(AppUpdateInfo {
                    update_available: is_newer_version(&ver, &current),
                    current_version: current.clone(),
                    latest_version: ver,
                    tag: tag.clone(),
                    download_url: format!("{dl_base}/{asset_name}"),
                    release_page_url: format!("{repo_base}/releases/tag/{tag}"),
                    release_notes,
                });
            }
            Err(e) => {
                last_err = format!("连接 GitHub Releases 失败：{e}");
                if attempt == 0 {
                    std::thread::sleep(Duration::from_millis(600));
                }
            }
        }
    }
    Err(last_err)
}

#[tauri::command]
pub async fn check_app_update() -> Result<AppUpdateInfo, String> {
    tauri::async_runtime::spawn_blocking(fetch_latest_info_inner)
        .await
        .map_err(|e| format!("检查更新任务异常：{e}"))?
}

#[tauri::command]
pub fn get_app_update_progress() -> AppUpdateProgress {
    progress_cell().lock().map(|g| g.clone()).unwrap_or_default()
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((input.len() + 2) / 3 * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((triple >> 6) & 0x3f) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(triple & 0x3f) as usize] as char } else { '=' });
    }
    out
}

/// 用 UTF-16LE Base64 (-EncodedCommand) 传 PowerShell 脚本，避免中文用户名路径下 .ps1 编码乱码。
pub fn powershell_encoded_command(script: &str) -> String {
    let bytes: Vec<u8> = script.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    base64_encode(&bytes)
}

fn build_relaunch_ps1(pid: u32, setup_path: &Path, exe_path: &Path) -> String {
    let sq = |s: String| s.replace('\'', "''");
    let setup = sq(setup_path.display().to_string());
    let exe = sq(exe_path.display().to_string());
    format!(
        "try {{ Wait-Process -Id {pid} -Timeout 45 -ErrorAction SilentlyContinue }} catch {{}}; \
Start-Sleep -Milliseconds 600; \
try {{ $p = Start-Process -FilePath '{setup}' -ArgumentList '/S' -PassThru -ErrorAction Stop; if ($null -ne $p) {{ $p.WaitForExit() }} }} catch {{}}; \
Start-Sleep -Milliseconds 1500; \
if (Test-Path -LiteralPath '{exe}') {{ Start-Process -FilePath '{exe}' }}; \
Remove-Item -LiteralPath '{setup}' -Force -ErrorAction SilentlyContinue"
    )
}

fn spawn_installer_relauncher(setup_path: &Path, exe_path: &Path) -> Result<(), String> {
    let script = build_relaunch_ps1(std::process::id(), setup_path, exe_path);
    let encoded = powershell_encoded_command(&script);
    let mut cmd = Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-EncodedCommand", &encoded])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd.spawn().map_err(|e| format!("启动安装辅助进程失败：{e}"))?;
    Ok(())
}

fn run_self_update(app: &tauri::AppHandle) -> Result<(), String> {
    set_progress("running", 2.0, "正在查询 GitHub 最新版本…", "");
    let info = fetch_latest_info_inner()?;
    if !info.update_available {
        return Err(format!("当前已是最新版本 v{}（最新 v{}）", info.current_version, info.latest_version));
    }

    // 可选拉取 SHA256SUMS.txt 做下载完整性校验（老 Release 未附带时自动跳过哈希、仅校验文件非空）
    let asset_name = info.download_url.rsplit('/').next().unwrap_or("").to_string();
    let sums_url = format!("{}/SHA256SUMS.txt", &info.download_url[..info.download_url.len() - asset_name.len() - 1]);
    let expect = match get_text(&sums_url, 12) {
        Ok(sums) => sha256_for_asset(&sums, &asset_name).map(HashExpect::Sha256),
        Err(_) => None,
    };

    let dest = std::env::temp_dir().join(format!("EvanoneConnect-Setup-{}.exe", info.latest_version));
    set_progress("running", 4.0, format!("开始下载安装包 v{}…", info.latest_version), "");
    let last_pct = std::cell::Cell::new(4.0_f64);
    let n = download_to_file(&info.download_url, &dest, expect.as_ref(), &|done, total| {
        let frac = match total {
            Some(t) if t > 0 => (done as f64 / t as f64).min(1.0),
            _ => 0.5,
        };
        let pct = (5.0 + frac * 87.0).min(92.0);
        if pct - last_pct.get() >= 0.8 {
            last_pct.set(pct);
            let mb = done as f64 / (1024.0 * 1024.0);
            let stage = match total {
                Some(t) if t > 0 => format!("正在下载安装包 v{}（{mb:.1} / {:.1} MB）", info.latest_version, t as f64 / (1024.0 * 1024.0)),
                _ => format!("正在下载安装包 v{}（已下载 {mb:.1} MB）", info.latest_version),
            };
            set_progress("running", pct, stage, "");
        }
    })?;
    if n < 512 * 1024 {
        return Err(format!("下载的安装包体积异常（仅 {n} 字节），已取消安装"));
    }

    set_progress("running", 96.0, "下载完成，正在启动安装程序…", "");
    let exe_path: PathBuf = std::env::current_exe().map_err(|e| format!("获取当前程序路径失败：{e}"))?;
    spawn_installer_relauncher(&dest, &exe_path)?;

    set_progress("installing", 100.0, "安装即将开始，软件会自动关闭并重启…", "");
    std::thread::sleep(Duration::from_millis(1400));
    app.exit(0);
    Ok(())
}

#[tauri::command]
pub fn start_app_update(app: tauri::AppHandle) -> Result<(), String> {
    {
        let mut st = progress_cell().lock().map_err(|_| "更新状态异常".to_string())?;
        if st.status == "running" || st.status == "installing" {
            return Err("软件更新正在进行中，请稍候".into());
        }
        *st = AppUpdateProgress {
            status: "running".into(),
            percent: 1.0,
            stage: "正在准备更新…".into(),
            message: String::new(),
        };
    }
    std::thread::spawn(move || {
        if let Err(e) = run_self_update(&app) {
            set_progress("error", 0.0, "自动更新失败", e);
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_compare_handles_prefix_and_segments() {
        assert!(is_newer_version("0.9.0", "0.8.9"));
        assert!(is_newer_version("v0.10.0", "0.9.9"));
        assert!(is_newer_version("1.0.0", "0.99.99"));
        assert!(!is_newer_version("0.9.0", "0.9.0"));
        assert!(!is_newer_version("v0.9", "0.9.0"));
        assert!(is_newer_version("0.9.0.1", "0.9"));
        assert!(!is_newer_version("0.8.9", "0.9.0"));
    }

    #[test]
    fn sha256_sums_parser_supports_binary_star_and_spaces() {
        let h1 = "a".repeat(64);
        let h2 = "B".repeat(64);
        let sums = format!("{h1} *Evanone.Connect_0.9.0_x64-setup.exe\n{h2}  other.exe\n");
        assert_eq!(sha256_for_asset(&sums, "Evanone.Connect_0.9.0_x64-setup.exe"), Some(h1.clone()));
        assert_eq!(sha256_for_asset(&sums, "missing.exe"), None);
        assert_eq!(sha256_for_asset("badhash file.exe", "file.exe"), None);
        let space_sums = format!("{h1}  My App_1.0.0_x64-setup.exe\n");
        assert_eq!(sha256_for_asset(&space_sums, "My App_1.0.0_x64-setup.exe"), Some(h1.clone()));
    }

    #[test]
    fn ps_encoded_command_roundtrips_non_ascii_paths() {
        let ps = build_relaunch_ps1(1234, Path::new("C:\\测试\\安装包 'a'.exe"), Path::new("C:\\程序\\app.exe"));
        assert!(ps.contains("Wait-Process -Id 1234"));
        assert!(ps.contains("''a''")); // PowerShell 单引号转义
        let b64 = powershell_encoded_command("Write-Host 'ok中文'");
        let raw = base64_decode_for_test(&b64);
        let u16s: Vec<u16> = raw.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        assert_eq!(String::from_utf16(&u16s).unwrap(), "Write-Host 'ok中文'");
    }

    fn base64_decode_for_test(s: &str) -> Vec<u8> {
        const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = Vec::new();
        let mut acc = 0u32;
        let mut bits = 0u32;
        for ch in s.bytes() {
            if ch == b'=' {
                break;
            }
            let val = TABLE.iter().position(|&x| x == ch).unwrap() as u32;
            acc = (acc << 6) | val;
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                out.push(((acc >> bits) & 0xff) as u8);
            }
        }
        out
    }

    #[test]
    fn changelog_section_extracts_exact_version_block() {
        let md = "# Changelog\n\n## v0.9.0\n- 新增 A\n- 修复 B\n\n## v0.8.9\n- 旧修复\n### 小节\n保留\n# 其他\n不应保留\n";
        assert_eq!(parse_changelog_section(md, "0.9.0"), "- 新增 A\n- 修复 B");
        assert_eq!(parse_changelog_section(md, "v0.8.9"), "- 旧修复\n### 小节\n保留");
        assert_eq!(parse_changelog_section(md, "0.9"), "");
        let md2 = "## 0.10.0 (2026-12-27)\n- x\n## 0.9.0\n- y";
        assert_eq!(parse_changelog_section(md2, "0.9.0"), "- y");
    }

    #[test]
    #[ignore]
    fn live_fetch_self_release_info() {
        let info = fetch_latest_info_inner().unwrap();
        assert!(!info.latest_version.is_empty());
        assert!(info.download_url.contains("Evanone.Connect_"));
        assert!(!info.release_notes.is_empty());
    }
}
