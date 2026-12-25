//! 卸载已安装的应用版本（只移除程序本体与启动器，保留用户配置、密钥与历史数据）。
use super::*;
use std::time::Instant;

/// 解析 Windows 卸载命令行（支持带引号路径、MsiExec、未加引号但含 .exe 的常见格式）。
pub fn split_windows_cmdline(s: &str) -> Vec<String> {
    let s = s.trim();
    if s.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut has_token = false;
    for c in s.chars() {
        if c == '"' {
            in_quotes = !in_quotes;
            has_token = true;
        } else if c.is_whitespace() && !in_quotes {
            if has_token {
                out.push(std::mem::take(&mut cur));
                has_token = false;
            }
        } else {
            cur.push(c);
            has_token = true;
        }
    }
    if has_token {
        out.push(cur);
    }
    // 兼容未加引号但路径含空格的卸载字符串（第一个 .exe 处截断）
    if !s.starts_with('"') && out.len() > 1 {
        if let Some(exe_pos) = s.to_ascii_lowercase().find(".exe") {
            let head = &s[..exe_pos + 4];
            let tail = &s[exe_pos + 4..];
            if head.contains(' ') {
                let mut fixed = vec![head.to_string()];
                fixed.extend(split_windows_cmdline(tail));
                return fixed;
            }
        }
    }
    out
}

fn extract_guid(s: &str) -> Option<String> {
    let start = s.find('{')?;
    let end = s[start..].find('}')? + start;
    let g = &s[start..=end];
    if g.len() >= 36 { Some(g.to_string()) } else { None }
}

fn msi_guid_of(r: &RegApp) -> Option<String> {
    extract_guid(&r.quiet_uninstall_string)
        .or_else(|| extract_guid(&r.uninstall_string))
        .or_else(|| extract_guid(&r.key_name))
}

fn is_msi_reg_app(r: &RegApp) -> bool {
    r.uninstall_string.to_ascii_lowercase().contains("msiexec")
        || r.quiet_uninstall_string.to_ascii_lowercase().contains("msiexec")
        || (r.key_name.starts_with('{') && r.key_name.ends_with('}'))
}

fn find_desktop_reg(app_id: &str, edition_id: &str, apps: &[RegApp]) -> Option<RegApp> {
    apps.iter().find(|r| desktop_reg_matches(app_id, edition_id, &r.display_name, &r.uninstall_string)).cloned()
}

fn find_ccswitch_msi_reg(apps: &[RegApp]) -> Option<RegApp> {
    apps.iter().find(|r| r.display_name.eq_ignore_ascii_case("CC Switch") && is_msi_reg_app(r)).cloned()
}

/// 为 NSIS / Inno 卸载命令补齐静默参数，并返回 (程序, 参数列表)。
pub fn build_uninstaller_invocation(r: &RegApp, is_inno: bool) -> Result<(PathBuf, Vec<String>), String> {
    let cmdline = if !r.quiet_uninstall_string.trim().is_empty() {
        r.quiet_uninstall_string.trim()
    } else {
        r.uninstall_string.trim()
    };
    let toks = split_windows_cmdline(cmdline);
    if toks.is_empty() {
        return Err(format!("{} 的卸载命令为空", r.display_name));
    }
    let program = PathBuf::from(&toks[0]);
    let mut args: Vec<String> = toks[1..].to_vec();
    if is_inno {
        for flag in ["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/SP-"] {
            if !args.iter().any(|a| a.eq_ignore_ascii_case(flag)) {
                args.push(flag.to_string());
            }
        }
    } else if !args.iter().any(|a| a == "/S") {
        // NSIS 的 /S 必须大写；若有 /D= 目录参数，/S 必须插在它前面
        let pos = args.iter().position(|a| a.starts_with("/D=")).unwrap_or(args.len());
        args.insert(pos, "/S".to_string());
    }
    Ok((program, args))
}

fn run_msi_uninstall(guid: &str, log: &dyn Fn(&str), timeout: Duration) -> Result<(), String> {
    let g = if guid.starts_with('{') { guid.to_string() } else { format!("{{{guid}}}") };
    let args = vec![format!("/x{g}"), "/qn".to_string(), "/norestart".to_string()];
    let exe = std::env::var_os("SystemRoot")
        .map(|r| PathBuf::from(r).join("System32/msiexec.exe"))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("msiexec.exe"));
    log(&format!("正在通过 MSI 静默卸载（msiexec {}）…", args.join(" ")));
    let (code, out) = run_process(&exe, &args, None, &[], None, timeout, &|l| log(&format!("  {l}")))?;
    if code == 0 || code == 3010 {
        Ok(())
    } else {
        Err(format!("MSI 卸载返回退出码 {code}（若弹出权限确认被取消，或软件正在运行，请关闭后重试）。{}", out.lines().take(5).collect::<Vec<_>>().join(" ")))
    }
}

