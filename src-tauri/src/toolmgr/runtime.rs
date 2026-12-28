use flate2::read::DeflateDecoder;
use sha2::{Digest, Sha256, Sha512};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub enum HashExpect {
    Sha256(String),
    Sha512(String),
}

impl HashExpect {
    pub fn hex(&self) -> &str {
        match self {
            HashExpect::Sha256(s) | HashExpect::Sha512(s) => s.trim(),
        }
    }
}

pub fn hex_lower(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

pub fn powershell_path() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Some(root) = std::env::var_os("SystemRoot") {
            let p = PathBuf::from(root).join("System32/WindowsPowerShell/v1.0/powershell.exe");
            if p.is_file() {
                return p;
            }
        }
    }
    PathBuf::from("powershell")
}

pub fn cmd_path() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Some(root) = std::env::var_os("SystemRoot") {
            let p = PathBuf::from(root).join("System32/cmd.exe");
            if p.is_file() {
                return p;
            }
        }
    }
    PathBuf::from("cmd")
}

#[cfg(target_os = "windows")]
fn system_proxy_url() -> Option<String> {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = hkcu
        .open_subkey_with_flags(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings", KEY_READ)
        .ok()?;
    let enabled: u32 = key.get_value("ProxyEnable").unwrap_or(0);
    if enabled != 1 {
        return None;
    }
    let raw: String = key.get_value("ProxyServer").ok()?;
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let mut url = if raw.contains('=') {
        let mut found = None;
        for part in raw.split(';') {
            let kv: Vec<&str> = part.splitn(2, '=').collect();
            if kv.len() == 2 && (kv[0].trim().eq_ignore_ascii_case("https") || kv[0].trim().eq_ignore_ascii_case("http")) {
                if kv[0].trim().eq_ignore_ascii_case("https") || found.is_none() {
                    found = Some(kv[1].trim().to_string());
                }
            }
        }
        match found {
            Some(v) if !v.is_empty() => v,
            _ => return None,
        }
    } else {
        raw.to_string()
    };
    if !url.contains("://") {
        url = format!("http://{url}");
    }
    Some(url)
}

#[cfg(not(target_os = "windows"))]
fn system_proxy_url() -> Option<String> {
    None
}

pub fn proxy_env_pairs() -> Vec<(String, String)> {
    let mut out = Vec::new();
    let has_https = ["HTTPS_PROXY", "https_proxy", "HTTP_PROXY", "http_proxy"]
        .iter()
        .any(|k| std::env::var_os(k).map(|v| !v.is_empty()).unwrap_or(false));
    if !has_https {
        if let Some(p) = system_proxy_url() {
            out.push(("HTTP_PROXY".into(), p.clone()));
            out.push(("http_proxy".into(), p.clone()));
            out.push(("HTTPS_PROXY".into(), p.clone()));
            out.push(("https_proxy".into(), p.clone()));
        }
    }
    out
}

/// ureq 的 native-tls 需要显式传入 TLS connector；大文件下载不设置整体超时，只限制连接/单次读取超时。
pub fn http_agent() -> Result<ureq::Agent, String> {
    let tls = native_tls::TlsConnector::new().map_err(|e| format!("初始化系统 TLS 失败：{e}"))?;
    let mut b = ureq::AgentBuilder::new()
        .tls_connector(Arc::new(tls))
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(90))
        .timeout_write(Duration::from_secs(60))
        .redirects(10)
        .user_agent("EvanoneConnect/0.6");
    if let Some(p) = system_proxy_url() {
        if let Ok(proxy) = ureq::Proxy::new(&p) {
            b = b.proxy(proxy);
        }
    }
    Ok(b.build())
}

/// 不跟随 302 跳转的 HTTP 客户端：用于只读取下载接口 Location 而避免直接拉取大安装包。
pub fn http_agent_no_redirect() -> Result<ureq::Agent, String> {
    let tls = native_tls::TlsConnector::new().map_err(|e| format!("初始化系统 TLS 失败：{e}"))?;
    let mut b = ureq::AgentBuilder::new()
        .tls_connector(Arc::new(tls))
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(30))
        .redirects(0)
        .user_agent("EvanoneConnect/0.8");
    if let Some(p) = system_proxy_url() {
        if let Ok(proxy) = ureq::Proxy::new(&p) {
            b = b.proxy(proxy);
        }
    }
    Ok(b.build())
}

/// 供拉取供应商模型列表等 API JSON 请求使用：带系统代理与常规超时。
pub fn json_http_agent() -> Result<ureq::Agent, String> {
    let tls = native_tls::TlsConnector::new().map_err(|e| format!("初始化系统 TLS 失败：{e}"))?;
    let mut b = ureq::AgentBuilder::new()
        .tls_connector(Arc::new(tls))
        .timeout_connect(Duration::from_secs(10))
        .timeout(Duration::from_secs(25))
        .redirects(5)
        .user_agent("EvanoneConnect/0.7");
    if let Some(p) = system_proxy_url() {
        if let Ok(proxy) = ureq::Proxy::new(&p) {
            b = b.proxy(proxy);
        }
    }
    Ok(b.build())
}

