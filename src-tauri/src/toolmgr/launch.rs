//! 目标应用的「启动 / 重启」：
//! - 桌面版：定位主可执行文件（排除卸载器/更新器）或 MSIX AUMID 启动；重启时先优雅关闭窗口、超时再强杀，并排除本工具自身进程。
//! - CLI：在新的交互终端窗口中启动命令行会话；「重启」直接开启一个干净的新会话，不强杀用户已有终端窗口/标签页。
//! - 编辑器插件：启动或重启宿主编辑器（VS Code / Visual Studio 2022），由用户确认后执行。
use super::plans::*;
use super::plugins;
use super::runtime::{cmd_path, current_effective_path, ps_quote_single, run_ps_snippet};
use crate::model::TargetInfo;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Clone, Debug, Serialize)]
pub struct LaunchOutcome {
    pub target_id: String,
    pub name: String,
    pub action: String, // launch | restart
    pub message: String,
    pub detail: String,
    pub closed_count: u32,
}

#[derive(Clone, Debug)]
enum LaunchSpec {
    DesktopExe { exe: PathBuf, root_dir: PathBuf },
    Msix { aumid: String, install_location: String },
    Cli { bin_path: PathBuf, bin_stem: String, work_dir: PathBuf },
    VsCode { code_cmd: Option<PathBuf>, gui_exe: PathBuf, root_dir: PathBuf },
    VisualStudio { devenv: PathBuf },
}

fn rec_dirs_for(data_dir: &Path, app_id: &str, edition_id: &str) -> Vec<PathBuf> {
    let raw = std::fs::read_to_string(data_dir.join("tool_installs.json")).unwrap_or_default();
    let v: serde_json::Value = serde_json::from_str(&raw).unwrap_or(serde_json::Value::Null);
    v.as_array()
        .map(|arr| {
            arr.iter()
                .filter(|it| {
                    it.get("app_id").and_then(|x| x.as_str()) == Some(app_id)
                        && it.get("edition_id").and_then(|x| x.as_str()) == Some(edition_id)
                })
                .filter_map(|it| it.get("install_dir").and_then(|x| x.as_str()))
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
                .collect()
        })
        .unwrap_or_default()
}

fn cli_bin_aliases(target_id: &str, default_bin: &str) -> Vec<String> {
    let extra: &[&str] = match target_id {
        "codebuddy" => &["codebuddy", "cbc"],
        "qoder" => &["qodercli", "qoder"],
        "qoder_cn" => &["qoderclicn", "qodercn"],
        _ if !default_bin.is_empty() => return vec![default_bin.to_string()],
        _ => &[],
    };
    extra.iter().map(|s| s.to_string()).collect()
}

fn clean_exe_icon(icon: &str) -> Option<PathBuf> {
    let s = icon.trim().trim_matches('"');
    if s.is_empty() {
        return None;
    }
    // 去掉图标索引后缀，例如 "xxx.exe,0"
    let cut = s
        .to_ascii_lowercase()
        .find(".exe")
        .map(|i| i + 4)
        .unwrap_or(s.len());
    let p = PathBuf::from(&s[..cut]);
    if p.extension().map(|e| e.eq_ignore_ascii_case("exe")).unwrap_or(false) && p.is_file() {
        Some(p)
    } else {
        None
    }
}

fn is_launcher_candidate_exe(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    if !n.ends_with(".exe") {
        return false;
    }
    if n.contains("卸载") {
        return false;
    }
    ["uninstall", "unins", "setup", "update", "updater", "crashpad", "crashhandler", "repair", "elevate"]
        .iter()
        .all(|bad| !n.starts_with(bad))
}

fn exe_score(path: &Path, prefer: &[&str], avoid: &[&str]) -> i32 {
    let name = path.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    if avoid.iter().any(|a| name.contains(a)) {
        return -1;
    }
    let mut score = 10;
    for (i, p) in prefer.iter().enumerate() {
        if name.contains(p) {
            score += 100 - (i as i32) * 10;
        }
    }
    score
}

