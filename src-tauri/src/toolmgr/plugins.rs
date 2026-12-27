//! 编辑器插件（VS Code / Visual Studio）与特殊原生/桌面版本（CodeBuddy 原生 CLI、OpenCode 桌面版、Qoder CN IDE）的探测与安装卸载。
use super::plans::*;
use super::runtime::*;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

/* ------------------------------ Visual Studio Marketplace 查询 ------------------------------ */

fn marketplace_headers_url() -> &'static str {
    "https://marketplace.visualstudio.com/_apis/public/gallery/extensionquery?api-version=7.1-preview.1"
}

fn fallback_vsix_url(item_id: &str) -> String {
    let (publisher, name) = item_id.split_once('.').unwrap_or((item_id, "extension"));
    format!("https://marketplace.visualstudio.com/_apis/public/gallery/publishers/{publisher}/vsextensions/{name}/latest/vspackage")
}

/// 查询 VS Code 扩展或 VS 扩展在 Marketplace 上的最新版本与 CDN .vsix 直链。
pub fn fetch_vs_marketplace_ext(item_id: &str) -> Result<(String, String), String> {
    let body = json!({
        "filters": [{ "criteria": [{ "filterType": 7, "value": item_id }] }],
        "flags": 55
    });
    let agent = json_http_agent()?;
    let r = agent
        .post(marketplace_headers_url())
        .set("Accept", "application/json;api-version=7.1-preview.1")
        .timeout(Duration::from_secs(20))
        .send_json(body)
        .map_err(|e| format!("Marketplace 查询请求失败：{e}"))?;
    let txt = r.into_string().map_err(|e| format!("读取 Marketplace 响应失败：{e}"))?;
    let v: Value = serde_json::from_str(&txt).map_err(|e| format!("解析 Marketplace JSON 失败：{e}"))?;
    let ext = v
        .get("results").and_then(|r| r.as_array()).and_then(|a| a.first())
        .and_then(|r| r.get("extensions")).and_then(|e| e.as_array()).and_then(|a| a.first())
        .ok_or_else(|| format!("Marketplace 未找到扩展 {item_id}"))?;
    let versions = ext.get("versions").and_then(|x| x.as_array()).cloned().unwrap_or_default();
    let ver = versions.first().and_then(|x| x.get("version")).and_then(|x| x.as_str()).unwrap_or("").to_string();
    if ver.is_empty() {
        return Err(format!("Marketplace 扩展 {item_id} 缺少版本号"));
    }
    let mut vsix_url = String::new();
    for vv in &versions {
        if let Some(files) = vv.get("files").and_then(|f| f.as_array()) {
            for f in files {
                let asset = f.get("assetType").and_then(|s| s.as_str()).unwrap_or("");
                if let Some(src) = f.get("source").and_then(|s| s.as_str()) {
                    if asset == "Microsoft.VisualStudio.Services.VSIXPackage" || src.to_ascii_lowercase().ends_with(".vsix") {
                        vsix_url = src.to_string();
                        break;
                    }
                }
            }
        }
        if !vsix_url.is_empty() {
            break;
        }
    }
    if vsix_url.is_empty() {
        vsix_url = fallback_vsix_url(item_id);
    }
    Ok((ver, vsix_url))
}

/* ------------------------------ VS Code code.cmd 定位与 CLI 调用 ------------------------------ */

static CODE_CMD_CACHE: LazyLock<Mutex<Option<(Instant, Option<PathBuf>)>>> = LazyLock::new(|| Mutex::new(None));

pub fn locate_code_cmd(home: &Path) -> Option<PathBuf> {
    if let Ok(g) = CODE_CMD_CACHE.lock() {
        if let Some((ts, cached)) = &*g {
            if ts.elapsed() < Duration::from_secs(30) {
                if let Some(p) = cached {
                    if p.is_file() {
                        return Some(p.clone());
                    }
                } else {
                    return None;
                }
            }
        }
    }
    let found = locate_code_cmd_uncached(home);
    if let Ok(mut g) = CODE_CMD_CACHE.lock() {
        *g = Some((Instant::now(), found.clone()));
    }
    found
}