pub fn get_text(url: &str, timeout_secs: u64) -> Result<String, String> {
    let agent = http_agent()?;
    let mut last = String::new();
    for attempt in 0..3 {
        let req = agent.get(url).set("Accept", "application/json, text/plain, */*").timeout(Duration::from_secs(timeout_secs));
        match req.call() {
            Ok(r) => {
                let code = r.status();
                let body = r.into_string().map_err(|e| format!("读取响应失败：{e}"))?;
                if !(200..300).contains(&code) {
                    last = format!("HTTP {code}");
                } else {
                    return Ok(body);
                }
            }
            Err(e) => last = format!("{e}"),
        }
        if attempt < 2 {
            std::thread::sleep(Duration::from_millis(600 * (attempt + 1) as u64));
        }
    }
    Err(format!("请求失败（{url}）：{last}"))
}

/// 流式下载文件到目标路径，边写边算哈希并回调进度（done_bytes, total_bytes）。
pub fn download_to_file(
    url: &str,
    dest: &Path,
    expect: Option<&HashExpect>,
    progress: &dyn Fn(u64, Option<u64>),
) -> Result<u64, String> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建目录失败 {}：{e}", parent.display()))?;
    }
    let tmp = dest.with_extension(format!("part-{}", uuid::Uuid::new_v4().simple()));
    let result = download_inner(url, &tmp, expect, progress);
    match result {
        Ok(size) => {
            replace_file_path(&tmp, dest)?;
            Ok(size)
        }
        Err(e) => {
            fs::remove_file(&tmp).ok();
            Err(e)
        }
    }
}

fn download_inner(
    url: &str,
    tmp: &Path,
    expect: Option<&HashExpect>,
    progress: &dyn Fn(u64, Option<u64>),
) -> Result<u64, String> {
    let mut last_err = String::new();
    for attempt in 0..3 {
        match download_once(url, tmp, expect, progress) {
            Ok(n) => return Ok(n),
            Err(e) => {
                last_err = e;
                // 校验失败重下无意义时由上层换源；网络中断类错误在这里重试
                if attempt < 2 {
                    std::thread::sleep(Duration::from_millis(1000 * (attempt + 1) as u64));
                }
            }
        }
    }
    Err(last_err)
}

fn download_once(
    url: &str,
    tmp: &Path,
    expect: Option<&HashExpect>,
    progress: &dyn Fn(u64, Option<u64>),
) -> Result<u64, String> {
    let agent = http_agent()?;
    let r = agent.get(url).call().map_err(|e| format!("下载连接失败：{e}"))?;
    let status = r.status();
    if !(200..300).contains(&status) {
        return Err(format!("下载返回 HTTP {status}"));
    }
    let total = r.header("Content-Length").and_then(|s| s.parse::<u64>().ok());
    let mut reader = r.into_reader();
    let mut file = File::create(tmp).map_err(|e| format!("创建临时下载文件失败：{e}"))?;
    let mut buf = vec![0u8; 128 * 1024];
    let mut done: u64 = 0;
    let mut h256 = Sha256::new();
    let mut h512 = Sha512::new();
    let mut last_tick = Instant::now() - Duration::from_millis(500);
    progress(0, total);
    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("下载中断：{e}"))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n]).map_err(|e| format!("写入临时文件失败：{e}"))?;
        done += n as u64;
        if expect.is_some() {
            match expect {
                Some(HashExpect::Sha256(_)) => h256.update(&buf[..n]),
                Some(HashExpect::Sha512(_)) => h512.update(&buf[..n]),
                None => {}
            }
        }
        if last_tick.elapsed() >= Duration::from_millis(250) {
            progress(done, total);
            last_tick = Instant::now();
        }
    }
    file.flush().ok();
    drop(file);
    if done == 0 {
        return Err("下载内容为空".into());
    }
    if let Some(exp) = expect {
        let want = exp.hex().to_ascii_lowercase();
        let got = match exp {
            HashExpect::Sha256(_) => {
                let out = h256.finalize();
                hex_lower(&out[..])
            }
            HashExpect::Sha512(_) => {
                let out = h512.finalize();
                hex_lower(&out[..])
            }
        };
        if !want.is_empty() && want != got {
            return Err(format!("SHA 校验不一致（期望 {}…，实际 {}…）", &want[..want.len().min(12)], &got[..12]));
        }
    }
    progress(done, total);
    Ok(done)
}

/// 用临时文件 + 同卷 rename 替换目标；目标 exe 正在运行时先改名旧文件再替换，兼容 Windows 文件锁。
pub fn atomic_write_bytes(dest: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建目录失败 {}：{e}", parent.display()))?;
        // 顺手清理本工具留下的旧 .bak 文件（若未被锁）
        if let Ok(rd) = fs::read_dir(parent) {
            for ent in rd.flatten() {
                let name = ent.file_name().to_string_lossy().to_string();
                if name.contains(".evanone-bak-") {
                    let _ = fs::remove_file(ent.path());
                }
            }
        }
    }
    let fname = dest.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "file".into());
    let tmp = dest.with_file_name(format!("{fname}.evanone-new-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]));
    {
        let mut f = File::create(&tmp).map_err(|e| format!("创建临时文件失败 {}：{e}", tmp.display()))?;
        f.write_all(bytes).map_err(|e| format!("写入文件失败：{e}"))?;
        f.sync_all().ok();
    }
    replace_file_path(&tmp, dest)
}

/// 把已下载好的临时文件原子移动到 dest（跨目录或同目录均可；同目录下退化为单次 rename）。
pub fn install_downloaded_file(src_tmp: &Path, dest: &Path) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建目录失败：{e}"))?;
    }
    replace_file_path(src_tmp, dest)
}