fn best_exe_in_dir(dir: &Path, prefer: &[&str], avoid: &[&str]) -> Option<PathBuf> {
    let rd = std::fs::read_dir(dir).ok()?;
    let mut best: Option<(i32, u64, PathBuf)> = None;
    for ent in rd.flatten() {
        let p = ent.path();
        if !p.is_file() {
            continue;
        }
        let name = ent.file_name().to_string_lossy().to_string();
        if !is_launcher_candidate_exe(&name) {
            continue;
        }
        let sc = exe_score(&p, prefer, avoid);
        if sc <= 0 {
            continue;
        }
        let size = ent.metadata().map(|m| m.len()).unwrap_or(0);
        if best.as_ref().map(|(bs, bsz, _)| sc > *bs || (sc == *bs && size > *bsz)).unwrap_or(true) {
            best = Some((sc, size, p));
        }
    }
    best.map(|(_, _, p)| p)
}

fn desktop_keywords(target_id: &str) -> (&'static [&'static str], &'static [&'static str]) {
    match target_id {
        "codex_plus" => (&["codex-plus-plus", "codexplusplus", "codex"], &[]),
        "dsh_next" => (&["dsh next", "dsh-next"], &[]),
        "dsh_desktop" => (&["dsh desktop", "dsh-desktop"], &["next"]),
        "workbuddy" => (&["workbuddy"], &[]),
        "codebuddy_desktop" => (&["codebuddy"], &["cli"]),
        "kimi_desktop" => (&["kimi code", "kimicode", "kimi"], &[]),
        "zcode" => (&["zcode"], &[]),
        "agy_desktop" => (&["antigravity"], &[]),
        "qoder_desktop" => (&["qoder"], &["cn", "国内"]),
        "qoder_cn_desktop" => (&["qoder cn", "qodercn", "qoder_cn"], &[]),
        "opencode_desktop" => (&["opencode-desktop", "opencode"], &["cli"]),
        "ccswitch" => (&["cc-switch", "ccswitch"], &[]),
        "grok_bot" => (&["grok bot", "grok-bot", "grok"], &["build", "update"]),
        _ => (&[], &[]),
    }
}