fn code_cmd_from_root(root: &Path) -> Option<PathBuf> {
    for cand in [root.join("bin").join("code.cmd"), root.join("bin").join("code.exe"), root.join("code.cmd")] {
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}

fn locate_code_cmd_uncached(home: &Path) -> Option<PathBuf> {
    if let Some(p) = find_bin_on_path("code", home) {
        let ext = p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        if ext == "cmd" || ext == "bat" || ext == "exe" {
            return Some(p);
        }
    }
    // 注册表卸载项（覆盖 D:\Microsoft VS Code 等自定义目录的 User / System 安装）
    for r in read_uninstall_apps() {
        let dn = r.display_name.to_ascii_lowercase();
        if dn.starts_with("microsoft visual studio code") && !dn.contains("insiders") {
            if let Some(root) = dir_from_reg_entry(&r) {
                if let Some(cmd) = code_cmd_from_root(&root) {
                    return Some(cmd);
                }
            }
            // 直接从 UninstallString / DisplayIcon 所在目录推导根目录
            for s in [&r.uninstall_string, &r.display_icon] {
                let clean = s.trim().trim_matches('"');
                if let Some(pos) = clean.to_ascii_lowercase().find(".exe") {
                    if let Some(parent) = PathBuf::from(&clean[..pos + 4]).parent() {
                        if let Some(cmd) = code_cmd_from_root(parent) {
                            return Some(cmd);
                        }
                    }
                }
            }
        }
    }
    let mut fixed: Vec<PathBuf> = vec![
        local_appdata(home).join("Programs/Microsoft VS Code/bin/code.cmd"),
        PathBuf::from(r"C:\Program Files\Microsoft VS Code\bin\code.cmd"),
        PathBuf::from(r"C:\Program Files (x86)\Microsoft VS Code\bin\code.cmd"),
        PathBuf::from(r"D:\Microsoft VS Code\bin\code.cmd"),
    ];
    for p in fixed.drain(..) {
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn run_code_cli(code_cmd: &Path, args: &[&str], home: &Path, timeout: Duration, log: &dyn Fn(&str)) -> Result<(i32, String), String> {
    let ext = code_cmd.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let path_env = format!("{};{}", code_cmd.parent().unwrap_or(home).display(), current_effective_path(home));
    let envs = vec![("PATH".to_string(), path_env)];
    if ext == "cmd" || ext == "bat" {
        let quoted: Vec<String> = args
            .iter()
            .map(|a| if a.chars().any(|c| c.is_whitespace()) { format!("\"{a}\"") } else { a.to_string() })
            .collect();
        let raw = format!("/d /s /c \"\"{}\" {}\"", code_cmd.display(), quoted.join(" "));
        run_process(&cmd_path(), &[], Some(&raw), &envs, None, timeout, &|l| {
            let t = l.trim_end();
            if !t.is_empty() {
                log(t);
            }
        })
    } else {
        let sargs: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        run_process(code_cmd, &sargs, None, &envs, None, timeout, &|l| {
            let t = l.trim_end();
            if !t.is_empty() {
                log(t);
            }
        })
    }
}

/* ------------------------------ VS Code 扩展纯文件探测 ------------------------------ */

pub fn read_obsolete_set(ext_root: &Path) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let raw = match fs::read_to_string(ext_root.join(".obsolete")) {
        Ok(r) => r,
        Err(_) => return out,
    };
    if let Ok(v) = serde_json::from_str::<Value>(&raw) {
        match v {
            Value::Object(m) => {
                for (k, val) in m {
                    if val.as_bool().unwrap_or(true) {
                        out.insert(k.to_ascii_lowercase());
                    }
                }
            }
            Value::Array(arr) => {
                for it in arr {
                    if let Some(s) = it.as_str() {
                        out.insert(s.to_ascii_lowercase());
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn ext_id_from_pkg(pkg_path: &Path) -> Option<(String, String)> {
    let raw = fs::read_to_string(pkg_path).ok()?;
    let v: Value = serde_json::from_str(&raw).ok()?;
    let name = v.get("name")?.as_str()?;
    let publisher = v.get("publisher").and_then(|p| p.as_str()).unwrap_or("");
    let version = v.get("version").and_then(|p| p.as_str()).unwrap_or("").to_string();
    let full = if publisher.is_empty() { name.to_string() } else { format!("{publisher}.{name}") };
    Some((full.to_ascii_lowercase(), version))
}

pub fn vscode_ext_dirs_matching(ext_root: &Path, ext_id: &str) -> Vec<PathBuf> {
    let prefix = format!("{}-", ext_id.to_ascii_lowercase());
    let mut out = Vec::new();
    if let Ok(rd) = fs::read_dir(ext_root) {
        for ent in rd.flatten() {
            if !ent.path().is_dir() {
                continue;
            }
            let fname = ent.file_name().to_string_lossy().to_ascii_lowercase();
            if fname.starts_with(&prefix) {
                out.push(ent.path());
            }
        }
    }
    out
}

pub fn find_vscode_ext_in_dir(ext_root: &Path, ext_id: &str) -> Option<(PathBuf, String)> {
    let obsolete = read_obsolete_set(ext_root);
    let want = ext_id.to_ascii_lowercase();
    let mut best: Option<(PathBuf, String)> = None;
    for dir in vscode_ext_dirs_matching(ext_root, ext_id) {
        let fname = dir.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        if obsolete.contains(&fname) {
            continue;
        }
        let pkg_path = dir.join("package.json");
        if !pkg_path.is_file() {
            continue;
        }
        let (id_from_pkg, ver_from_pkg) = match ext_id_from_pkg(&pkg_path) {
            Some(v) => v,
            None => continue,
        };
        if id_from_pkg != want {
            continue;
        }
        let ver = if !ver_from_pkg.is_empty() {
            ver_from_pkg
        } else {
            fname.split('-').skip(1).next().unwrap_or("").to_string()
        };
        let replace = match &best {
            None => true,
            Some((_, bv)) => version_cmp(&ver, bv).is_gt(),
        };
        if replace {
            best = Some((dir, ver));
        }
    }
    best
}

pub fn find_vscode_ext_local(home: &Path, ext_id: &str) -> Option<(PathBuf, String)> {
    // 多个扩展根目录并存（自定义 VSCODE_EXTENSIONS + 默认 ~/.vscode/extensions）时取版本最高的一份
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(custom) = std::env::var_os("VSCODE_EXTENSIONS").filter(|s| !s.is_empty()) {
        for p in std::env::split_paths(&custom) {
            if !roots.contains(&p) {
                roots.push(p);
            }
        }
    }
    let def_root = home.join(".vscode").join("extensions");
    if !roots.contains(&def_root) {
        roots.push(def_root);
    }
    let mut best: Option<(PathBuf, String)> = None;
    for r in roots {
        if let Some((dir, ver)) = find_vscode_ext_in_dir(&r, ext_id) {
            let replace = match &best {
                None => true,
                Some((_, bv)) => version_cmp(&ver, bv).is_gt(),
            };
            if replace {
                best = Some((dir, ver));
            }
        }
    }
    best
}

pub fn install_vscode_ext(ctx: &ExecCtx, ext_id: &str) -> Result<(String, String), String> {
    let code_cmd = locate_code_cmd(ctx.home).ok_or_else(|| {
        "未检测到 Visual Studio Code 命令行（code.cmd）。请先安装 VS Code（或确认已安装在常规目录），再安装此插件。".to_string()
    })?;
    (ctx.log)(&format!("使用 VS Code CLI：{}", code_cmd.display()));
    (ctx.log)(&format!("正在从官方 VS Marketplace 安装扩展 {ext_id}（最新版）…"));
    (ctx.progress)("正在通过 VS Code 官方 CLI 安装插件", 35.0, 0, None);
    let (code, out) = run_code_cli(&code_cmd, &["--install-extension", ext_id], ctx.home, Duration::from_secs(600), ctx.log)?;
    (ctx.progress)("正在核对插件安装目录与版本", 92.0, 0, None);
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(15) {
        if let Some((dir, ver)) = find_vscode_ext_local(ctx.home, ext_id) {
            (ctx.log)(&format!("扩展已就绪：{}（版本 {}）", dir.display(), if ver.is_empty() { "未知" } else { &ver }));
            (ctx.log)("提示：若 VS Code 正在运行，请在编辑器中执行 Developer: Reload Window 或重启 VS Code 以加载新插件。");
            return Ok((ver, dir.to_string_lossy().to_string()));
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    let tail: Vec<&str> = out.lines().rev().take(8).collect::<Vec<_>>().into_iter().rev().collect();
    Err(format!("VS Code 扩展安装未确认成功（CLI 退出码 {code}）：{}", tail.join(" ")))
}

pub fn uninstall_vscode_ext(home: &Path, ext_id: &str, log: &dyn Fn(&str)) -> Result<(), String> {
    if find_vscode_ext_local(home, ext_id).is_none() {
        return Err("当前未检测到该 VS Code 插件（可能已卸载）".into());
    }
    if let Some(code_cmd) = locate_code_cmd(home) {
        log(&format!("调用 VS Code CLI 卸载扩展：{}", code_cmd.display()));
        match run_code_cli(&code_cmd, &["--uninstall-extension", ext_id], home, Duration::from_secs(180), log) {
            Ok((0, _)) => log("VS Code CLI 卸载命令执行成功"),
            Ok((c, out)) => log(&format!("VS Code CLI 卸载返回退出码 {c}（{}），将继续检查本地目录…", out.lines().take(3).collect::<Vec<_>>().join(" "))),
            Err(e) => log(&format!("调用 VS Code CLI 异常（{e}），将继续检查本地目录…")),
        }
    } else {
        log("未找到 code.cmd，将直接清理属于该扩展的本地目录");
    }

    // 轮询并精确清理确认属于该 publisher.name 的残留扩展目录（绝不触碰配置目录）
    let roots: Vec<PathBuf> = vec![home.join(".vscode").join("extensions")];
    let start = Instant::now();
    loop {
        for root in &roots {
            let obsolete = read_obsolete_set(root);
            for dir in vscode_ext_dirs_matching(root, ext_id) {
                let fname = dir.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
                let obsolete_marked = obsolete.contains(&fname);
                if obsolete_marked && !dir.is_dir() {
                    continue;
                }
                let belongs = match ext_id_from_pkg(&dir.join("package.json")) {
                    Some((pid, _)) => pid == ext_id.to_ascii_lowercase(),
                    None => !obsolete_marked && false,
                };
                if belongs && start.elapsed() >= Duration::from_secs(3) {
                    match fs::remove_dir_all(&dir) {
                        Ok(()) => log(&format!("已清理扩展残留目录 {}", dir.display())),
                        Err(e) => log(&format!("目录 {} 暂时被占用（{}），不影响卸载标记", dir.display(), e)),
                    }
                }
            }
        }
        if find_vscode_ext_local(home, ext_id).is_none() {
            log("已确认扩展不再处于已启用状态（保留所有个人配置与模型文件）");
            return Ok(());
        }
        if start.elapsed() >= Duration::from_secs(15) {
            return Err("VS Code 插件仍在本机扩展目录中，可能被正在运行的 VS Code 锁定。请完全关闭 VS Code 后重试卸载。".into());
        }
        std::thread::sleep(Duration::from_millis(600));
    }
}

/* ------------------------------ Visual Studio 实例与 VSIX 探测 ------------------------------ */

#[derive(Clone, Debug, Serialize)]
pub struct VsInstance {
    pub instance_id: String,
    pub display_name: String,
    pub version: String,
    pub install_path: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct VsInstanceOption {
    pub instance_id: String,
    pub display_name: String,
    pub version: String,
    pub install_path: String,
    pub compatible: bool,
    pub note: String,
}

pub fn vs_major(version: &str) -> u32 {
    version.trim().split('.').next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0)
}

pub fn vs_is_compatible(version: &str, max_vs_major: u32) -> bool {
    let m = vs_major(version);
    m >= 17 && m <= max_vs_major
}

pub fn vs_incompat_note(version: &str, max_vs_major: u32) -> String {
    let m = vs_major(version);
    if m > max_vs_major {
        format!("当前主版本为 {m}（VS 2026 或更新），本插件仅支持 Visual Studio 2022（17.x），不支持该版本")
    } else if m < 17 {
        format!("插件要求 Visual Studio 2022（17.x）及以上，当前实例版本 {version} 过旧")
    } else {
        String::new()
    }
}

pub fn vs_option(inst: &VsInstance, max_vs_major: u32) -> VsInstanceOption {
    let compatible = vs_is_compatible(&inst.version, max_vs_major);
    let note = if compatible {
        "兼容：可安装本 Visual Studio 插件".to_string()
    } else {
        vs_incompat_note(&inst.version, max_vs_major)
    };
    VsInstanceOption {
        instance_id: inst.instance_id.clone(),
        display_name: inst.display_name.clone(),
        version: inst.version.clone(),
        install_path: inst.install_path.clone(),
        compatible,
        note,
    }
}

static VS_CACHE: LazyLock<Mutex<Option<(Instant, Vec<VsInstance>)>>> = LazyLock::new(|| Mutex::new(None));

fn vswhere_path() -> PathBuf {
    let pf86 = std::env::var_os("ProgramFiles(x86)").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Program Files (x86)"));
    pf86.join("Microsoft Visual Studio/Installer/vswhere.exe")
}

pub fn list_vs_instances() -> Vec<VsInstance> {
    if let Ok(g) = VS_CACHE.lock() {
        if let Some((ts, cached)) = &*g {
            if ts.elapsed() < Duration::from_secs(60) {
                return cached.clone();
            }
        }
    }
    let list = list_vs_instances_uncached();
    if let Ok(mut g) = VS_CACHE.lock() {
        *g = Some((Instant::now(), list.clone()));
    }
    list
}

fn list_vs_instances_uncached() -> Vec<VsInstance> {
    let vswhere = vswhere_path();
    if !vswhere.is_file() {
        return Vec::new();
    }
    let args: Vec<String> = ["-all", "-products", "*", "-prerelease", "-format", "json", "-utf8"].iter().map(|s| s.to_string()).collect();
    let mut out = Vec::new();
    if let Ok((0, txt)) = run_process(&vswhere, &args, None, &[], None, Duration::from_secs(15), &|_| {}) {
        let json_part = txt.find('[').map(|pos| &txt[pos..]).unwrap_or("");
        if let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(json_part) {
            for it in arr {
                let inst = VsInstance {
                    instance_id: it.get("instanceId").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    display_name: it.get("displayName").and_then(|x| x.as_str()).unwrap_or("Visual Studio").to_string(),
                    version: it.get("installationVersion").or_else(|| it.get("version")).and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    install_path: it.get("installationPath").or_else(|| it.get("installPath")).and_then(|x| x.as_str()).unwrap_or("").to_string(),
                };
                if !inst.instance_id.is_empty() && !inst.install_path.is_empty() {
                    out.push(inst);
                }
            }
        }
    }
    out
}

fn vsix_installer_path(inst: &VsInstance) -> Option<PathBuf> {
    let p = PathBuf::from(&inst.install_path).join("Common7/IDE/VSIXInstaller.exe");
    if p.is_file() { Some(p) } else { None }
}

pub fn is_devenv_running() -> bool {
    #[cfg(target_os = "windows")]
    {
        let tasklist = std::env::var_os("SystemRoot")
            .map(|r| PathBuf::from(r).join("System32/tasklist.exe"))
            .unwrap_or_else(|| PathBuf::from("tasklist.exe"));
        let args = vec!["/FI".to_string(), "IMAGENAME eq devenv.exe".to_string(), "/NH".to_string()];
        if let Ok((0, out)) = run_process(&tasklist, &args, None, &[], None, Duration::from_secs(10), &|_| {}) {
            return out.to_ascii_lowercase().contains("devenv.exe");
        }
        false
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

fn find_xml_identity(text: &str, want_id: &str) -> Option<String> {
    let low = text.to_ascii_lowercase();
    let pos = low.find("<identity")?;
    let end = low[pos..].find('>')? + pos;
    let tag = &low[pos..=end];
    let id_key = tag.find("id=\"").or_else(|| tag.find("id='"));
    let id_val = id_key.and_then(|k| {
        let quote = tag.as_bytes()[k + 3] as char;
        let rest = &tag[k + 4..];
        rest.find(quote).map(|e| rest[..e].to_string())
    });
    if let Some(iv) = id_val {
        if iv != want_id.to_ascii_lowercase() {
            return None;
        }
    } else if !low.contains(&want_id.to_ascii_lowercase()) {
        return None;
    }
    let ver_key = tag.find("version=\"").or_else(|| tag.find("version='"));
    let ver = ver_key.and_then(|k| {
        let quote = tag.as_bytes()[k + 8] as char;
        let rest = &tag[k + 9..];
        rest.find(quote).map(|e| rest[..e].to_string())
    });
    Some(ver.unwrap_or_default())
}

fn scan_vs_manifests_under(root: &Path, vsix_id: &str, depth: u32, best: &mut Option<(PathBuf, String)>) {
    if depth == 0 {
        return;
    }
    let Ok(rd) = fs::read_dir(root) else { return };
    for ent in rd.flatten() {
        let p = ent.path();
        if p.is_dir() {
            scan_vs_manifests_under(&p, vsix_id, depth - 1, best);
        } else if p.file_name().map(|n| n.to_string_lossy().eq_ignore_ascii_case("extension.vsixmanifest")).unwrap_or(false) {
            if let Ok(mut f) = fs::File::open(&p) {
                let mut buf = vec![0u8; 32 * 1024];
                let n = f.read(&mut buf).unwrap_or(0);
                let txt = String::from_utf8_lossy(&buf[..n]).to_string();
                if let Some(ver) = find_xml_identity(&txt, vsix_id) {
                    let replace = match best {
                        None => true,
                        Some((_, bv)) => version_cmp(&ver, bv).is_gt(),
                    };
                    if replace {
                        if let Some(parent) = p.parent() {
                            *best = Some((parent.to_path_buf(), ver));
                        }
                    }
                }
            }
        }
    }
}

pub fn find_vs_ext_in(local_dir: &Path, vs_instances: &[VsInstance], vsix_id: &str) -> Option<(PathBuf, String)> {
    let mut best: Option<(PathBuf, String)> = None;
    let vs_root = local_dir.join("Microsoft/VisualStudio");
    if let Ok(rd) = fs::read_dir(&vs_root) {
        for ent in rd.flatten() {
            let ext_dir = ent.path().join("Extensions");
            if ext_dir.is_dir() {
                scan_vs_manifests_under(&ext_dir, vsix_id, 3, &mut best);
            }
        }
    }
    for inst in vs_instances {
        let ext_dir = PathBuf::from(&inst.install_path).join("Common7/IDE/Extensions");
        if ext_dir.is_dir() {
            scan_vs_manifests_under(&ext_dir, vsix_id, 3, &mut best);
        }
    }
    best
}

pub fn find_vs_ext_local(local_dir: &Path, vs_instances: &[VsInstance], vsix_id: &str) -> Option<(PathBuf, String)> {
    find_vs_ext_in(local_dir, vs_instances, vsix_id)
}

pub fn vs_host_options(max_vs_major: u32) -> Vec<VsInstanceOption> {
    list_vs_instances().iter().map(|i| vs_option(i, max_vs_major)).collect()
}

/* ------------------------------ VSIX 下载与安装 / 卸载 ------------------------------ */

fn dl_ratio(done: u64, total: Option<u64>) -> f64 {
    match total {
        Some(t) if t > 0 => (done as f64 / t as f64).clamp(0.0, 1.0),
        _ => 0.35,
    }
}

fn download_vsix_zip(item_id: &str, ctx: &ExecCtx) -> Result<(String, PathBuf), String> {
    let (ver, url) = fetch_vs_marketplace_ext(item_id).unwrap_or_else(|_| (String::new(), fallback_vsix_url(item_id)));
    let dest = ctx.tmp_dir.join("package.vsix");
    (ctx.log)(&format!("下载插件包（{}）…", if ver.is_empty() { "Marketplace 最新版".to_string() } else { format!("v{ver}") }));
    download_to_file(&url, &dest, None, &|d, t| (ctx.progress)("正在下载插件包 (.vsix)", 5.0 + dl_ratio(d, t) * 75.0, d, t))?;
    // 部分市场端点返回 gzip 压缩流（1f 8b）而非直接 ZIP（PK），需先解压成 ZIP
    let mut hdr = [0u8; 2];
    let n = fs::File::open(&dest).and_then(|mut f| f.read(&mut hdr)).unwrap_or(0);
    if n == 2 && hdr[0] == 0x1f && hdr[1] == 0x8b {
        (ctx.log)("检测到插件包为 gzip 传输流，正在解压…");
        let ungz = ctx.tmp_dir.join("package-unpacked.vsix");
        let src = fs::File::open(&dest).map_err(|e| format!("打开下载文件失败：{e}"))?;
        let mut out = fs::File::create(&ungz).map_err(|e| format!("创建解压文件失败：{e}"))?;
        let mut gz = flate2::read::GzDecoder::new(src);
        std::io::copy(&mut gz, &mut out).map_err(|e| format!("解压 gzip 插件包失败：{e}"))?;
        drop(out);
        fs::rename(&ungz, &dest).map_err(|e| format!("替换插件包文件失败：{e}"))?;
    }
    let mut hdr2 = [0u8; 2];
    let n2 = fs::File::open(&dest).and_then(|mut f| f.read(&mut hdr2)).unwrap_or(0);
    if n2 != 2 || hdr2[0] != b'P' || hdr2[1] != b'K' {
        return Err("下载得到的插件包不是有效的 VSIX 压缩文件（可能下载被中断或链接失效）".into());
    }
    Ok((ver, dest))
}

pub fn install_vs_ext(ctx: &ExecCtx, item_id: &str, vsix_id: &str, max_vs_major: u32) -> Result<(String, String), String> {
    if is_devenv_running() {
        return Err("检测到 Visual Studio（devenv.exe）正在运行。为避免插件安装挂起，请先关闭所有 Visual Studio 窗口后重试。".into());
    }
    let all = list_vs_instances();
    let inst = if let Some(want_id) = ctx.instance_id.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        let found = all.iter().find(|i| i.instance_id == want_id)
            .ok_or_else(|| format!("未找到所选 Visual Studio 实例（{want_id}），请刷新安装弹窗后重试"))?;
        if !vs_is_compatible(&found.version, max_vs_major) {
            return Err(format!("所选实例「{}」不兼容：{}", found.display_name, vs_incompat_note(&found.version, max_vs_major)));
        }
        found.clone()
    } else {
        all.iter().find(|i| vs_is_compatible(&i.version, max_vs_major))
            .cloned()
            .ok_or_else(|| {
                if all.is_empty() {
                    "未检测到 Visual Studio 实例。请先安装 Visual Studio 2022（本插件不支持 VS Code）。".to_string()
                } else {
                    let list_txt = all.iter().map(|i| format!("{} ({})", i.display_name, i.version)).collect::<Vec<_>>().join("、");
                    format!("本插件仅支持 Visual Studio 2022（17.x）。当前检测到的实例：{list_txt}，均不兼容。")
                }
            })?
    };

    let installer = vsix_installer_path(&inst).ok_or_else(|| format!("在 {} 下未找到 VSIXInstaller.exe", inst.install_path))?;
    (ctx.log)(&format!("目标 Visual Studio 实例：{}（{}，实例 ID {}）", inst.display_name, inst.version, inst.instance_id));
    let (mut ver, vsix) = download_vsix_zip(item_id, ctx)?;
    (ctx.progress)("正在静默安装 Visual Studio 插件", 85.0, 0, None);
    let args = vec![
        "/quiet".to_string(),
        "/norestart".to_string(),
        format!("/instanceIds:{}", inst.instance_id),
        vsix.to_string_lossy().to_string(),
    ];
    (ctx.log)(&format!("执行 VSIXInstaller {}", args.join(" ")));
    let (code, out) = run_process(&installer, &args, None, &[], None, Duration::from_secs(900), ctx.log)?;

    let local_dir = local_appdata(ctx.home);
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(45) {
        if let Some((dir, found_ver)) = find_vs_ext_local(&local_dir, &all, vsix_id) {
            if ver.is_empty() {
                ver = found_ver.clone();
            } else {
                ver = found_ver;
            }
            (ctx.log)(&format!("已确认插件安装到：{}", dir.display()));
            (ctx.log)("提示：下次启动 Visual Studio 时加载该插件；本插件需在插件内登录官方账号使用。");
            return Ok((ver, dir.to_string_lossy().to_string()));
        }
        if code != 0 && code != 3010 && start.elapsed() >= Duration::from_secs(5) {
            let tail: Vec<&str> = out.lines().rev().take(8).collect::<Vec<_>>().into_iter().rev().collect();
            return Err(format!("VSIXInstaller 返回退出码 {code}，安装未完成：{}", tail.join(" ")));
        }
        std::thread::sleep(Duration::from_millis(1000));
    }
    Err(format!("插件安装器已退出（退出码 {code}），但未在目标实例扩展目录中确认安装结果。请打开 Visual Studio「管理扩展」检查。"))
}

pub fn uninstall_vs_ext(home: &Path, vsix_id: &str, log: &dyn Fn(&str)) -> Result<(), String> {
    if is_devenv_running() {
        return Err("检测到 Visual Studio（devenv.exe）正在运行。请先关闭所有 Visual Studio 窗口后再卸载插件。".into());
    }
    let local_dir = local_appdata(home);
    let all = list_vs_instances();
    let Some((dir, ver)) = find_vs_ext_local(&local_dir, &all, vsix_id) else {
        return Err("未在本机 Visual Studio 扩展目录中检测到该插件（可能已卸载）".into());
    };
    log(&format!("找到插件目录：{}（版本 {}）", dir.display(), ver));

    if let Some(inst) = all.iter().find(|i| vsix_installer_path(i).is_some()) {
        if let Some(installer) = vsix_installer_path(inst) {
            let args = vec!["/quiet".to_string(), "/norestart".to_string(), format!("/uninstall:{vsix_id}")];
            log(&format!("执行静默卸载：{} /uninstall:{vsix_id}", installer.display()));
            let (code, out) = run_process(&installer, &args, None, &[], None, Duration::from_secs(600), &|l| {
                if !l.trim().is_empty() {
                    log(l);
                }
            })?;
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(45) {
                if find_vs_ext_local(&local_dir, &all, vsix_id).is_none() {
                    log("已确认插件从 Visual Studio 扩展目录移除（不影响 Visual Studio 本体与个人配置）");
                    return Ok(());
                }
                if code != 0 && code != 3010 && start.elapsed() >= Duration::from_secs(6) {
                    return Err(format!("VSIX 卸载返回退出码 {code}：{}", out.lines().take(5).collect::<Vec<_>>().join(" ")));
                }
                std::thread::sleep(Duration::from_millis(1000));
            }
            return Err("卸载器已退出，但插件仍在扩展目录中。请确认已关闭所有 Visual Studio 窗口后重试。".into());
        }
    }

    // 兜底：仅当目录位于当前用户 VisualStudio 扩展目录下且 manifest 匹配时直接移除
    let user_vs_root = local_dir.join("Microsoft/VisualStudio").to_string_lossy().to_ascii_lowercase();
    if dir.to_string_lossy().to_ascii_lowercase().starts_with(&user_vs_root) {
        fs::remove_dir_all(&dir).map_err(|e| format!("删除插件目录 {} 失败：{e}", dir.display()))?;
        log("已通过移除用户级扩展目录完成卸载");
        return Ok(());
    }
    Err("未找到 VSIXInstaller.exe，无法安全执行官方卸载流程".into())
}

/* ------------------------------ CodeBuddy 原生 CLI（免 Node，与 npm 目录隔离） ------------------------------ */

fn codebuddy_native_repo() -> &'static str {
    "https://acc-1258344699.cos.accelerate.myqcloud.com/@tencent-ai/codebuddy-code/releases/latest"
}

pub fn fetch_codebuddy_native_version() -> Result<String, String> {
    let txt = get_text(codebuddy_native_repo(), 15)?;
    let v = txt.trim().trim_matches('"').trim_start_matches('v');
    if v.is_empty() || v.chars().any(|c| c.is_whitespace()) {
        return Err("获取 CodeBuddy 原生 CLI 最新版本号格式异常".into());
    }
    Ok(v.to_string())
}

/// 仅在记录目录与默认目录中查找原生 codebuddy.exe，不走 PATH（避免把 npm 版 .cmd 误判为原生版）。
pub fn find_codebuddy_native_local(home: &Path, recorded_dirs: &[PathBuf]) -> Option<(PathBuf, String)> {
    let ed = find_edition("codebuddy", "cli_native")?;
    let def = default_dir_for(home, "codebuddy", &ed);
    let mut dirs: Vec<PathBuf> = recorded_dirs.to_vec();
    if !dirs.iter().any(|d| *d == def) {
        dirs.push(def);
    }
    let mut best: Option<(PathBuf, String)> = None;
    for d in dirs {
        let exe = d.join("codebuddy.exe");
        if exe.is_file() {
            let ver = fs::read_to_string(d.join(".evanone-codebuddy-native-version")).unwrap_or_default().trim().to_string();
            let replace = match &best {
                None => true,
                Some((_, bv)) if bv.is_empty() => !ver.is_empty(),
                Some((_, bv)) if !ver.is_empty() => version_cmp(&ver, bv).is_gt(),
                _ => false,
            };
            if replace {
                best = Some((d, ver));
            }
        }
    }
    best
}

/// 官方 `latest` 接口只返回版本号文本，真实文件位于同级 `releases/download/<ver>/`（而非 `releases/latest/download/`）。
pub fn codebuddy_native_download_base(repo_latest: &str, ver: &str) -> String {
    let release_root = repo_latest.trim().trim_end_matches('/').strip_suffix("/latest").unwrap_or(repo_latest.trim().trim_end_matches('/'));
    format!("{release_root}/download/{}", ver.trim().trim_start_matches('v'))
}

pub fn install_codebuddy_native(ctx: &ExecCtx) -> Result<(String, String), String> {
    let repo = codebuddy_native_repo();
    let ver = fetch_codebuddy_native_version()?;
    let zip_name = if cfg!(target_arch = "aarch64") { "codebuddy-code_Windows_ARM64.zip" } else { "codebuddy-code_Windows_x86_64.zip" };
    let base = codebuddy_native_download_base(repo, &ver);
    (ctx.log)(&format!("下载 CodeBuddy 原生 CLI v{ver}（免 Node 原生二进制）…"));
    let sums = get_text(&format!("{base}/checksums.txt"), 15).unwrap_or_default();
    let sha = sums
        .lines()
        .find(|l| l.trim_end().ends_with(zip_name))
        .and_then(|l| l.split_whitespace().next().map(|s| s.to_string()))
        .unwrap_or_default();
    let zip_path = ctx.tmp_dir.join("codebuddy-native.zip");
    let expect = if sha.is_empty() { None } else { Some(HashExpect::Sha256(sha)) };
    download_to_file(&format!("{base}/{zip_name}"), &zip_path, expect.as_ref(), &|d, t| {
        (ctx.progress)("正在下载 CodeBuddy 原生 CLI 压缩包", 5.0 + dl_ratio(d, t) * 80.0, d, t)
    })?;
    fs::create_dir_all(&ctx.dir).map_err(|e| format!("创建安装目录失败：{e}"))?;
    (ctx.progress)("正在解压 codebuddy.exe 并校验", 90.0, 0, None);
    extract_zip_matching(&zip_path, |n| {
        n.replace('\\', "/").to_ascii_lowercase().ends_with("codebuddy.exe")
    }, &ctx.dir.join("codebuddy.exe"))?;
    fs::write(ctx.dir.join(".evanone-codebuddy-native-version"), &ver).ok();
    fs::remove_file(&zip_path).ok();
    if let Err(e) = ensure_user_path(&[ctx.dir.clone()], &[], ctx.log) {
        (ctx.log)(&format!("自动写入用户 PATH 未成功（可手动添加 {}）：{e}", ctx.dir.display()));
    }
    (ctx.log)("注意：若已安装 npm 版 CodeBuddy，两个版本都有 codebuddy 命令，请以 PATH 中靠前目录为准。");
    Ok((ver, ctx.dir.join("codebuddy.exe").to_string_lossy().to_string()))
}

/* ------------------------------ OpenCode 桌面版与 Qoder CN IDE 国内桌面版 ------------------------------ */

pub fn fetch_opencode_desktop_version() -> Option<String> {
    let agent = json_http_agent().ok()?;
    let url = "https://opencode.ai/update/api/latest/desktop/opencode/opencode-desktop-win-x64.exe";
    let r = agent.head(url).timeout(Duration::from_secs(12)).call().ok()?;
    let final_url = r.get_url().to_string();
    let seg = final_url.split("/files/bin/").nth(1).and_then(|s| s.split('/').next()).unwrap_or("");
    if !seg.is_empty() && extract_version_token(seg).is_some() {
        return Some(seg.to_string());
    }
    None
}

pub fn install_opencode_desktop(ctx: &ExecCtx) -> Result<(String, String), String> {
    let url = "https://opencode.ai/update/api/latest/desktop/opencode/opencode-desktop-win-x64.exe";
    let dest = ctx.tmp_dir.join("opencode-desktop-win-x64.exe");
    (ctx.log)("正在从 OpenCode 官方下载桌面版安装包（约 160+ MB）…");
    download_to_file(url, &dest, None, &|d, t| (ctx.progress)("正在下载 OpenCode 桌面版安装包", 5.0 + dl_ratio(d, t) * 75.0, d, t))?;
    fs::create_dir_all(&ctx.dir).map_err(|e| format!("创建安装目录失败：{e}"))?;
    let log_file = ctx.tmp_dir.join("opencode-desktop-install.log");
    let args = vec![
        "--silent".to_string(),
        "--dir".to_string(),
        ctx.dir.to_string_lossy().to_string(),
        "--log".to_string(),
        log_file.to_string_lossy().to_string(),
    ];
    (ctx.progress)("正在静默安装 OpenCode 桌面版", 84.0, 0, None);
    (ctx.log)(&format!("执行官方静默安装：{} --silent --dir {}", dest.display(), ctx.dir.display()));
    let (code, out) = run_process(&dest, &args, None, &[], None, Duration::from_secs(900), ctx.log)?;
    let log_tail = fs::read_to_string(&log_file).unwrap_or_default().lines().rev().take(12).collect::<Vec<_>>().join("\n");
    if code != 0 {
        return Err(format!("OpenCode 桌面版安装器退出码 {code}：{}\n{log_tail}", out.lines().take(5).collect::<Vec<_>>().join(" ")));
    }
    // 安装器可能立即返回并由子进程收尾，轮询注册表与目标目录确认
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(45) {
        for r in read_uninstall_apps() {
            if desktop_reg_matches("opencode", "desktop", &r.display_name, &r.uninstall_string) {
                let dir = dir_from_reg_entry(&r).map(|p| p.to_string_lossy().to_string()).unwrap_or_else(|| ctx.dir.to_string_lossy().to_string());
                let ver = if r.version.is_empty() { fetch_opencode_desktop_version().unwrap_or_default() } else { r.version.clone() };
                (ctx.log)(&format!("OpenCode 桌面版已安装：{dir}"));
                return Ok((ver, dir));
            }
        }
        if let Some(exe) = find_opencode_desktop_exe(&ctx.dir) {
            let ver = fetch_opencode_desktop_version().unwrap_or_default();
            let dir = exe.parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_else(|| ctx.dir.to_string_lossy().to_string());
            return Ok((ver, dir));
        }
        std::thread::sleep(Duration::from_millis(1000));
    }
    Err("安装器已结束，但未在目标目录确认到 OpenCode 桌面版主程序，请检查安装日志或杀毒拦截。".into())
}

pub fn find_opencode_desktop_exe(dir: &Path) -> Option<PathBuf> {
    let fixed = [dir.join("opencode-desktop.exe"), dir.join("OpenCode.exe"), dir.join("opencode.exe")];
    for f in fixed {
        if f.is_file() {
            return Some(f);
        }
    }
    if let Ok(rd) = fs::read_dir(dir) {
        for ent in rd.flatten() {
            let p = ent.path();
            if p.is_file() {
                let n = ent.file_name().to_string_lossy().to_ascii_lowercase();
                if n.ends_with(".exe") && n.contains("opencode") && !n.starts_with("unins") && !n.starts_with("uninstall") && !n.starts_with("update") {
                    return Some(p);
                }
            }
        }
    }
    None
}

pub fn find_opencode_desktop_local(reg_apps: &[RegApp], recorded_dirs: &[PathBuf], def_dir: &Path) -> LocalInstall {
    if let Some(r) = best_desktop_reg_entry("opencode", "desktop", reg_apps) {
        let dir = dir_from_reg_entry(r).map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
        return LocalInstall { installed: true, version: r.version.clone(), install_dir: dir };
    }
    let mut dirs: Vec<PathBuf> = recorded_dirs.to_vec();
    if !dirs.iter().any(|d| *d == def_dir) {
        dirs.push(def_dir.to_path_buf());
    }
    for d in dirs {
        if d.to_string_lossy().is_empty() {
            continue;
        }
        if let Some(exe) = find_opencode_desktop_exe(&d) {
            return LocalInstall {
                installed: true,
                version: String::new(),
                install_dir: exe.parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default(),
            };
        }
    }
    LocalInstall::default()
}

pub fn uninstall_opencode_desktop(home: &Path, local: &LocalInstall, log: &dyn Fn(&str)) -> Result<(), String> {
    let reg_apps = read_uninstall_apps();
    let target_reg = reg_apps.iter().find(|r| desktop_reg_matches("opencode", "desktop", &r.display_name, &r.uninstall_string)).cloned();
    if let Some(r) = target_reg {
        // OpenCode 自研安装器的卸载器跟随安装目录；注册表 UninstallString 优先
        let cmdline = if r.quiet_uninstall_string.trim().is_empty() { r.uninstall_string.trim() } else { r.quiet_uninstall_string.trim() };
        let toks = super::uninstall::split_windows_cmdline(cmdline);
        let (program, mut args) = if toks.is_empty() {
            (PathBuf::new(), Vec::new())
        } else {
            (PathBuf::from(&toks[0]), toks[1..].to_vec())
        };
        args.retain(|a| a != "--launch");
        if !args.iter().any(|a| a == "--silent" || a == "/S" || a == "/VERYSILENT") {
            args.push("--silent".to_string());
        }
        if !args.iter().any(|a| a == "--uninstall" || a.starts_with("--uninstall")) {
            args.push("--uninstall".to_string());
        }
        if program.is_file() {
            log(&format!("正在卸载 OpenCode 桌面版（{}）…", program.display()));
            let (code, out) = run_process(&program, &args, None, &[], None, Duration::from_secs(600), &|l| if !l.trim().is_empty() { log(l) })?;
            if code == 0 || code == 3010 {
                std::thread::sleep(Duration::from_secs(2));
                return Ok(());
            }
            log(&format!("卸载器返回退出码 {code}（{}），尝试备用卸载方式…", out.lines().take(3).collect::<Vec<_>>().join(" ")));
        }
    }
    // 备用：在安装目录查找 uninstaller 或主程序 --uninstall
    let mut dirs: Vec<PathBuf> = Vec::new();
    if !local.install_dir.is_empty() {
        dirs.push(PathBuf::from(&local.install_dir));
    }
    dirs.push(home.join("AppData/Local/Programs/OpenCode"));
    for d in dirs {
        if let Ok(rd) = fs::read_dir(&d) {
            for ent in rd.flatten() {
                let nm = ent.file_name().to_string_lossy().to_ascii_lowercase();
                if nm.ends_with(".exe") && (nm.starts_with("uninstall") || nm.starts_with("unins")) {
                    let p = ent.path();
                    let args = vec!["--silent".to_string(), "--uninstall".to_string()];
                    let (code, _) = run_process(&p, &args, None, &[], None, Duration::from_secs(600), &|_| {})?;
                    if code == 0 {
                        return Ok(());
                    }
                }
            }
        }
        if let Some(exe) = find_opencode_desktop_exe(&d) {
            let args = vec!["--uninstall".to_string(), "--silent".to_string()];
            log(&format!("尝试主程序卸载参数：{} --uninstall --silent", exe.display()));
            let (code, _) = run_process(&exe, &args, None, &[], None, Duration::from_secs(300), &|_| {})?;
            if code == 0 {
                return Ok(());
            }
        }
    }
    Err("未能定位 OpenCode 桌面版的卸载程序（可能已被手动删除）".into())
}

pub fn install_qoder_cn_ide(ctx: &ExecCtx) -> Result<(String, String), String> {
    let url = "https://qoder-ide-cn.oss-cn-hangzhou.aliyuncs.com/qoder/release/lastest/QoderCNIDEUserSetup-x64.exe";
    let dest = ctx.tmp_dir.join("QoderCNIDEUserSetup-x64.exe");
    (ctx.log)("正在从 Qoder 国内官网下载 Qoder CN IDE 安装包（约 215 MB）…");
    download_to_file(url, &dest, None, &|d, t| (ctx.progress)("正在下载 Qoder CN IDE 国内安装包", 5.0 + dl_ratio(d, t) * 75.0, d, t))?;
    (ctx.progress)("正在静默安装 Qoder CN IDE（Inno Setup）", 85.0, 0, None);
    super::plans::exec_inno(&dest, &ctx.dir, ctx)?;
    fs::remove_file(&dest).ok();
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(30) {
        for r in read_uninstall_apps() {
            if desktop_reg_matches("qoder", "desktop_cn", &r.display_name, &r.uninstall_string) {
                let dir = dir_from_reg_entry(&r).map(|p| p.to_string_lossy().to_string()).unwrap_or_else(|| ctx.dir.to_string_lossy().to_string());
                return Ok((r.version.clone(), dir));
            }
        }
        std::thread::sleep(Duration::from_millis(1000));
    }
    Ok((String::new(), ctx.dir.to_string_lossy().to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vs_compatibility_rules() {
        assert!(vs_is_compatible("17.14.37906.3", 17));
        assert!(vs_is_compatible("17.0.0", 17));
        assert!(!vs_is_compatible("18.13.12412.241", 17));
        assert!(!vs_is_compatible("16.11.0", 17));
        assert!(vs_incompat_note("18.13.12412.241", 17).contains("2022"));
    }

    #[test]
    fn vsix_manifest_identity_matching() {
        let xml = r#"<Vsix xmlns="http://schemas.microsoft.com/developer/vsx-schema/2011"><Metadata><Identity Id="TencentCloudAICodeAssistant.4cc90f7d-6c9c-422e-ba3b-b6762be1e43b" Version="4.12.12419" Publisher="Tencent Cloud" /></Metadata></Vsix>"#;
        assert_eq!(find_xml_identity(xml, "tencentcloudaicodeassistant.4cc90f7d-6c9c-422e-ba3b-b6762be1e43b").as_deref(), Some("4.12.12419"));
        assert!(find_xml_identity(xml, "other.ext").is_none());
    }

    #[test]
    fn vscode_ext_scan_respects_obsolete_and_highest_version() {
        let root = std::env::temp_dir().join(format!("evanone-vsx-test-{}-{}", std::process::id(), uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        for (folder, ver) in [("anthropic.claude-code-2.1.10", "2.1.10"), ("anthropic.claude-code-2.1.20", "2.1.20")] {
            let d = root.join(folder);
            fs::create_dir_all(&d).unwrap();
            fs::write(d.join("package.json"), format!(r#"{{"publisher":"anthropic","name":"claude-code","version":"{ver}"}}"#)).unwrap();
        }
        assert_eq!(find_vscode_ext_in_dir(&root, "anthropic.claude-code").unwrap().1, "2.1.20");
        // .obsolete 标记卸载后忽略该目录
        fs::write(root.join(".obsolete"), r#"{"anthropic.claude-code-2.1.20":true}"#).unwrap();
        assert_eq!(find_vscode_ext_in_dir(&root, "anthropic.claude-code").unwrap().1, "2.1.10");
        // 全部 obsolete 后视为未安装
        fs::write(root.join(".obsolete"), r#"["anthropic.claude-code-2.1.20","anthropic.claude-code-2.1.10"]"#).unwrap();
        assert!(find_vscode_ext_in_dir(&root, "anthropic.claude-code").is_none());
        fs::remove_dir_all(&root).ok();
    }
}

#[cfg(test)]
mod real_env_smoke_tests {
    use super::*;

    #[test]
    #[ignore]
    fn real_plugin_env_and_marketplace_smoke() {
        let home = PathBuf::from(std::env::var("USERPROFILE").unwrap());
        let cc = locate_code_cmd(&home);
        println!("code.cmd = {:?}", cc);
        assert!(cc.is_some(), "should locate code.cmd on this machine");
        let insts = list_vs_instances();
        for i in &insts {
            let o = vs_option(i, 17);
            println!("VS instance: {} {} major_compat={} note={}", i.display_name, i.version, o.compatible, o.note);
        }
        assert!(insts.iter().any(|i| vs_is_compatible(&i.version, 17)), "VS 2022 should be compatible");
        assert!(insts.iter().any(|i| !vs_is_compatible(&i.version, 17)), "VS 2026 should be marked incompatible");

        let (v_cb, u_cb) = fetch_vs_marketplace_ext("Tencent-Cloud.coding-copilot").unwrap();
        println!("codebuddy vsix latest: {v_cb} -> {u_cb}");
        assert!(!v_cb.is_empty() && (u_cb.contains("VSIXPackage") || u_cb.ends_with(".vsix")), "unexpected url {u_cb}");

        let (v_vs, _u_vs) = fetch_vs_marketplace_ext("Tencent-Cloud.coding-copilot-vs").unwrap_or_default();
        println!("codebuddy VS plugin marketplace version: {v_vs}");

        let n_ver = fetch_codebuddy_native_version().unwrap();
        println!("codebuddy native version: {n_ver}");
        assert!(!n_ver.is_empty());

        println!("opencode desktop version: {:?}", fetch_opencode_desktop_version());
        let desktop_reg_cn = desktop_reg_matches("qoder", "desktop_cn", "Qoder CN IDE", "D://Qoder CN IDE//unins000.exe");
        let desktop_reg_intl_on_cn = desktop_reg_matches("qoder", "desktop", "Qoder CN IDE", "D://Qoder CN IDE//unins000.exe");
        assert!(desktop_reg_cn && !desktop_reg_intl_on_cn);
    }
}