fn replace_file_path(src_tmp: &Path, dest: &Path) -> Result<(), String> {
    // 跨目录/跨卷时先把临时文件搬到 dest 所在目录，保证后续 rename 都在同一卷内
    if src_tmp.parent() != dest.parent() {
        let parent = dest.parent().ok_or_else(|| "目标路径无父目录".to_string())?;
        fs::create_dir_all(parent).map_err(|e| format!("创建目录失败 {}：{e}", parent.display()))?;
        let fname = src_tmp.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "tmp".into());
        let staged = parent.join(format!("{fname}.staged-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]));
        if fs::rename(src_tmp, &staged).is_err() {
            fs::copy(src_tmp, &staged).map_err(|e| format!("移动临时文件失败：{e}"))?;
            fs::remove_file(src_tmp).ok();
        }
        return replace_file_path_same_dir(&staged, dest);
    }
    replace_file_path_same_dir(src_tmp, dest)
}

fn replace_file_path_same_dir(src_tmp: &Path, dest: &Path) -> Result<(), String> {
    if dest.exists() {
        let fname = dest.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "file".into());
        let bak = dest.with_file_name(format!("{fname}.evanone-bak-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]));
        fs::rename(dest, &bak).map_err(|e| format!("目标文件正被占用，请先关闭正在运行的该应用后重试（{}）：{e}", dest.display()))?;
        match fs::rename(src_tmp, dest) {
            Ok(()) => {
                fs::remove_file(&bak).ok();
                Ok(())
            }
            Err(e) => {
                // 尝试把备份恢复，避免把用户文件弄丢
                let _ = fs::rename(&bak, dest);
                Err(format!("替换文件失败（{}）：{e}", dest.display()))
            }
        }
    } else {
        fs::rename(src_tmp, dest).map_err(|e| format!("移动文件失败：{e}"))
    }
}

/* ---------------- ZIP 纯 Rust 读取（支持 store / deflate，含 ZIP64 偏移兼容） ---------------- */

#[derive(Debug, Clone)]
pub struct ZipEntry {
    pub name: String,
    pub method: u16,
    pub csize: u64,
    pub usize: u64,
    pub local_off: u64,
    pub is_dir: bool,
}

fn rd_u16(b: &[u8], off: usize) -> Result<u16, String> {
    b.get(off..off + 2)
        .map(|s| u16::from_le_bytes([s[0], s[1]]))
        .ok_or_else(|| "ZIP 结构越界".to_string())
}
fn rd_u32(b: &[u8], off: usize) -> Result<u32, String> {
    b.get(off..off + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        .ok_or_else(|| "ZIP 结构越界".to_string())
}
fn rd_u64(b: &[u8], off: usize) -> Result<u64, String> {
    b.get(off..off + 8)
        .map(|s| u64::from_le_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]))
        .ok_or_else(|| "ZIP 结构越界".to_string())
}

pub fn list_zip_entries(zip_path: &Path) -> Result<Vec<ZipEntry>, String> {
    let mut f = File::open(zip_path).map_err(|e| format!("打不开压缩包：{e}"))?;
    let flen = f.metadata().map_err(|e| format!("读取压缩包信息失败：{e}"))?.len();
    if flen < 22 {
        return Err("压缩包过小，不是有效 ZIP".into());
    }
    let tail_len = flen.min(66_000);
    f.seek(SeekFrom::End(-(tail_len as i64))).map_err(|e| format!("{e}"))?;
    let mut tail = vec![0u8; tail_len as usize];
    f.read_exact(&mut tail).map_err(|e| format!("读取 ZIP 目录失败：{e}"))?;

    let mut pos = tail.len();
    let mut eocd = None;
    while pos >= 4 {
        let idx = match tail[..pos].windows(4).rposition(|w| w == b"PK\x05\x06") {
            Some(i) => i,
            None => break,
        };
        pos = idx;
        if idx + 22 <= tail.len() {
            let total = rd_u16(&tail, idx + 10)?;
            let cd_size = rd_u32(&tail, idx + 12)?;
            let cd_off = rd_u32(&tail, idx + 16)?;
            if total > 0 && cd_size > 0 && (cd_off as u64) < flen {
                eocd = Some((total as u64, cd_size as u64, cd_off as u64, idx));
                break;
            }
        }
    }
    let (total, cd_size, cd_off) = match eocd {
        Some((t, s, o, idx)) => {
            // ZIP64 locator sits 20 bytes right before EOCD
            if (o == 0xFFFF_FFFF || s == 0xFFFF_FFFF || t == 0xFFFF) && idx >= 20 {
                let loc_off = idx - 20;
                if &tail[loc_off..loc_off + 4] == b"PK\x06\x07" {
                    let z64_off = rd_u64(&tail, loc_off + 8)?;
                    f.seek(SeekFrom::Start(z64_off)).map_err(|e| format!("{e}"))?;
                    let mut h = [0u8; 56];
                    f.read_exact(&mut h).map_err(|e| format!("读取 ZIP64 EOCD 失败：{e}"))?;
                    (rd_u64(&h, 32)?, rd_u64(&h, 40)?, rd_u64(&h, 48)?)
                } else {
                    (t, s, o)
                }
            } else {
                (t, s, o)
            }
        }
        None => return Err("找不到 ZIP 中央目录（文件可能未下载完整）".into()),
    };
    if cd_size > 256 * 1024 * 1024 || cd_off + cd_size > flen {
        return Err("ZIP 中央目录大小异常".into());
    }
    f.seek(SeekFrom::Start(cd_off)).map_err(|e| format!("{e}"))?;
    let mut cd = vec![0u8; cd_size as usize];
    f.read_exact(&mut cd).map_err(|e| format!("读取 ZIP 中央目录失败：{e}"))?;
    let mut out = Vec::new();
    let mut p = 0usize;
    for _ in 0..total {
        if p + 46 > cd.len() || &cd[p..p + 4] != b"PK\x01\x02" {
            break;
        }
        let method = rd_u16(&cd, p + 10)?;
        let mut csize = rd_u32(&cd, p + 20)? as u64;
        let mut usize_v = rd_u32(&cd, p + 24)? as u64;
        let nlen = rd_u16(&cd, p + 28)? as usize;
        let elen = rd_u16(&cd, p + 30)? as usize;
        let clen = rd_u16(&cd, p + 32)? as usize;
        let mut local_off = rd_u32(&cd, p + 42)? as u64;
        if p + 46 + nlen > cd.len() {
            break;
        }
        let name = String::from_utf8_lossy(&cd[p + 46..p + 46 + nlen]).to_string();
        let extra = cd.get(p + 46 + nlen..p + 46 + nlen + elen).unwrap_or(&[]);
        let mut ep = 0usize;
        while ep + 4 <= extra.len() {
            let tag = u16::from_le_bytes([extra[ep], extra[ep + 1]]) as u64;
            let esz = u16::from_le_bytes([extra[ep + 2], extra[ep + 3]]) as usize;
            if tag == 1 {
                let mut q = ep + 4;
                let end = (ep + 4 + esz).min(extra.len());
                if usize_v == 0xFFFF_FFFF && q + 8 <= end {
                    usize_v = rd_u64(extra, q)?;
                    q += 8;
                }
                if csize == 0xFFFF_FFFF && q + 8 <= end {
                    csize = rd_u64(extra, q)?;
                    q += 8;
                }
                if local_off == 0xFFFF_FFFF && q + 8 <= end {
                    local_off = rd_u64(extra, q)?;
                }
                break;
            }
            ep += 4 + esz;
        }
        out.push(ZipEntry {
            is_dir: name.ends_with('/') || name.ends_with('\\'),
            name,
            method,
            csize,
            usize: usize_v,
            local_off,
        });
        p += 46 + nlen + elen + clen;
    }
    Ok(out)
}

fn read_entry_bytes(f: &mut File, e: &ZipEntry) -> Result<Vec<u8>, String> {
    if e.csize > 2 * 1024 * 1024 * 1024 || e.usize > 2 * 1024 * 1024 * 1024 {
        return Err(format!("ZIP 内单个文件过大：{}", e.name));
    }
    f.seek(SeekFrom::Start(e.local_off)).map_err(|e| format!("{e}"))?;
    let mut lh = [0u8; 30];
    f.read_exact(&mut lh).map_err(|e| format!("读取 ZIP 本地头失败：{e}"))?;
    if &lh[..4] != b"PK\x03\x04" {
        return Err("ZIP 本地文件头签名不匹配".into());
    }
    let nlen = rd_u16(&lh, 26)? as u64;
    let elen = rd_u16(&lh, 28)? as u64;
    f.seek(SeekFrom::Current((nlen + elen) as i64)).map_err(|e| format!("{e}"))?;
    let mut raw = vec![0u8; e.csize as usize];
    f.read_exact(&mut raw).map_err(|e| format!("读取压缩数据失败：{e}"))?;
    match e.method {
        0 => Ok(raw),
        8 => {
            let mut dec = DeflateDecoder::new(&raw[..]);
            let mut out = Vec::with_capacity(e.usize.min(64 * 1024 * 1024) as usize);
            dec.read_to_end(&mut out).map_err(|err| format!("解压 {} 失败：{err}", e.name))?;
            if e.usize > 0 && out.len() as u64 != e.usize {
                return Err(format!("解压大小不一致：{}", e.name));
            }
            Ok(out)
        }
        other => Err(format!("暂不支持的压缩算法 method={other}（{}）", e.name)),
    }
}

fn safe_relative_path(name: &str) -> Option<PathBuf> {
    let norm = name.replace('\\', "/");
    let p = Path::new(&norm);
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::Normal(seg) => {
                let s = seg.to_string_lossy();
                if s.is_empty() || s == "." || s == ".." {
                    return None;
                }
                out.push(seg);
            }
            _ => return None,
        }
    }
    Some(out)
}