fn find_desktop_exe(home: &Path, data_dir: &Path, t: &TargetInfo) -> Option<PathBuf> {
    let (prefer, avoid) = desktop_keywords(&t.id);
    let reg_apps = read_uninstall_apps();
    let mut dirs: Vec<PathBuf> = Vec::new();
    let mut push_dir = |p: PathBuf| {
        if p.as_os_str().is_empty() || dirs.iter().any(|d| d.to_string_lossy().eq_ignore_ascii_case(&p.to_string_lossy())) {
            return;
        }
        // 防止把盘符根目录或 C:\Program Files 当应用目录乱挑 exe
        let comps = p.components().count();
        if comps >= 3 {
            dirs.push(p);
        }
    };
    let mut direct_exes: Vec<PathBuf> = Vec::new();

    for r in &reg_apps {
        let matched = desktop_reg_matches(&t.app_id, &t.edition_id, &r.display_name, &r.uninstall_string)
            || (t.id == "ccswitch" && r.display_name.eq_ignore_ascii_case("CC Switch"));
        if !matched {
            continue;
        }
        if let Some(icon_exe) = clean_exe_icon(&r.display_icon) {
            let name = icon_exe.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            if is_launcher_candidate_exe(&name) && exe_score(&icon_exe, prefer, avoid) > 0 {
                direct_exes.push(icon_exe);
            }
        }
        if let Some(d) = dir_from_reg_entry(r) {
            push_dir(d);
        }
    }

    if t.id == "opencode_desktop" {
        let mut odirs: Vec<PathBuf> = rec_dirs_for(data_dir, &t.app_id, &t.edition_id);
        if !t.install_dir.is_empty() {
            odirs.push(PathBuf::from(&t.install_dir));
        }
        if let Some(ed) = find_edition(&t.app_id, &t.edition_id) {
            odirs.push(default_dir_for(home, &t.app_id, &ed));
        }
        for d in odirs {
            if let Some(p) = plugins::find_opencode_desktop_exe(&d) {
                return Some(p);
            }
        }
    }

    if !t.install_dir.is_empty() {
        push_dir(PathBuf::from(&t.install_dir));
    }
    for d in rec_dirs_for(data_dir, &t.app_id, &t.edition_id) {
        push_dir(d);
    }
    if let Some(ed) = find_edition(&t.app_id, &t.edition_id) {
        push_dir(default_dir_for(home, &t.app_id, &ed));
    }

    let mut candidates: Vec<(i32, PathBuf)> = Vec::new();
    for p in direct_exes {
        let sc = exe_score(&p, prefer, avoid);
        if sc > 0 {
            candidates.push((sc + 5, p));
        }
    }
    for d in &dirs {
        if let Some(p) = best_exe_in_dir(d, prefer, avoid) {
            let sc = exe_score(&p, prefer, avoid);
            if sc > 0 {
                candidates.push((sc, p));
            }
        }
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    candidates.into_iter().map(|(_, p)| p).next()
}

fn find_msix_aumid(a: &AppxInfo) -> Option<String> {
    let parts: Vec<&str> = a.full_name.split('_').collect();
    if parts.len() >= 2 {
        let pfn = format!("{}_{}", parts[0], parts[parts.len() - 1]);
        // 优先读包内 AppxManifest.xml 的 Application Id，避免依赖开始菜单缓存
        let manifest = PathBuf::from(&a.install_location).join("AppxManifest.xml");
        if let Ok(xml) = std::fs::read_to_string(&manifest) {
            if let Some(pos) = xml.find("<Application ") {
                let tail = &xml[pos..xml.len().min(pos + 400)];
                if let Some(id_pos) = tail.find("Id=\"") {
                    let rest = &tail[id_pos + 4..];
                    if let Some(end) = rest.find('"') {
                        let id = &rest[..end];
                        if !id.is_empty() {
                            return Some(format!("{pfn}!{id}"));
                        }
                    }
                }
            }
        }
        let script = format!(
            "(Get-StartApps | Where-Object {{ $_.AppID -like {} }} | Select-Object -First 1 -ExpandProperty AppID)",
            ps_quote_single(&format!("{pfn}!*"))
        );
        if let Ok((0, out)) = run_ps_snippet(&script, Duration::from_secs(15)) {
            let id = out.trim().lines().next().unwrap_or("").trim();
            if id.contains('!') {
                return Some(id.to_string());
            }
        }
    }
    None
}

fn locate_vscode_gui(home: &Path) -> Option<(PathBuf, PathBuf, Option<PathBuf>)> {
    let code_cmd = plugins::locate_code_cmd(home);
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(c) = &code_cmd {
        if let Some(bin_dir) = c.parent() {
            if let Some(r) = bin_dir.parent() {
                roots.push(r.to_path_buf());
            }
        }
    }
    for r in read_uninstall_apps() {
        let dn = r.display_name.to_ascii_lowercase();
        if dn.starts_with("microsoft visual studio code") && !dn.contains("insiders") {
            if let Some(d) = dir_from_reg_entry(&r) {
                roots.push(d);
            }
        }
    }
    let local = local_appdata(home);
    roots.push(local.join("Programs/Microsoft VS Code"));
    roots.push(PathBuf::from(r"C:\Program Files\Microsoft VS Code"));
    roots.push(PathBuf::from(r"C:\Program Files (x86)\Microsoft VS Code"));
    roots.push(PathBuf::from(r"D:\Microsoft VS Code"));
    for r in roots {
        let gui = r.join("Code.exe");
        if gui.is_file() {
            let root = gui.parent().unwrap_or(&r).to_path_buf();
            return Some((gui, root, code_cmd));
        }
    }
    code_cmd.map(|c| {
        let root = c.parent().and_then(|b| b.parent()).map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from(""));
        (c.clone(), root, Some(c))
    })
}

fn find_visual_studio_devenv() -> Option<PathBuf> {
    let insts = plugins::list_vs_instances();
    let chosen = insts
        .iter()
        .find(|i| plugins::vs_is_compatible(&i.version, 17))
        .or_else(|| insts.first())?;
    let p = PathBuf::from(&chosen.install_path).join("Common7/IDE/devenv.exe");
    if p.is_file() {
        Some(p)
    } else {
        None
    }
}