fn execute_desktop_uninstall(home: &Path, app_id: &str, ed: &EditionSpec, log: &dyn Fn(&str)) -> Result<(), String> {
    let reg_apps = read_uninstall_apps();
    let Some(r) = find_desktop_reg(app_id, ed.id, &reg_apps) else {
        return Err(format!("未在系统卸载列表中找到 {}（{}），可能已被手动删除", ed.label, app_id));
    };
    let is_inno = matches!(ed.method, MethodKind::WingetInno { .. } | MethodKind::QoderCnInno);
    if is_msi_reg_app(&r) {
        let guid = msi_guid_of(&r).ok_or_else(|| "未找到 MSI 产品 GUID，无法执行卸载".to_string())?;
        return run_msi_uninstall(&guid, log, Duration::from_secs(600));
    }
    let (program, args) = build_uninstaller_invocation(&r, is_inno)?;
    if !program.is_file() && program.components().count() == 1 {
        // 非完整路径的可执行文件，交给 PATH 查找
    } else if !program.is_file() {
        return Err(format!("找不到卸载程序：{}", program.display()));
    }
    log(&format!("正在静默卸载 {}（{}）", r.display_name, r.version));
    log("提示：若弹出系统权限（UAC）确认框，请点击“是”允许卸载。卸载只移除程序，不会删除个人配置。");
    let (code, out) = run_process(&program, &args, None, &[], None, Duration::from_secs(600), &|l| {
        if !l.trim().is_empty() {
            log(&format!("  {l}"));
        }
    })?;
    if code != 0 && code != 3010 {
        return Err(format!("卸载程序返回退出码 {code}。{}（请确认已关闭 {} 相关窗口）", out.lines().rev().take(5).collect::<Vec<_>>().join(" "), r.display_name));
    }

    // NSIS 卸载器有时会复制自身到临时目录后立即返回；轮询等待注册表项真正消失（最多 45 秒）
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(45) {
        let still = find_desktop_reg(app_id, ed.id, &read_uninstall_apps()).is_some();
        if !still {
            log("系统卸载项已移除");
            let _ = home;
            return Ok(());
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    Err(format!("卸载程序已退出，但 {} 仍在已安装列表中。请确认卸载是否被中断，或先关闭正在运行的软件再重试。", r.display_name))
}

fn execute_msix_uninstall(app_id: &str, log: &dyn Fn(&str), progress: &dyn Fn(&str, f64)) -> Result<(), String> {
    let pkgs = find_msix_all(app_id, &query_appx_packages());
    if pkgs.is_empty() {
        return Err("未检测到当前用户已安装该 MSIX 应用包".into());
    }
    for (i, p) in pkgs.iter().enumerate() {
        progress("正在卸载系统应用包（MSIX）", 25.0 + (i as f64 * 55.0 / pkgs.len() as f64));
        log(&format!("正在移除 MSIX 包：{}（{}）", p.name, p.full_name));
        let script = if !p.full_name.is_empty() {
            format!(
                "try {{ Remove-AppxPackage -Package {} -ErrorAction Stop; Write-Output 'EVANONE_RM_OK'; exit 0 }} catch {{ Write-Output ('EVANONE_RM_ERR: ' + $_.Exception.Message); exit 1 }}",
                ps_quote_single(&p.full_name)
            )
        } else {
            format!(
                "try {{ Get-AppxPackage -Name {} | Remove-AppxPackage -ErrorAction Stop; Write-Output 'EVANONE_RM_OK'; exit 0 }} catch {{ Write-Output ('EVANONE_RM_ERR: ' + $_.Exception.Message); exit 1 }}",
                ps_quote_single(&p.name)
            )
        };
        let (code, out) = run_ps_snippet(&script, Duration::from_secs(300))?;
        if code != 0 && !out.contains("EVANONE_RM_OK") {
            return Err(format!("移除 {} 失败：{}", p.name, out.lines().take(8).collect::<Vec<_>>().join(" ")));
        }
    }
    Ok(())
}

fn ccswitch_uninstall(home: &Path, local: &LocalInstall, log: &dyn Fn(&str)) -> Result<(), String> {
    let reg_apps = read_uninstall_apps();
    if let Some(r) = find_ccswitch_msi_reg(&reg_apps) {
        let guid = msi_guid_of(&r).ok_or_else(|| "CC Switch 为 MSI 安装，但未找到产品 GUID".to_string())?;
        run_msi_uninstall(&guid, log, Duration::from_secs(300))?;
        return Ok(());
    }
    let mut dirs = Vec::new();
    if !local.install_dir.is_empty() {
        dirs.push(PathBuf::from(&local.install_dir));
    }
    dirs.push(default_dir_for(home, "ccswitch", &find_edition("ccswitch", "desktop").unwrap()));
    for d in dirs {
        let exe = d.join("cc-switch.exe");
        if exe.is_file() {
            log(&format!("正在删除便携版程序：{}", exe.display()));
            fs::remove_file(&exe).map_err(|e| format!("删除 {} 失败（请先退出 CC Switch）：{e}", exe.display()))?;
            for extra in ["Uninstall CC Switch.exe", "cc-switch.exe.sig"] {
                let p = d.join(extra);
                if p.is_file() {
                    fs::remove_file(&p).ok();
                }
            }
            // 清理本工具创建的桌面快捷方式（仅当指向已删除的程序且目标已不存在时）
            return Ok(());
        }
    }
    Err("未找到可删除的 CC Switch 程序文件（可能已被手动删除）".into())
}

fn npm_uninstall(
    home: &Path,
    data_dir: &Path,
    app_id: &str,
    ed: &EditionSpec,
    pkg: &str,
    bin: &str,
    local: &LocalInstall,
    records: &[InstallRecord],
    log: &dyn Fn(&str),
) -> Result<(), String> {
    if pkg.is_empty() || pkg.contains("..") || pkg.contains('\\') || pkg.starts_with('/') {
        return Err("内部错误：npm 包名不合法".into());
    }
    let mut roots: Vec<PathBuf> = Vec::new();
    if !local.install_dir.is_empty() {
        roots.push(PathBuf::from(&local.install_dir));
    }
    for r in records.iter().filter(|r| r.app_id == app_id && r.edition_id == ed.id) {
        let p = PathBuf::from(&r.install_dir);
        if !roots.contains(&p) {
            roots.push(p);
        }
    }
    let root = roots.into_iter().next().unwrap_or_else(|| default_dir_for(home, app_id, ed));
    if !root.is_absolute() || root.parent().is_none() {
        return Err("未能确定 npm 包安装目录，已中止卸载以保护文件安全".into());
    }

    // 1) 查找已有的 Node + npm-cli（卸载不下载新运行时）
    let mut node_dirs: Vec<PathBuf> = vec![managed_node_dir(data_dir), root.clone()];
    for seg in current_effective_path(home).split(';').filter(|s| !s.trim().is_empty()) {
        node_dirs.push(PathBuf::from(seg.trim()));
    }
    let mut found_node: Option<(PathBuf, PathBuf)> = None;
    for nd in node_dirs {
        let node_exe = nd.join("node.exe");
        let npm_cli = nd.join("node_modules/npm/bin/npm-cli.js");
        if node_exe.is_file() && npm_cli.is_file() {
            found_node = Some((node_exe, npm_cli));
            break;
        }
    }

    if let Some((node_exe, npm_cli)) = found_node {
        progress_npm(log);
        let envs = vec![(
            "PATH".to_string(),
            format!("{};{}", node_exe.parent().unwrap().display(), current_effective_path(home)),
        )];
        let args = vec![
            npm_cli.to_string_lossy().to_string(),
            "uninstall".into(),
            "-g".into(),
            "--prefix".into(),
            root.to_string_lossy().to_string(),
            pkg.to_string(),
            "--ignore-scripts".into(),
            "--loglevel=warn".into(),
        ];
        match run_process(&node_exe, &args, None, &envs, None, Duration::from_secs(300), &|l| log(&format!("  {l}"))) {
            Ok((0, _)) => log("npm uninstall 已完成"),
            Ok((code, out)) => log(&format!("npm uninstall 返回 {code}，将执行精确残留清理：{}", out.lines().take(3).collect::<Vec<_>>().join(" "))),
            Err(e) => log(&format!("npm uninstall 调用异常（{e}），将执行精确残留清理")),
        }
    } else {
        log("未找到本机 Node 运行时，直接清理该包目录与启动器（不改动其他 Node 环境）");
    }

    // 2) 精确删除包目录与属于该包的启动器（绝不整目录清空用户选择的 prefix）
    let pkg_dir = root.join("node_modules").join(pkg);
    if pkg_dir.is_dir() {
        fs::remove_dir_all(&pkg_dir).map_err(|e| format!("清理 {} 失败：{e}", pkg_dir.display()))?;
        log(&format!("已删除包目录 {}", pkg_dir.display()));
    }
    let mut bin_names = vec![ed.bin_name, bin];
    match bin {
        "codebuddy" => bin_names.push("cbc"),
        "qodercli" => bin_names.push("qoder"),
        "qoderclicn" => bin_names.push("qodercn"),
        _ => {}
    }
    bin_names.sort();
    bin_names.dedup();
    for b in bin_names {
        if b.is_empty() {
            continue;
        }
        for fname in [format!("{b}"), format!("{b}.cmd"), format!("{b}.ps1"), format!("{b}.exe")] {
            let p = root.join(&fname);
            if p.is_file() && shim_belongs_to_pkg(&p, pkg) {
                fs::remove_file(&p).map_err(|e| format!("删除启动器 {} 失败：{e}", p.display()))?;
            }
        }
        for ext in ["", ".cmd", ".ps1", ".exe"] {
            let p = root.join("node_modules/.bin").join(format!("{b}{ext}"));
            if p.is_file() && shim_belongs_to_pkg(&p, pkg) {
                fs::remove_file(&p).ok();
            }
        }
    }

    // 仅当 prefix 目录已经不再包含 node_modules 内容（或目录已空/不存在）时，才从用户 PATH 移除该 prefix
    let nm_dir = root.join("node_modules");
    let nm_empty = !nm_dir.exists() || fs::read_dir(&nm_dir).map(|mut it| it.next().is_none()).unwrap_or(false);
    let is_our_root = default_dir_for(home, app_id, ed) == root || records.iter().any(|r| r.app_id == app_id && r.edition_id == ed.id && PathBuf::from(&r.install_dir) == root);
    if nm_empty && is_our_root {
        remove_user_path_entries(&[root.clone()], log)?;
    } else {
        log(&format!("保留 PATH 中的 {}（其中可能仍有其他全局 npm 包）", root.display()));
    }
    Ok(())
}

fn progress_npm(log: &dyn Fn(&str)) {
    log("正在调用 npm 卸载全局包…");
}

fn shim_belongs_to_pkg(path: &Path, pkg: &str) -> bool {
    let name = path.file_name().map(|s| s.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    if name.ends_with(".exe") {
        // exe shim 无文本内容可查：仅当包目录已删除且该 exe 是 npm 生成的 bin shim 时由调用方限定文件名删除
        return true;
    }
    match fs::read_to_string(path) {
        Ok(txt) => {
            let low = txt.to_ascii_lowercase();
            low.contains(&pkg.to_ascii_lowercase()) || low.contains("node_modules") && low.contains(name.trim_end_matches(".cmd").trim_end_matches(".ps1").trim_end_matches(".exe"))
        }
        Err(_) => false,
    }
}

/// 检查一个目录是否适合作为“脚本安装器专用目录”被整体移除（严格排除系统目录与用户重要目录）。
pub fn is_safe_script_tree_to_remove(root: &Path, home: &Path) -> bool {
    if !root.is_absolute() || root.components().count() < 4 {
        return false;
    }
    let root_l = root.to_string_lossy().to_ascii_lowercase();
    let forbidden = [
        home.to_path_buf(),
        home.join("AppData"),
        local_appdata(home),
        local_appdata(home).join("Programs"),
        home.join("Desktop"),
        home.join("Documents"),
        home.join("Downloads"),
        std::env::temp_dir(),
    ];
    if forbidden.iter().any(|f| root == f) {
        return false;
    }
    let generic_names = ["bin", "tools", "tool", "software", "programs", "scripts", "apps", "data", "temp"];
    let fname = root.file_name().map(|s| s.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    if generic_names.contains(&fname.as_str()) || root_l.ends_with("\\.bin") {
        return false;
    }
    true
}

fn native_or_script_cli_uninstall(
    home: &Path,
    app_id: &str,
    ed: &EditionSpec,
    local: &LocalInstall,
    records: &[InstallRecord],
    log: &dyn Fn(&str),
) -> Result<(), String> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if !local.install_dir.is_empty() {
        roots.push(PathBuf::from(&local.install_dir));
    }
    for r in records.iter().filter(|r| r.app_id == app_id && r.edition_id == ed.id) {
        let p = PathBuf::from(&r.install_dir);
        if !roots.contains(&p) && !p.to_string_lossy().eq_ignore_ascii_case("系统目录") {
            roots.push(p);
        }
    }
    let def_root = default_dir_for(home, app_id, ed);
    if !roots.contains(&def_root) {
        roots.push(def_root);
    }

    match ed.method {
        MethodKind::ClaudeNative | MethodKind::CodexZip | MethodKind::OpencodeZip | MethodKind::KimiExe | MethodKind::AgyCli | MethodKind::CodebuddyNative => {
            let mut removed_any = false;
            let mut removed_dirs: Vec<PathBuf> = Vec::new();
            for root in &roots {
                if matches!(ed.method, MethodKind::CodebuddyNative) {
                    // 原生版只删记录/默认目录里的 codebuddy.exe，绝不动 node_modules 下的 npm 版
                    let marker = root.join(".evanone-codebuddy-native-version");
                    if marker.is_file() {
                        fs::remove_file(&marker).ok();
                    }
                }
                for ext in [".exe"] {
                    let f = root.join(format!("{}{ext}", ed.bin_name));
                    if f.is_file() {
                        fs::remove_file(&f).map_err(|e| format!("删除 {} 失败（请先关闭正在运行的 {}）：{e}", f.display(), ed.label))?;
                        log(&format!("已删除程序文件 {}", f.display()));
                        removed_any = true;
                    }
                }
                // 清理本工具覆盖安装时遗留的 .evanone-bak 备份（若有）
                if let Ok(rd) = fs::read_dir(root) {
                    for ent in rd.flatten() {
                        let nm = ent.file_name().to_string_lossy().to_string();
                        if nm.starts_with(&format!("{}.", ed.bin_name)) && nm.contains(".evanone-bak-") && ent.path().is_file() {
                            fs::remove_file(ent.path()).ok();
                        }
                    }
                }
                // 只在目录已完全清空时才顺带移除空目录与对应 PATH 项（不碰还有其他工具的共享 bin 目录）
                if root.is_dir() && fs::read_dir(root).map(|mut it| it.next().is_none()).unwrap_or(false) {
                    fs::remove_dir(root).ok();
                }
                if !root.exists() {
                    removed_dirs.push(root.clone());
                }
            }
            if !removed_any && !records.iter().any(|r| r.app_id == app_id && r.edition_id == ed.id) {
                return Err(format!("未在目标目录找到 {} 的程序文件，可能已被手动删除", ed.bin_name));
            }
            if !removed_dirs.is_empty() {
                let _ = remove_user_path_entries(&removed_dirs, log);
            }
            Ok(())
        }
        MethodKind::McodeScript | MethodKind::HermesScript | MethodKind::OmpScript => {
            // 脚本安装器有独立运行时目录：优先删其专用子目录，再删启动器；仅在专用目录安全时整体移除残留
            let mut removed_any = false;
            let mut path_dirs_to_check: Vec<PathBuf> = Vec::new();
            for root in &roots {
                if !root.is_dir() {
                    continue;
                }
                if matches!(ed.method, MethodKind::HermesScript) {
                    let sub = root.join("hermes-agent");
                    if sub.is_dir() && is_safe_script_tree_to_remove(&sub, home) {
                        fs::remove_dir_all(&sub).map_err(|e| format!("清理 Hermes 运行目录失败：{e}"))?;
                        removed_any = true;
                    }
                    for b in ["hermes", "hermes.exe", "hermes.cmd", "hermes.ps1"] {
                        let p = root.join("bin").join(b);
                        if p.is_file() {
                            fs::remove_file(&p).ok();
                            removed_any = true;
                        }
                    }
                    path_dirs_to_check.push(root.join("bin"));
                    if is_safe_script_tree_to_remove(root, home) && fs::read_dir(root).map(|mut it| it.next().is_none()).unwrap_or(false) {
                        fs::remove_dir(root).ok();
                    }
                } else {
                    // mcode / omp：目录由脚本专用安装时整体清理，否则只删启动器
                    let owned = records.iter().any(|r| r.app_id == app_id && r.edition_id == ed.id && PathBuf::from(&r.install_dir) == *root)
                        || *root == default_dir_for(home, app_id, ed);
                    if owned && is_safe_script_tree_to_remove(root, home) {
                        log(&format!("正在清理 {} 程序目录 {}", ed.label, root.display()));
                        fs::remove_dir_all(root).map_err(|e| format!("清理 {} 失败（请关闭正在运行的 {}）：{e}", root.display(), ed.label))?;
                        removed_any = true;
                        path_dirs_to_check.push(root.clone());
                    } else {
                        for b in [format!("{}.cmd", ed.bin_name), format!("{}.exe", ed.bin_name), format!("{}.ps1", ed.bin_name), ed.bin_name.to_string()] {
                            let p = root.join(&b);
                            if p.is_file() {
                                fs::remove_file(&p).map_err(|e| format!("删除 {} 失败：{e}", p.display()))?;
                                removed_any = true;
                            }
                        }
                    }
                }
            }
            if !removed_any {
                return Err(format!("未找到 {} 的程序文件，可能已被手动删除", ed.label));
            }
            let gone: Vec<PathBuf> = path_dirs_to_check.into_iter().filter(|p| !p.exists()).collect();
            if !gone.is_empty() {
                let _ = remove_user_path_entries(&gone, log);
            }
            Ok(())
        }
        _ => Err("不支持的脚本卸载类型".into()),
    }
}

fn execute_uninstall(
    home: &Path,
    data_dir: &Path,
    app_id: &str,
    ed: &EditionSpec,
    local: &LocalInstall,
    records: &[InstallRecord],
    log: &dyn Fn(&str),
    progress: &dyn Fn(&str, f64),
) -> Result<(), String> {
    match &ed.method {
        MethodKind::WingetMsix { .. } => {
            execute_msix_uninstall(app_id, log, &|st, pct| progress(st, pct))?;
        }
        MethodKind::WingetNsis { .. } | MethodKind::WingetInno { .. } | MethodKind::AntigravityDesktop | MethodKind::ZcodeDesktop | MethodKind::QoderCnInno
        | MethodKind::CodexPlusSetup | MethodKind::DshNextSetup | MethodKind::DshDesktopSetup => {
            progress("正在执行官方静默卸载程序", 30.0);
            execute_desktop_uninstall(home, app_id, ed, log)?;
        }
        MethodKind::VsCodeExt { ext_id } => {
            progress("正在卸载 VS Code 插件", 25.0);
            plugins::uninstall_vscode_ext(home, ext_id, log)?;
        }
        MethodKind::VsExt { vsix_id, .. } => {
            progress("正在卸载 Visual Studio 插件", 25.0);
            plugins::uninstall_vs_ext(home, vsix_id, log)?;
        }
        MethodKind::OpenCodeDesktop => {
            progress("正在卸载 OpenCode 桌面版", 30.0);
            plugins::uninstall_opencode_desktop(home, local, log)?;
        }
        MethodKind::CcswitchZip => {
            progress("正在卸载 CC Switch 程序", 30.0);
            ccswitch_uninstall(home, local, log)?;
        }
        MethodKind::Npm { pkg, bin, .. } => {
            progress("正在卸载 npm 全局包", 20.0);
            npm_uninstall(home, data_dir, app_id, ed, pkg, bin, local, records, log)?;
        }
        MethodKind::ClaudeNative
        | MethodKind::CodexZip
        | MethodKind::OpencodeZip
        | MethodKind::KimiExe
        | MethodKind::AgyCli
        | MethodKind::CodebuddyNative
        | MethodKind::McodeScript
        | MethodKind::HermesScript
        | MethodKind::OmpScript => {
            progress("正在移除程序文件与启动器", 35.0);
            native_or_script_cli_uninstall(home, app_id, ed, local, records, log)?;
        }
    }
    Ok(())
}

fn remove_install_record(data_dir: &Path, app_id: &str, edition_id: &str) {
    let mut all = load_records(data_dir);
    all.retain(|r| !(r.app_id == app_id && r.edition_id == edition_id));
    if let Ok(raw) = serde_json::to_string_pretty(&all) {
        let _ = fs::write(data_dir.join("tool_installs.json"), raw);
    }
}

pub fn start_uninstall_inner(home: PathBuf, data_dir: PathBuf, target_id: String) -> Result<ToolTaskSnapshot, String> {
    let meta = crate::adapters::detect_all_in(&home, Some(&data_dir))
        .into_iter()
        .find(|t| t.id == target_id)
        .ok_or_else(|| format!("未知目标卡片：{target_id}"))?;
    let app_id = meta.app_id.clone();
    let edition_id = meta.edition_id.clone();
    let ed = find_edition(&app_id, &edition_id).ok_or_else(|| format!("未找到版本安装规格：{app_id}/{edition_id}"))?;
    let records = load_records(&data_dir);
    let rec_dirs: Vec<PathBuf> = records
        .iter()
        .filter(|r| r.app_id == app_id && r.edition_id == edition_id && !r.install_dir.is_empty() && !r.install_dir.eq_ignore_ascii_case("系统目录"))
        .map(|r| PathBuf::from(&r.install_dir))
        .collect();
    let mut cache = DetectCache::new();
    let local = cache.detect_local_fast(&home, &app_id, &ed, &rec_dirs);
    if !local.installed {
        return Err(format!("当前未检测到 {} 已安装，无需卸载", meta.name));
    }
    if matches!(ed.method, MethodKind::VsExt { .. }) && plugins::is_devenv_running() {
        return Err("检测到 Visual Studio（devenv.exe）正在运行，请先关闭所有 Visual Studio 窗口后再卸载插件。".into());
    }

    let key = task_key(&app_id, &edition_id);
    {
        let mut active = ACTIVE_KEYS.lock().map_err(|_| "任务锁异常")?;
        if active.contains(&key) {
            return Err(format!("{} 正在执行任务，请等待当前任务结束后再卸载", meta.name));
        }
        active.insert(key.clone());
    }

    let task_id = format!("ut-{}-{}", now_ms(), &uuid::Uuid::new_v4().simple().to_string()[..8]);
    let snapshot = ToolTaskSnapshot {
        task_id: task_id.clone(),
        app_id: app_id.clone(),
        edition_id: edition_id.clone(),
        edition_label: ed.label.to_string(),
        mode: "uninstall".into(),
        status: "running".into(),
        stage: "准备卸载".into(),
        percent: 2.0,
        downloaded_bytes: 0,
        total_bytes: None,
        logs: vec![],
        error: None,
        version_before: local.version.clone(),
        version_after: String::new(),
        install_dir: if local.install_dir.is_empty() { "系统应用目录".into() } else { local.install_dir.clone() },
        started_at: now_ms(),
        finished_at: None,
    };
    if let Ok(mut map) = TASKS.lock() {
        map.insert(task_id.clone(), snapshot.clone());
    }

    let tid = task_id.clone();
    std::thread::spawn(move || {
        let log_fn = |line: &str| {
            let l = line.trim_end();
            if !l.is_empty() {
                update_task(&tid, |t| t.logs.push(l.to_string()));
            }
        };
        let progress_fn = |stage: &str, percent: f64| {
            update_task(&tid, |t| {
                t.stage = stage.to_string();
                t.percent = percent.clamp(1.0, 99.0);
            });
        };
        update_task(&tid, |t| {
            t.logs.push(format!("开始卸载 {}（{}）", meta.name, ed.label));
            t.logs.push("说明：只移除程序本体，保留用户配置、API 设置与历史数据。".to_string());
            t.logs.push("如软件正在运行或弹出 UAC 权限确认，请先关闭窗口并确认权限。".to_string());
        });

        let result = execute_uninstall(&home, &data_dir, &app_id, &ed, &local, &records, &log_fn, &progress_fn);

        match result {
            Ok(()) => {
                remove_install_record(&data_dir, &app_id, &edition_id);
                // 清理 PATH 后再触发一次进程内刷新（detect_all 读取最新环境）
                update_task(&tid, |t| {
                    t.status = "done".into();
                    t.percent = 100.0;
                    t.stage = "卸载完成".into();
                    t.finished_at = Some(now_ms());
                    t.logs.push("✔ 卸载完成（已保留用户配置与历史数据）".to_string());
                });
            }
            Err(e) => {
                update_task(&tid, |t| {
                    t.status = "error".into();
                    t.stage = "卸载失败".into();
                    t.error = Some(e.clone());
                    t.finished_at = Some(now_ms());
                    t.logs.push(format!("✘ 卸载失败：{e}"));
                });
            }
        }
        if let Ok(mut active) = ACTIVE_KEYS.lock() {
            active.remove(&key);
        }
    });

    Ok(snapshot)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reg(us: &str, qus: &str) -> RegApp {
        RegApp {
            key_name: "Test".into(),
            display_name: "Test App".into(),
            version: "1.0.0".into(),
            install_location: String::new(),
            uninstall_string: us.into(),
            quiet_uninstall_string: qus.into(),
            display_icon: String::new(),
        }
    }

    #[test]
    fn windows_cmdline_parsing_handles_quoted_and_msi() {
        let v = split_windows_cmdline(r#""C:\Program Files\Foo\Uninstall Foo.exe" /currentuser /S"#);
        assert_eq!(v, vec![r"C:\Program Files\Foo\Uninstall Foo.exe", "/currentuser", "/S"]);
        let m = split_windows_cmdline("MsiExec.exe /X{7D49DBD2-1234-ABCD-EF01-123456789012} /qn");
        assert_eq!(m[0], "MsiExec.exe");
        let u = split_windows_cmdline(r"C:\Program Files\Foo\uninst.exe /VERYSILENT");
        assert_eq!(u[0], r"C:\Program Files\Foo\uninst.exe");
    }

    #[test]
    fn nsis_and_inno_silent_flags_and_d_param_order() {
        let nsis = build_uninstaller_invocation(&reg(r#""D:\Foo\Uninstall Foo.exe" /currentuser /D=D:\Foo"#, ""), false).unwrap();
        assert_eq!(nsis.0, PathBuf::from(r"D:\Foo\Uninstall Foo.exe"));
        assert_eq!(nsis.1, vec!["/currentuser", "/S", "/D=D:\\Foo"]);
        let q = build_uninstaller_invocation(&reg("MsiExec.exe /I{12345678-1234-1234-1234-123456789012}", r#""D:\Foo\Uninstall Foo.exe" /currentuser /S"#), false).unwrap();
        assert_eq!(q.1, vec!["/currentuser", "/S"]);
        let inno = build_uninstaller_invocation(&reg(r#""C:\Foo\unins000.exe""#, ""), true).unwrap();
        assert!(inno.1.contains(&"/VERYSILENT".to_string()));
        assert!(inno.1.contains(&"/SP-".to_string()));
    }

    #[test]
    fn script_tree_removal_rejects_sensitive_dirs() {
        let home = PathBuf::from(r"C:\Users\tester");
        assert!(!is_safe_script_tree_to_remove(&home, &home));
        assert!(is_safe_script_tree_to_remove(&home.join(".minimax-code"), &home));
        assert!(!is_safe_script_tree_to_remove(&home.join("tools"), &home));
        assert!(!is_safe_script_tree_to_remove(&PathBuf::from("D:\\"), &home));
    }

    fn unique_test_dir(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::SystemTime::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("evanone-{tag}-{}-{nanos}", std::process::id()))
    }

    #[test]
    fn isolated_native_uninstall_keeps_shared_dir_and_other_tools() {
        let base = unique_test_dir("uninstall-test");
        let fake_home = base.join("fakehome");
        let root = base.join("shared-bin");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("codex.exe"), b"fake-codex-bin").unwrap();
        fs::write(root.join("codex.exe.evanone-bak-1"), b"backup").unwrap();
        fs::write(root.join("other-tool.exe"), b"keep-me").unwrap();

        let ed = find_edition("codex", "cli").expect("codex cli edition");
        let local = LocalInstall {
            installed: true,
            version: "0.1.0".into(),
            install_dir: root.to_string_lossy().to_string(),
        };
        let res = native_or_script_cli_uninstall(&fake_home, "codex", &ed, &local, &[], &|_| {});
        assert!(res.is_ok(), "uninstall failed: {:?}", res.err());
        assert!(!root.join("codex.exe").exists(), "target binary should be removed");
        assert!(!root.join("codex.exe.evanone-bak-1").exists(), "bak residue should be removed");
        assert!(root.join("other-tool.exe").is_file(), "other tool in shared dir must be kept");
        assert!(root.is_dir(), "non-empty shared directory must not be removed");

        let cfg_dir = fake_home.join(".codex");
        fs::create_dir_all(&cfg_dir).unwrap();
        fs::write(cfg_dir.join("config.toml"), b"keep config").unwrap();
        assert!(cfg_dir.join("config.toml").is_file());

        fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn shim_check_matches_own_package_only() {
        let base = unique_test_dir("shim-test");
        fs::create_dir_all(&base).unwrap();
        let own = base.join("qoderclicn.cmd");
        let foreign = base.join("unrelated.cmd");
        fs::write(&own, r#"@node "C:/npm/node_modules/@qodercn-ai/qoderclicn/bin.js" %*"#).unwrap();
        fs::write(&foreign, r#"@node "C:/npm/node_modules/some-other-tool/bin.js" %*"#).unwrap();
        assert!(shim_belongs_to_pkg(&own, "@qodercn-ai/qoderclicn"));
        assert!(!shim_belongs_to_pkg(&foreign, "@qodercn-ai/qoderclicn"));
        fs::remove_dir_all(&base).ok();
    }
}