/// 从 ZIP 中提取第一个匹配条件的文件到 dest_path。
pub fn extract_zip_matching<F: Fn(&str) -> bool>(zip_path: &Path, pred: F, dest_path: &Path) -> Result<String, String> {
    let entries = list_zip_entries(zip_path)?;
    let found = entries.iter().find(|e| !e.is_dir && pred(&e.name));
    let entry = found.ok_or_else(|| "压缩包内找不到目标可执行文件".to_string())?;
    let mut f = File::open(zip_path).map_err(|e| format!("{e}"))?;
    let bytes = read_entry_bytes(&mut f, entry)?;
    atomic_write_bytes(dest_path, &bytes)?;
    Ok(entry.name.clone())
}

/// 解压整个 ZIP 到 dest_dir（自动剥离所有条目共有的单层顶层目录；防 Zip Slip；原子替换文件）。
pub fn extract_zip_all(zip_path: &Path, dest_dir: &Path, strip_root: bool) -> Result<usize, String> {
    let entries = list_zip_entries(zip_path)?;
    let files: Vec<&ZipEntry> = entries.iter().filter(|e| !e.is_dir).collect();
    if files.is_empty() {
        return Err("ZIP 内没有可解压的文件".into());
    }
    let mut strip_prefix: Option<String> = None;
    if strip_root {
        let first = files[0].name.replace('\\', "/");
        if let Some((head, _)) = first.split_once('/') {
            if !head.is_empty() && files.iter().all(|e| e.name.replace('\\', "/").starts_with(&format!("{head}/"))) {
                strip_prefix = Some(format!("{head}/"));
            }
        }
    }
    fs::create_dir_all(dest_dir).map_err(|e| format!("创建安装目录失败 {}：{e}", dest_dir.display()))?;
    let mut f = File::open(zip_path).map_err(|e| format!("{e}"))?;
    let mut count = 0usize;
    for e in &files {
        let mut name = e.name.replace('\\', "/");
        if let Some(sp) = &strip_prefix {
            name = name.trim_start_matches(sp.as_str()).to_string();
        }
        if name.is_empty() {
            continue;
        }
        let rel = safe_relative_path(&name).ok_or_else(|| format!("跳过不安全的压缩路径：{}", e.name))?;
        let target = dest_dir.join(rel);
        let bytes = read_entry_bytes(&mut f, e)?;
        atomic_write_bytes(&target, &bytes)?;
        count += 1;
    }
    Ok(count)
}