fn build_spec(home: &Path, data_dir: &Path, t: &TargetInfo) -> Result<LaunchSpec, String> {
    if t.kind == "plugin" {
        if t.id == "codebuddy_vs" {
            let devenv = find_visual_studio_devenv().ok_or_else(|| "未找到 Visual Studio 2022 的 devenv.exe（请确认已安装 VS 2022 17.x）".to_string())?;
            return Ok(LaunchSpec::VisualStudio { devenv });
        }
        let (gui_or_cmd, root, code_cmd) = locate_vscode_gui(home).ok_or_else(|| "未找到 Visual Studio Code，请先安装 VS Code 或在插件弹窗检查宿主环境".to_string())?;
        if gui_or_cmd.file_name().map(|n| n.to_string_lossy().eq_ignore_ascii_case("code.exe")).unwrap_or(false) {
            return Ok(LaunchSpec::VsCode { code_cmd, gui_exe: gui_or_cmd, root_dir: root });
        }
        return Err("找到了 code 命令行脚本，但未能定位 VS Code 主程序 Code.exe".into());
    }

    if t.kind == "cli" {
        let bin_path = if t.id == "codebuddy_native" {
            let rec = rec_dirs_for(data_dir, &t.app_id, &t.edition_id);
            plugins::find_codebuddy_native_local(home, &rec)
                .map(|(dir, _)| dir.join("codebuddy.exe"))
                .filter(|p| p.is_file())
        } else {
            let ed = find_edition(&t.app_id, &t.edition_id);
            let bins = cli_bin_aliases(&t.id, ed.as_ref().map(|e| e.bin_name).unwrap_or(""));
            let mut dirs: Vec<PathBuf> = Vec::new();
            if !t.install_dir.is_empty() && !t.install_dir.eq_ignore_ascii_case("系统目录") {
                dirs.push(PathBuf::from(&t.install_dir));
            }
            for d in rec_dirs_for(data_dir, &t.app_id, &t.edition_id) {
                if !dirs.iter().any(|x| x.to_string_lossy().eq_ignore_ascii_case(&d.to_string_lossy())) {
                    dirs.push(d);
                }
            }
            if let Some(e) = &ed {
                dirs.push(default_dir_for(home, &t.app_id, e));
            }
            let mut found: Option<PathBuf> = None;
            for bn in &bins {
                for d in &dirs {
                    let sub = ed.as_ref().map(|e| e.bin_subdir).unwrap_or("");
                    if let Some(b) = find_bin_in_dir(d, sub, bn).or_else(|| find_bin_in_dir(d, "", bn)) {
                        // npm 版只接受 .cmd/.bat/.exe shim，原生版直接接受
                        found = Some(b);
                        break;
                    }
                }
                if found.is_some() {
                    break;
                }
                if let Some(b) = find_bin_on_path(bn, home) {
                    found = Some(b);
                    break;
                }
            }
            found
        };
        let bin_path = bin_path.ok_or_else(|| format!("未找到「{}」的命令行可执行文件，请先安装该版本或重新检测", t.name))?;
        let bin_stem = bin_path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let work_dir = home.to_path_buf();
        return Ok(LaunchSpec::Cli { bin_path, bin_stem, work_dir });
    }

    // 桌面版：优先 MSIX（Claude 桌面版 / Codex 桌面版），否则主 exe
    if matches!(t.id.as_str(), "claude_desktop" | "codex_desktop") {
        let appx = query_appx_packages();
        if let Some(a) = find_msix_local(&t.app_id, &appx) {
            if let Some(aumid) = find_msix_aumid(&a) {
                return Ok(LaunchSpec::Msix { aumid, install_location: a.install_location });
            }
        }
        let extra_dirs = [
            local_appdata(home).join("AnthropicClaude"),
            local_appdata(home).join("Programs/Claude"),
        ];
        if t.id == "claude_desktop" {
            for d in extra_dirs {
                if let Some(exe) = best_exe_in_dir(&d, &["claude"], &[]) {
                    let root = d.clone();
                    return Ok(LaunchSpec::DesktopExe { exe, root_dir: root });
                }
            }
        }
    }

    find_desktop_exe(home, data_dir, t)
        .map(|exe| {
            let root_dir = exe.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| home.to_path_buf());
            LaunchSpec::DesktopExe { exe, root_dir }
        })
        .ok_or_else(|| format!("未能定位「{}」的主程序 .exe，请确认已正确安装", t.name))
}