/* ---------------- 隐藏子进程执行与输出捕获 ---------------- */

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn run_process(
    program: &Path,
    args: &[String],
    raw_tail: Option<&str>,
    envs: &[(String, String)],
    cwd: Option<&Path>,
    timeout: Duration,
    on_line: &dyn Fn(&str),
) -> Result<(i32, String), String> {
    let mut cmd = Command::new(program);
    cmd.args(args);
    if let Some(rt) = raw_tail {
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.raw_arg(rt);
        }
        #[cfg(not(target_os = "windows"))]
        cmd.arg(rt);
    }
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.env("CI", "1")
        .env("NO_COLOR", "1")
        .env("TERM", "dumb")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("NPM_CONFIG_YES", "true")
        .env("NPM_CONFIG_FUND", "false")
        .env("NPM_CONFIG_AUDIT", "false")
        .env("NPM_CONFIG_UPDATE_NOTIFIER", "false");
    let mut merged_envs: Vec<(String, String)> = proxy_env_pairs();
    for (k, v) in envs {
        merged_envs.retain(|(ek, _)| !ek.eq_ignore_ascii_case(k));
        merged_envs.push((k.clone(), v.clone()));
    }
    for (k, v) in &merged_envs {
        cmd.env(k, v);
    }
    if let Some(d) = cwd {
        if d.is_dir() {
            cmd.current_dir(d);
        }
    }

    let mut child = cmd.spawn().map_err(|e| format!("启动进程失败 {}：{e}", program.display()))?;
    let captured: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let (tx, rx) = std::sync::mpsc::channel::<String>();

    let out_h = child.stdout.take();
    let err_h = child.stderr.take();
    let mut join_handles = Vec::new();
    for reader_opt in [out_h.map(|x| Box::new(x) as Box<dyn Read + Send>), err_h.map(|x| Box::new(x) as Box<dyn Read + Send>)] {
        if let Some(mut rd) = reader_opt {
            let txc = tx.clone();
            let cap = Arc::clone(&captured);
            join_handles.push(std::thread::spawn(move || {
                let mut line: Vec<u8> = Vec::new();
                let mut buf = [0u8; 4096];
                loop {
                    match rd.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            for &b in &buf[..n] {
                                if b == b'\n' {
                                    let clean: Vec<u8> = line.iter().copied().filter(|&c| c != b'\r').collect();
                                    let s = strip_ansi(&String::from_utf8_lossy(&clean));
                                    if !s.trim().is_empty() {
                                        if let Ok(mut v) = cap.lock() {
                                            v.push(s.clone());
                                            if v.len() > 400 {
                                                let excess = v.len() - 400;
                                                v.drain(0..excess);
                                            }
                                        }
                                        let _ = txc.send(s);
                                    }
                                    line.clear();
                                } else if line.len() < 16_384 {
                                    line.push(b);
                                }
                            }
                        }
                    }
                }
                if !line.is_empty() {
                    let s = strip_ansi(&String::from_utf8_lossy(&line));
                    if !s.trim().is_empty() {
                        if let Ok(mut v) = cap.lock() {
                            v.push(s.clone());
                        }
                        let _ = txc.send(s);
                    }
                }
            }));
        }
    }
    drop(tx);

    let start = Instant::now();
    let exit_code: i32;
    loop {
        for line in rx.try_iter() {
            on_line(&line);
        }
        match child.try_wait() {
            Ok(Some(st)) => {
                exit_code = st.code().unwrap_or(-1);
                break;
            }
            Ok(None) => {}
            Err(e) => {
                let _ = child.kill();
                return Err(format!("读取进程状态失败：{e}"));
            }
        }
        if start.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("执行超过 {} 分钟超时，已终止进程。请检查网络后重试。", timeout.as_secs() / 60));
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    // 子进程退出后等管道 EOF 收尾（最多再等 3 秒，防止孙进程持有句柄不退出）
    let drain_start = Instant::now();
    while drain_start.elapsed() < Duration::from_secs(3) {
        let mut got = false;
        for line in rx.try_iter() {
            on_line(&line);
            got = true;
        }
        if !got {
            std::thread::sleep(Duration::from_millis(100));
            if rx.try_iter().next().is_none() {
                break;
            }
        }
    }
    let log_text = captured.lock().map(|v| v.join("\n")).unwrap_or_default();
    for h in join_handles {
        let _ = h.join();
    }
    Ok((exit_code, log_text))
}

fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for n in chars.by_ref() {
                    if ('@'..='~').contains(&n) {
                        break;
                    }
                }
            } else {
                chars.next();
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// 把脚本写到临时目录并返回路径（UTF-8 BOM，保证 Windows PowerShell 5.1 正确解析中文/特殊字符）。
pub fn write_temp_script(dir: &Path, name: &str, content: &str) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| format!("创建脚本目录失败：{e}"))?;
    let path = dir.join(name);
    let mut bytes = Vec::with_capacity(3 + content.len());
    bytes.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
    bytes.extend_from_slice(content.as_bytes());
    fs::write(&path, &bytes).map_err(|e| format!("写入脚本失败：{e}"))?;
    Ok(path)
}

/// 构造传给 PowerShell 脚本的单个参数。
/// 命名开关/参数（如 -Binary、-NonInteractive）必须保持不带引号，
/// 否则 PowerShell 会把它当成位置参数字符串，导致官方 install.ps1 参数绑定失败。
pub fn ps_script_arg(s: &str) -> String {
    let name = s.trim_start_matches('-');
    if s.starts_with('-')
        && name.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && name.chars().all(|c| c.is_ascii_alphanumeric())
    {
        return s.to_string();
    }
    ps_quote_single(s)
}

pub fn run_ps_file(
    script: &Path,
    extra_args: &[String],
    envs: &[(String, String)],
    timeout: Duration,
    on_line: &dyn Fn(&str),
) -> Result<(i32, String), String> {
    let quoted_args: Vec<String> = extra_args.iter().map(|a| ps_script_arg(a)).collect();
    let inner = if quoted_args.is_empty() {
        format!("& {}", ps_quote_single(&script.to_string_lossy()))
    } else {
        format!("& {} {}", ps_quote_single(&script.to_string_lossy()), quoted_args.join(" "))
    };
    let cmd_body = format!(
        "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; $OutputEncoding = [System.Text.Encoding]::UTF8; try {{ {inner}; if ($LASTEXITCODE -ne $null) {{ exit $LASTEXITCODE }} else {{ exit 0 }} }} catch {{ Write-Output ('SCRIPT_ERROR: ' + $_.Exception.Message); exit 1 }}"
    );
    let args = vec![
        "-NoLogo".to_string(),
        "-NoProfile".to_string(),
        "-NonInteractive".to_string(),
        "-ExecutionPolicy".to_string(),
        "Bypass".to_string(),
        "-Command".to_string(),
        cmd_body,
    ];
    run_process(&powershell_path(), &args, None, envs, None, timeout, on_line)
}

pub fn run_ps_snippet(script: &str, timeout: Duration) -> Result<(i32, String), String> {
    let body = format!(
        "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; $OutputEncoding = [System.Text.Encoding]::UTF8; {script}; if ($LASTEXITCODE -ne $null) {{ exit $LASTEXITCODE }} else {{ exit 0 }}"
    );
    let args = vec![
        "-NoLogo".to_string(),
        "-NoProfile".to_string(),
        "-NonInteractive".to_string(),
        "-ExecutionPolicy".to_string(),
        "Bypass".to_string(),
        "-Command".to_string(),
        body,
    ];
    run_process(&powershell_path(), &args, None, &[], None, timeout, &|_| {})
}