fn enriched_path(home: &Path, extra_dirs: &[&Path]) -> String {
    let base = current_effective_path(home);
    let mut all = String::new();
    for p in extra_dirs.iter().filter(|p| !p.as_os_str().is_empty()) {
        if !all.is_empty() {
            all.push(';');
        }
        all.push_str(&p.to_string_lossy());
    }
    if !all.is_empty() {
        all.push(';');
    }
    all.push_str(&base);
    all
}

#[cfg(target_os = "windows")]
fn spawn_detached(exe: &Path, args: &[String], cwd: &Path, path_env: &str, no_window: bool) -> Result<(), String> {
    use std::process::{Command, Stdio};
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .env("PATH", path_env);
    if cwd.is_dir() {
        cmd.current_dir(cwd);
    }
    if no_window {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.spawn().map_err(|e| format!("启动程序失败 {}：{e}", exe.display()))?;
    Ok(())
}

#[cfg(target_os = "windows")]
fn launch_cli_window(home: &Path, name: &str, bin_path: &Path, bin_stem: &str, work_dir: &Path) -> Result<String, String> {
    use std::process::{Command, Stdio};
    let bin_dir = bin_path.parent().unwrap_or(home);
    let path_env = enriched_path(home, &[bin_dir]);
    let title: String = format!("Evanone - {name}").replace('"', "");
    let raw = format!(
        "/d /s /c start \"{}\" /D \"{}\" cmd.exe /k {}",
        title,
        work_dir.to_string_lossy().replace('"', ""),
        bin_stem.replace('"', "")
    );
    let mut cmd = Command::new(cmd_path());
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .env("PATH", &path_env);
    {
        use std::os::windows::process::CommandExt;
        cmd.raw_arg(&raw).creation_flags(0x0800_0000);
    }
    cmd.spawn().map_err(|e| format!("打开终端窗口失败：{e}"))?;
    Ok(format!("已在新的终端窗口启动 {}（{bin_stem}）", name))
}

#[cfg(not(target_os = "windows"))]
fn launch_cli_window(_home: &Path, name: &str, _bin_path: &Path, _bin_stem: &str, _work_dir: &Path) -> Result<String, String> {
    Err(format!("当前系统暂不支持为 {name} 自动打开交互终端窗口"))
}

fn do_launch(home: &Path, spec: &LaunchSpec, name: &str) -> Result<String, String> {
    match spec {
        LaunchSpec::DesktopExe { exe, .. } => {
            let cwd = exe.parent().unwrap_or(home);
            let path_env = enriched_path(home, &[cwd]);
            #[cfg(target_os = "windows")]
            {
                spawn_detached(exe, &[], cwd, &path_env, false)?;
            }
            #[cfg(not(target_os = "windows"))]
            {
                std::process::Command::new(exe).current_dir(cwd).spawn().map_err(|e| format!("启动失败：{e}"))?;
            }
            Ok(format!("已启动 {name}（{}）", exe.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()))
        }
        LaunchSpec::Msix { aumid, .. } => {
            #[cfg(target_os = "windows")]
            {
                spawn_detached(Path::new("explorer.exe"), &[format!("shell:AppsFolder\\{aumid}")], home, &enriched_path(home, &[]), false)?;
            }
            #[cfg(not(target_os = "windows"))]
            {
                return Err("MSIX 应用仅支持 Windows".into());
            }
            Ok(format!("已启动 {name}"))
        }
        LaunchSpec::Cli { bin_path, bin_stem, work_dir } => launch_cli_window(home, name, bin_path, bin_stem, work_dir),
        LaunchSpec::VsCode { code_cmd, gui_exe, root_dir } => {
            if gui_exe.is_file() {
                let path_env = enriched_path(home, &[root_dir]);
                #[cfg(target_os = "windows")]
                {
                    spawn_detached(&gui_exe, &[], root_dir, &path_env, false)?;
                    return Ok(format!("已启动 Visual Studio Code（{}）", root_dir.display()));
                }
                #[cfg(not(target_os = "windows"))]
                {
                    std::process::Command::new(&gui_exe).spawn().map_err(|e| format!("启动 VS Code 失败：{e}"))?;
                    return Ok("已启动 Visual Studio Code".into());
                }
            }
            if let Some(c) = code_cmd {
                #[cfg(target_os = "windows")]
                {
                    spawn_detached(&cmd_path(), &["/d".into(), "/c".into(), c.to_string_lossy().to_string()], root_dir, &enriched_path(home, &[root_dir]), true)?;
                    return Ok("已通过 code 命令启动 Visual Studio Code".into());
                }
            }
            Err("未找到可启动的 VS Code 程序".into())
        }
        LaunchSpec::VisualStudio { devenv } => {
            let cwd = devenv.parent().unwrap_or(home);
            let path_env = enriched_path(home, &[cwd]);
            #[cfg(target_os = "windows")]
            {
                spawn_detached(devenv, &[], cwd, &path_env, false)?;
            }
            #[cfg(not(target_os = "windows"))]
            {
                std::process::Command::new(devenv).spawn().map_err(|e| format!("启动 Visual Studio 失败：{e}"))?;
            }
            Ok("已启动 Visual Studio 2022".into())
        }
    }
}

/// 优雅关闭匹配进程并等待退出，超时后强杀；返回（匹配到的进程数, 强杀后仍残留数）。
fn close_matching_processes(target_exe: Option<&Path>, root_dir: Option<&Path>, proc_name: Option<&str>) -> Result<(u32, u32), String> {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (target_exe, root_dir, proc_name);
        return Ok((0, 0));
    }
    #[cfg(target_os = "windows")]
    {
        let te = target_exe.map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
        let mut rd = root_dir.map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
        if !rd.is_empty() && !rd.ends_with('\\') {
            rd.push('\\');
        }
        // 拒绝过浅的目录（如盘符根目录、C:\Program Files）参与进程匹配
        if Path::new(&rd).components().count() < 3 {
            rd.clear();
        }
        let pn = proc_name.unwrap_or("");
        let self_pid = std::process::id();
        let script = format!(
            r#"$ErrorActionPreference = 'SilentlyContinue'
$targetExe = {te}
$rootDir = {rd}
$procName = {pn}
$selfPid = {self_pid}
$matched = @()
foreach ($w in Get-CimInstance Win32_Process) {{
  if ($w.ProcessId -eq $selfPid) {{ continue }}
  $ep = $w.ExecutablePath
  $hit = ($targetExe -and $ep -and $ep.Equals($targetExe, [StringComparison]::OrdinalIgnoreCase)) -or ($rootDir -and $ep -and $ep.StartsWith($rootDir, [StringComparison]::OrdinalIgnoreCase)) -or ($procName -and $w.Name -and $w.Name.Equals($procName, [StringComparison]::OrdinalIgnoreCase))
  if ($hit) {{ $matched += $w }}
}}
$cnt = $matched.Count
if ($cnt -eq 0) {{ Write-Output '{{"closed":0,"remaining":0}}'; exit 0 }}
foreach ($p in $matched) {{
  $gp = Get-Process -Id $p.ProcessId -ErrorAction SilentlyContinue
  if ($gp -and $gp.MainWindowHandle -ne 0) {{ [void]$gp.CloseMainWindow() }}
}}
$deadline = (Get-Date).AddSeconds(6)
$alive = $matched
do {{
  Start-Sleep -Milliseconds 300
  $alive = @($matched | Where-Object {{ $null -ne (Get-Process -Id $_.ProcessId -ErrorAction SilentlyContinue) }})
  if ($alive.Count -eq 0) {{ break }}
}} while ((Get-Date) -lt $deadline)
if ($alive.Count -gt 0) {{
  foreach ($p in $alive) {{ Stop-Process -Id $p.ProcessId -Force -ErrorAction SilentlyContinue }}
  Start-Sleep -Milliseconds 800
}}
$rem = @($matched | Where-Object {{ $null -ne (Get-Process -Id $_.ProcessId -ErrorAction SilentlyContinue) }}).Count
Write-Output ('{{"closed":' + $cnt + ',"remaining":' + $rem + '}}')
"#,
            te = ps_quote_single(&te),
            rd = ps_quote_single(&rd),
            pn = ps_quote_single(pn),
            self_pid = self_pid,
        );
        let (code, out) = run_ps_snippet(&script, Duration::from_secs(30)).map_err(|e| format!("结束运行进程失败：{e}"))?;
        if code != 0 {
            return Err(format!("查询/关闭运行进程返回异常（退出码 {code}）"));
        }
        for line in out.lines().rev() {
            let t = line.trim();
            if t.starts_with('{') {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(t) {
                    let closed = v.get("closed").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
                    let remaining = v.get("remaining").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
                    return Ok((closed, remaining));
                }
            }
        }
        Err("解析进程关闭结果失败".into())
    }
}

fn run_action(home: &Path, data_dir: &Path, target_id: &str, restart: bool) -> Result<LaunchOutcome, String> {
    let t = crate::adapters::detect_all_in(home, Some(data_dir))
        .into_iter()
        .find(|x| x.id == target_id)
        .ok_or_else(|| format!("未知目标卡片：{target_id}"))?;
    let spec = build_spec(home, data_dir, &t)?;

    // CLI 重启 = 新起一个干净会话，不强杀用户已有终端窗口
    if matches!(spec, LaunchSpec::Cli { .. }) {
        let detail = do_launch(home, &spec, &t.name)?;
        return Ok(LaunchOutcome {
            target_id: t.id,
            name: t.name.clone(),
            action: if restart { "restart".into() } else { "launch".into() },
            message: if restart {
                format!("已在新终端窗口开启 {new} 的全新会话（原终端窗口未强制关闭，可自行关闭）", new = t.name)
            } else {
                detail.clone()
            },
            detail,
            closed_count: 0,
        });
    }

    let mut closed_count = 0u32;
    if restart {
        match &spec {
            LaunchSpec::DesktopExe { exe, root_dir } => {
                let (c, rem) = close_matching_processes(Some(exe), Some(root_dir), None)?;
                closed_count = c;
                if rem > 0 {
                    return Err(format!("{rem} 个后台进程仍未能退出，请手动结束任务管理器中的「{}」后重试", t.name));
                }
            }
            LaunchSpec::Msix { install_location, .. } => {
                let root = if install_location.is_empty() { None } else { Some(PathBuf::from(install_location)) };
                let (c, rem) = close_matching_processes(None, root.as_deref(), None)?;
                closed_count = c;
                if rem > 0 {
                    return Err(format!("{rem} 个应用进程仍未能退出，请稍后再试重启"));
                }
            }
            LaunchSpec::VsCode { root_dir, .. } => {
                let (c, rem) = close_matching_processes(None, None, Some("Code.exe"))?;
                closed_count = c;
                let _ = root_dir;
                if rem > 0 {
                    return Err("部分 VS Code 进程仍未退出，请手动关闭后重试".into());
                }
            }
            LaunchSpec::VisualStudio { .. } => {
                let (c, rem) = close_matching_processes(None, None, Some("devenv.exe"))?;
                closed_count = c;
                if rem > 0 {
                    return Err("Visual Studio 尚未完全退出，请关闭后重试".into());
                }
            }
            LaunchSpec::Cli { .. } => {}
        }
        std::thread::sleep(Duration::from_millis(600));
    }

    let detail = do_launch(home, &spec, &t.name)?;
    let message = if restart {
        if closed_count > 0 {
            format!("已重启 {}（关闭 {closed_count} 个运行进程）", t.name)
        } else {
            format!("{} 原未在运行，已启动", t.name)
        }
    } else {
        detail.clone()
    };
    Ok(LaunchOutcome {
        target_id: t.id,
        name: t.name,
        action: if restart { "restart".into() } else { "launch".into() },
        message,
        detail,
        closed_count,
    })
}