pub fn ps_quote_single(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/* ---------------- PATH 管理（写注册表 User 环境并广播，同时更新当前进程 PATH） ---------------- */

pub fn current_effective_path(_home: &Path) -> String {
    let mut parts: Vec<String> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).map(|d| d.to_string_lossy().to_string()).collect())
        .unwrap_or_default();
    #[cfg(target_os = "windows")]
    {
        if let Some(reg_path) = read_user_path_registry() {
            for seg in reg_path.split(';').map(|s| s.trim()).filter(|s| !s.is_empty()) {
                if !parts.iter().any(|p| p.trim_end_matches('\\').eq_ignore_ascii_case(seg.trim_end_matches('\\'))) {
                    parts.push(seg.to_string());
                }
            }
        }
    }
    parts.join(";")
}

#[cfg(target_os = "windows")]
fn read_user_path_registry() -> Option<String> {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = hkcu.open_subkey_with_flags("Environment", KEY_READ).ok()?;
    key.get_value::<String, _>("Path").ok()
}

#[cfg(target_os = "windows")]
pub fn ensure_user_path(prepend_dirs: &[PathBuf], append_dirs: &[PathBuf], log: &dyn Fn(&str)) -> Result<(), String> {
    let normalize = |p: &Path| -> String { p.display().to_string().trim_end_matches(['\\', '/']).to_string() };
    let cur_user = read_user_path_registry().unwrap_or_default();
    let mut user_parts: Vec<String> = cur_user.split(';').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();

    let mut prepend_strs: Vec<String> = Vec::new();
    for d in prepend_dirs {
        let s = normalize(d);
        if !s.is_empty() && !prepend_strs.iter().any(|x| x.eq_ignore_ascii_case(&s)) {
            prepend_strs.push(s);
        }
    }
    let mut append_strs: Vec<String> = Vec::new();
    for d in append_dirs {
        let s = normalize(d);
        if !s.is_empty() && !append_strs.iter().any(|x| x.eq_ignore_ascii_case(&s)) && !prepend_strs.iter().any(|p| p.eq_ignore_ascii_case(&s)) {
            append_strs.push(s);
        }
    }

    for s in prepend_strs.iter().rev() {
        user_parts.retain(|x| !x.trim_end_matches('\\').eq_ignore_ascii_case(s));
        user_parts.insert(0, s.clone());
    }
    for s in &append_strs {
        if !user_parts.iter().any(|x| x.trim_end_matches('\\').eq_ignore_ascii_case(s)) {
            user_parts.push(s.clone());
        }
    }
    let new_user_path = user_parts.join(";");
    let escaped = new_user_path.replace('\'', "''");
    let script = format!(
        "$cur = [Environment]::GetEnvironmentVariable('Path', 'User'); if ($cur -ne '{escaped}') {{ [Environment]::SetEnvironmentVariable('Path', '{escaped}', 'User') }}; Write-Output 'OK'"
    );
    let (code, out) = run_ps_snippet(&script, Duration::from_secs(30))?;
    if code != 0 {
        return Err(format!("更新用户 PATH 失败：{out}"));
    }
    log(&format!("已将 {} 写入用户 PATH", prepend_strs.join("、")));

    // 同步当前进程 PATH，保证本软件内 detect_targets 立即能看到新安装的工具
    let proc_path = std::env::var_os("PATH").map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
    let mut proc_parts: Vec<String> = proc_path.split(';').map(|s| s.to_string()).filter(|s| !s.is_empty()).collect();
    for s in prepend_strs.iter().rev().chain(append_strs.iter()) {
        if !proc_parts.iter().any(|x| x.trim_end_matches('\\').eq_ignore_ascii_case(s)) {
            proc_parts.insert(0, s.clone());
        }
    }
    if let Ok(joined) = std::env::join_paths(proc_parts.iter().map(PathBuf::from)) {
        std::env::set_var("PATH", joined);
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn ensure_user_path(prepend_dirs: &[PathBuf], _append_dirs: &[PathBuf], log: &dyn Fn(&str)) -> Result<(), String> {
    for d in prepend_dirs {
        log(&format!("PATH 目录（非 Windows 仅记录）：{}", d.display()));
    }
    Ok(())
}

/// 从用户 PATH 中精确移除指定目录项（忽略末尾斜杠与大小写），同时同步当前进程 PATH 并广播。
/// 安全限制：拒绝空路径、盘符根目录与系统关键目录，避免误删系统 PATH。
#[cfg(target_os = "windows")]
pub fn remove_user_path_entries(dirs: &[PathBuf], log: &dyn Fn(&str)) -> Result<(), String> {
    let targets: Vec<String> = dirs
        .iter()
        .map(|d| d.to_string_lossy().trim().trim_matches('"').trim_end_matches(['\\', '/']).to_string())
        .filter(|s| is_safe_path_removal(s))
        .collect();
    if targets.is_empty() {
        return Ok(());
    }
    let cur_user = read_user_path_registry().unwrap_or_default();
    let user_parts: Vec<String> = cur_user.split(';').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    let new_parts: Vec<String> = user_parts
        .iter()
        .filter(|x| {
            let nx = x.trim_end_matches('\\').trim_end_matches('/');
            !targets.iter().any(|t| nx.eq_ignore_ascii_case(t))
        })
        .cloned()
        .collect();
    if new_parts.len() != user_parts.len() {
        let removed = user_parts.len() - new_parts.len();
        let new_user_path = new_parts.join(";");
        // 优先保留原注册表值的 REG_EXPAND_SZ 类型，再广播环境变量变更
        let write_res: Result<(), String> = (|| {
            use winreg::enums::{HKEY_CURRENT_USER, REG_EXPAND_SZ, REG_SZ};
            use winreg::RegKey;
            use winreg::types::ToRegValue;
            let hkcu = RegKey::predef(HKEY_CURRENT_USER);
            let (k, _) = hkcu.create_subkey("Environment").map_err(|e| e.to_string())?;
            let cur_t = k.get_raw_value("Path").map(|v| v.vtype).unwrap_or(REG_EXPAND_SZ);
            let mut raw = new_user_path.to_reg_value();
            raw.vtype = if cur_t == REG_SZ || cur_t == REG_EXPAND_SZ { cur_t } else { REG_EXPAND_SZ };
            k.set_raw_value("Path", &raw).map_err(|e| e.to_string())?;
            // 广播 WM_SETTINGCHANGE（让资源管理器与新开终端识别 PATH 变更）
            let script = "$sig='[DllImport(\"user32.dll\",SetLastError=true,CharSet=CharSet.Auto)] public static extern IntPtr SendMessageTimeout(IntPtr hWnd,uint Msg,UIntPtr wParam,string lParam,uint fuFlags,uint uTimeout,out UIntPtr lpdwResult);'; $t=Add-Type -MemberDefinition $sig -Name W -Namespace N -PassThru; $r=[UIntPtr]::Zero; [void]$t::SendMessageTimeout([IntPtr]0xffff,0x1a,[UIntPtr]::Zero,'Environment',2,5000,[ref]$r); Write-Output 'OK'";
            run_ps_snippet(script, Duration::from_secs(15)).map(|_| ())
        })();
        write_res?;
        log(&format!("已从用户 PATH 移除 {removed} 个目录项"));

        // 同步当前进程 PATH
        let proc_path = std::env::var_os("PATH").map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
        let proc_parts: Vec<String> = proc_path
            .split(';')
            .map(|s| s.to_string())
            .filter(|s| !s.trim().is_empty())
            .filter(|s| {
                let nx = s.trim().trim_end_matches(['\\', '/']);
                !targets.iter().any(|t| nx.eq_ignore_ascii_case(t))
            })
            .collect();
        if let Ok(joined) = std::env::join_paths(proc_parts.iter().map(PathBuf::from)) {
            std::env::set_var("PATH", joined);
        }
    }
    Ok(())
}

fn is_safe_path_removal(s: &str) -> bool {
    if s.is_empty() || s.len() < 10 {
        return false;
    }
    let low = s.to_ascii_lowercase();
    if low == "c:" || low == "d:" || low.ends_with(":\\windows") || low.ends_with(":\\windows\\system32") {
        return false;
    }
    if low.ends_with("\\program files") || low.ends_with("\\program files (x86)") || low.contains("\\microsoft\\windowsapps") {
        return false;
    }
    true
}

#[cfg(not(target_os = "windows"))]
pub fn remove_user_path_entries(_dirs: &[PathBuf], _log: &dyn Fn(&str)) -> Result<(), String> {
    Ok(())
}

/// 创建桌面快捷方式（仅当快捷方式不存在时）。
#[cfg(target_os = "windows")]
pub fn ensure_desktop_shortcut(exe_path: &Path, shortcut_name: &str, home: &Path, log: &dyn Fn(&str)) {
    if !exe_path.is_file() {
        return;
    }
    let desktop = home.join("Desktop");
    let lnk = desktop.join(format!("{shortcut_name}.lnk"));
    if lnk.exists() {
        return;
    }
    fs::create_dir_all(&desktop).ok();
    let script = format!(
        "$ws = New-Object -ComObject WScript.Shell; $sc = $ws.CreateShortcut({}); $sc.TargetPath = {}; $sc.WorkingDirectory = {}; $sc.Save(); Write-Output 'OK'",
        ps_quote_single(&lnk.to_string_lossy()),
        ps_quote_single(&exe_path.to_string_lossy()),
        ps_quote_single(&exe_path.parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default())
    );
    if let Ok((0, _)) = run_ps_snippet(&script, Duration::from_secs(30)) {
        log(&format!("已创建桌面快捷方式：{}", lnk.display()));
    }
}

#[cfg(not(target_os = "windows"))]
pub fn ensure_desktop_shortcut(_exe_path: &Path, _shortcut_name: &str, _home: &Path, _log: &dyn Fn(&str)) {}