#[tauri::command]
pub async fn launch_target_app(state: tauri::State<'_, crate::AppState>, target_id: String) -> Result<LaunchOutcome, String> {
    let home = state.home.clone();
    let data_dir = state.data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || run_action(&home, &data_dir, &target_id, false))
        .await
        .map_err(|e| format!("启动任务异常：{e}"))?
}

#[tauri::command]
pub async fn restart_target_app(state: tauri::State<'_, crate::AppState>, target_id: String) -> Result<LaunchOutcome, String> {
    let home = state.home.clone();
    let data_dir = state.data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || run_action(&home, &data_dir, &target_id, true))
        .await
        .map_err(|e| format!("重启任务异常：{e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launcher_filters_and_icon_cleaning() {
        assert!(!is_launcher_candidate_exe("uninstall.exe"));
        assert!(!is_launcher_candidate_exe("Uninstall DSH NEXT.exe"));
        assert!(!is_launcher_candidate_exe("uninstallerIcon.exe"));
        assert!(!is_launcher_candidate_exe("Update.exe"));
        assert!(is_launcher_candidate_exe("DSH NEXT.exe"));
        assert!(is_launcher_candidate_exe("codex-plus-plus.exe"));

        let tmp = std::env::temp_dir().join(format!("ec-launch-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(tmp.join("Uninstall DSH NEXT.exe"), b"uninst").unwrap();
        std::fs::write(tmp.join("DSH NEXT.exe"), b"main-binary-body").unwrap();
        let found = best_exe_in_dir(&tmp, &["dsh next", "dsh"], &[]).unwrap();
        assert_eq!(found.file_name().unwrap().to_string_lossy(), "DSH NEXT.exe");

        // Qoder 国际版不应挑到 Qoder CN
        let qdir = tmp.join("qoder");
        std::fs::create_dir_all(&qdir).unwrap();
        std::fs::write(qdir.join("Qoder CN.exe"), b"cn-longer-content-body").unwrap();
        std::fs::write(qdir.join("Qoder.exe"), b"intl").unwrap();
        let (pref, avoid) = desktop_keywords("qoder_desktop");
        let q = best_exe_in_dir(&qdir, pref, avoid).unwrap();
        assert_eq!(q.file_name().unwrap().to_string_lossy(), "Qoder.exe");

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn msix_pfn_and_aumid_logic() {
        let a = AppxInfo {
            name: "AnthropicPBC.Claude".into(),
            full_name: "AnthropicPBC.Claude_1.2.3.0_x64__fnn82j28hfe8t".into(),
            version: "1.2.3.0".into(),
            install_location: String::new(),
        };
        let parts: Vec<&str> = a.full_name.split('_').collect();
        assert_eq!(format!("{}_{}", parts[0], parts[parts.len() - 1]), "AnthropicPBC.Claude_fnn82j28hfe8t");
    }

    #[test]
    fn resolve_installed_desktop_specs_on_this_machine() {
        let home = PathBuf::from(std::env::var("USERPROFILE").unwrap_or_else(|_| "C:\\Users\\19635".into()));
        let data_dir = home.join("AppData/Roaming/com.evanone.connect");
        let targets = crate::adapters::detect_all_in(&home, Some(&data_dir));
        for t in targets.iter().filter(|t| t.installed) {
            if let Ok(spec) = build_spec(&home, &data_dir, t) {
                println!("OK {} -> {:?}", t.id, spec);
            }
        }
        // 本机已确认安装 Codex++ 与 DSH NEXT，若存在则必须能定位到主 exe 而不是卸载器
        if targets.iter().any(|t| t.id == "codex_plus" && t.installed) {
            match build_spec(&home, &data_dir, targets.iter().find(|t| t.id == "codex_plus").unwrap()).unwrap() {
                LaunchSpec::DesktopExe { exe, .. } => assert_eq!(exe.file_name().unwrap().to_string_lossy().to_ascii_lowercase(), "codex-plus-plus.exe"),
                other => panic!("unexpected codex_plus spec: {:?}", other),
            }
        }
        if targets.iter().any(|t| t.id == "dsh_next" && t.installed) {
            match build_spec(&home, &data_dir, targets.iter().find(|t| t.id == "dsh_next").unwrap()).unwrap() {
                LaunchSpec::DesktopExe { exe, .. } => assert_eq!(exe.file_name().unwrap().to_string_lossy().to_ascii_lowercase(), "dsh next.exe"),
                other => panic!("unexpected dsh_next spec: {:?}", other),
            }
        }
    }
}
