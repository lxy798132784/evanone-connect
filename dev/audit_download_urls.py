#!/usr/bin/env python3
"""在线审计所有卡片的上游安装包解析与下载地址可达性（只请求头或 1 字节，不下载大文件）。

用法：python dev/audit_download_urls.py
"""
import concurrent.futures
import json
import os
import re
import subprocess
import sys

PROXY = "http://127.0.0.1:7890"


def curl_raw(url, extra=None, timeout=25, allow_proxy_fallback=True):
    proxies = [PROXY, None] if allow_proxy_fallback else [None]
    last = ""
    for px in proxies:
        cmd = ["curl", "-sSL", "--max-time", str(timeout), "-A", "Mozilla/5.0 EvanoneConnectAudit"]
        if px:
            cmd += ["--proxy", px]
        if extra:
            cmd += extra
        cmd.append(url)
        p = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace")
        if p.returncode == 0 and p.stdout:
            return p.stdout
        last = p.stderr.strip() or f"exit {p.returncode}"
    raise RuntimeError(last)


def http_status(url, method="HEAD", timeout=25):
    """返回 (status_code, effective_url)。HEAD 失败/405 时退回 GET range 0-0；代理瞬时 502 多试一轮。"""
    attempts = [["-I"]] if method == "HEAD" else []
    attempts.append(["-r", "0-0"])
    for round_no in range(2):
        for flag in attempts:
            for px in (PROXY, None):
                cmd = ["curl", "-sS", "-L", "--max-time", str(timeout), "-o", os.devnull, "-w", "%{http_code}\t%{url_effective}"]
                cmd += flag + ["--proxy", px] if px else flag
                p = subprocess.run(cmd + [url], capture_output=True, text=True)
                out = (p.stdout or "").strip()
                if "\t" in out:
                    code_s, eff = out.split("\t", 1)
                    if code_s.isdigit() and int(code_s) != 0:
                        return int(code_s), eff
    return 0, url


def winget_dir(pkg_id):
    parts = pkg_id.split(".")
    return parts[0][0].lower() + "/" + "/".join(parts)


def winget_pick(pkg_id, want_type):
    d = winget_dir(pkg_id)
    api = json.loads(curl_raw(f"https://api.github.com/repos/microsoft/winget-pkgs/contents/manifests/{d}"))
    dirs = [x["name"] for x in api if x.get("type") == "dir" and x["name"][0].isdigit()]

    def key(s):
        return [int(re.match(r"\d+", p).group()) if re.match(r"\d+", p) else 0 for p in s.split(".")]

    ver = sorted(dirs, key=key)[-1]
    yml = curl_raw(f"https://raw.githubusercontent.com/microsoft/winget-pkgs/master/manifests/{d}/{ver}/{pkg_id}.installer.yaml")
    top_type, top_scope = None, None
    lines = yml.splitlines()
    for l in lines:
        if l.startswith("InstallerType:"):
            top_type = l.split(":", 1)[1].strip().strip("\"'")
        elif l.startswith("Scope:"):
            top_scope = l.split(":", 1)[1].strip().strip("\"'")
    start = next(i + 1 for i, l in enumerate(lines) if l.strip() == "Installers:")
    entries, cur = [], None
    for line in lines[start:]:
        if line and not line[0].isspace() and not line.startswith("-"):
            break
        if line.startswith("- "):
            if cur:
                entries.append(cur)
            cur = {}
            if ":" in line[2:]:
                k, v = line[2:].split(":", 1)
                cur[k.strip()] = v.strip().strip("\"'")
        elif re.match(r"^  [A-Za-z][A-Za-z0-9]*:", line) and cur is not None:
            k, v = line.strip().split(":", 1)
            cur[k.strip()] = v.strip().strip("\"'")
    if cur:
        entries.append(cur)

    def type_ok(e):
        t = (e.get("InstallerType") or top_type or "").lower()
        return t in ("msix", "msixbundle", "appx") if want_type == "msix" else t == want_type

    matched = [e for e in entries if type_ok(e)]
    scope_of = lambda e: e.get("Scope") or top_scope or ""
    user_cands = [e for e in matched if e.get("Architecture") in ("x64", "neutral") and scope_of(e) in ("user", "")]
    pool = user_cands or [e for e in matched if e.get("Architecture") in ("x64", "neutral")]
    chosen = (next((e for e in pool if e.get("Architecture") == "x64"), pool[0])) if pool else None
    return ver, chosen


def check_winget(name, pkg_id, want_type):
    try:
        ver, chosen = winget_pick(pkg_id, want_type)
        if not chosen:
            return (name, "FAIL", f"{pkg_id} {ver} 无匹配 {want_type} x64 安装项")
        url = chosen.get("InstallerUrl", "")
        code, eff = http_status(url)
        ok = code in (200, 206)
        return (name, "OK" if ok else "FAIL", f"winget {pkg_id} {ver} -> HTTP {code} ({url.split('/')[-1]})")
    except Exception as e:
        return (name, "FAIL", f"{pkg_id} 解析异常: {e}")


def simple_url_check(name, label, url, expect_sub=None):
    try:
        code, eff = http_status(url)
        ok = code in (200, 206, 302) and (expect_sub is None or expect_sub in eff)
        return (name, "OK" if ok else "FAIL", f"{label} -> HTTP {code} ({eff[:130]})")
    except Exception as e:
        return (name, "FAIL", f"{label} 异常: {e}")


def check_codex_cli(_):
    try:
        v = json.loads(curl_raw("https://registry.npmjs.org/@openai/codex/latest"))["version"]
        url = f"https://github.com/openai/codex/releases/download/rust-v{v}/codex-x86_64-pc-windows-msvc.exe.zip"
        return simple_url_check("codex_cli_zip", f"CodexZip rust-v{v}", url)
    except Exception as e:
        return ("codex_cli_zip", "FAIL", str(e))


def check_opencode_cli(_):
    try:
        v = json.loads(curl_raw("https://registry.npmjs.org/opencode-ai/latest"))["version"]
        url = f"https://github.com/anomalyco/opencode/releases/download/v{v}/opencode-windows-x64.zip"
        return simple_url_check("opencode_cli_zip", f"OpencodeZip v{v}", url)
    except Exception as e:
        return ("opencode_cli_zip", "FAIL", str(e))


def check_claude_native(_):
    try:
        v = curl_raw("https://downloads.claude.ai/claude-code-releases/latest").strip()
        m = json.loads(curl_raw(f"https://downloads.claude.ai/claude-code-releases/{v}/manifest.json"))
        sha = m.get("platforms", {}).get("win32-x64", {}).get("checksum", "")
        url = f"https://downloads.claude.ai/claude-code-releases/{v}/win32-x64/claude.exe"
        r = simple_url_check("claude_native", f"ClaudeNative {v}", url)
        return (r[0], r[1] if sha else "WARN", r[2] + ("" if sha else " (manifest 无 sha256)"))
    except Exception as e:
        return ("claude_native", "FAIL", str(e))


def check_kimi_cli(_):
    try:
        v = curl_raw("https://code.kimi.com/kimi-code/latest").strip()
        url = f"https://code.kimi.com/kimi-code/binaries/{v}/kimi-code-win32-x64.exe"
        r = simple_url_check("kimi_cli", f"KimiExe {v}", url)
        return r
    except Exception as e:
        return ("kimi_cli", "FAIL", str(e))


def check_agy_cli(_):
    try:
        m = json.loads(curl_raw("https://antigravity-cli-auto-updater-974169037036.us-central1.run.app/manifests/windows_amd64.json"))
        v, url, sha = m.get("version"), m.get("url"), m.get("sha512")
        r = simple_url_check("agy_cli", f"AgyCli {v}", url)
        return (r[0], r[1], r[2] + ("" if sha else " (缺 sha512)"))
    except Exception as e:
        return ("agy_cli", "FAIL", str(e))


def check_antigravity_desktop(_):
    try:
        html = curl_raw("https://antigravity.google/download")
        urls = set(re.findall(r'https?://[^\s"\'<>\\]+/antigravity-hub/[^\s"\'<>\\]+', html))
        cands = [u for u in urls if "/windows-x64/Antigravity-x64.exe" in u]
        if not cands:
            return ("antigravity_desktop", "FAIL", "下载页未找到 windows-x64/Antigravity-x64.exe 链接")
        return simple_url_check("antigravity_desktop", "AntigravityDesktop", cands[0])
    except Exception as e:
        return ("antigravity_desktop", "FAIL", str(e))


def check_zcode_desktop(_):
    try:
        html = curl_raw("https://zcode.z.ai/cn/docs/install")
        urls = set(re.findall(r'https?://[^\s"\'<>\\]+/zcode/electron/releases/[^\s"\'<>\\]+', html))
        cands = [u for u in urls if "/windows-x64/" in u and u.endswith("-win-x64.exe")]
        if not cands:
            return ("zcode_desktop", "FAIL", "文档页未找到 /zcode/electron/releases/...-win-x64.exe 链接")
        return simple_url_check("zcode_desktop", "ZcodeDesktop", cands[0])
    except Exception as e:
        return ("zcode_desktop", "FAIL", str(e))


def check_ccswitch(_):
    try:
        txt = curl_raw("https://github.com/farion1231/cc-switch/releases/latest/download/latest.json")
        v = json.loads(txt)["version"].lstrip("v")
        url = f"https://github.com/farion1231/cc-switch/releases/download/v{v}/CC-Switch-v{v}-Windows-Portable.zip"
        return simple_url_check("ccswitch", f"CcswitchZip {v}", url)
    except Exception as e:
        return ("ccswitch", "FAIL", str(e))


def check_codex_plus(_):
    try:
        out = subprocess.run(["curl", "-sI", "--max-time", "25", "--proxy", PROXY, "https://github.com/BigPizzaV3/CodexPlusPlus/releases/latest"], capture_output=True, text=True)
        loc = re.search(r"(?im)^location:\s*(\S+)", out.stdout).group(1).strip()
        tag = loc.rstrip("/").split("/")[-1]
        ver = tag.lstrip("v")
        url = f"https://github.com/BigPizzaV3/CodexPlusPlus/releases/download/{tag}/CodexPlusPlus-{ver}-windows-x64-setup.exe"
        return simple_url_check("codex_plus", f"CodexPlusSetup tag={tag}", url)
    except Exception as e:
        return ("codex_plus", "FAIL", str(e))


def check_dsh(is_next):
    name = "dsh_next" if is_next else "dsh_desktop"
    ch = "next" if is_next else "stable"
    try:
        # 官网 302 Location
        out = subprocess.run(
            ["curl", "-s", "-D", "-", "-o", "NUL", "--max-time", "20", "--proxy", PROXY,
             f"https://www.dsh-app.com/api/download?channel={ch}"],
            capture_output=True, text=True,
        )
        m = re.search(r"(?im)^location:\s*(\S+)", out.stdout)
        loc = m.group(1).strip() if m else "(no location)"
        return (name, "INFO", f"官网 channel={ch} -> {loc[:160]}")
    except Exception as e:
        return (name, "WARN", str(e))


def check_codebuddy_native(_):
    try:
        repo = "https://acc-1258344699.cos.accelerate.myqcloud.com/@tencent-ai/codebuddy-code/releases/latest"
        v = curl_raw(repo).strip().strip('"').lstrip("v")
        root = repo[:-len("/latest")] if repo.endswith("/latest") else repo
        base = f"{root}/download/{v}"
        url = f"{base}/codebuddy-code_Windows_x86_64.zip"
        sums = curl_raw(f"{base}/checksums.txt")
        has_sha = any(l.strip().endswith("codebuddy-code_Windows_x86_64.zip") for l in sums.splitlines())
        code, eff = http_status(url)
        ok = code in (200, 206) and has_sha
        return ("codebuddy_native", "OK" if ok else "FAIL", f"CodebuddyNative {v} -> HTTP {code}, sha256={'ok' if has_sha else 'missing'}")
    except Exception as e:
        return ("codebuddy_native", "FAIL", str(e))


NPM_PKGS = [
    "@anthropic-ai/claude-code", "@google/gemini-cli", "@tencent-ai/codebuddy-code", "openclaw",
    "@earendil-works/pi-coding-agent", "@qoder-ai/qodercli", "@qodercn-ai/qoderclicn",
    "@xai-official/grok", "@deepseek-ai/dsh", "@qwen-code/qwen-code", "@iflow-ai/iflow-cli",
    "@charmland/crush", "@github/copilot", "@minimax-ai/code",
]


def check_npm_pkg(pkg):
    try:
        from urllib.parse import quote
        enc = pkg.replace("/", "%2f")
        v = json.loads(curl_raw(f"https://registry.npmjs.org/{enc}/latest"))["version"]
        return (f"npm:{pkg}", "OK", f"latest={v}")
    except Exception as e:
        return (f"npm:{pkg}", "FAIL", f"npm 包解析失败: {e}")


VS_EXT_IDS = [
    "anthropic.claude-code", "openai.chatgpt", "sst-dev.opencode", "Google.gemini-cli-vscode-ide-companion",
    "Tencent-Cloud.coding-copilot", "moonshot-ai.kimi-code", "qwenlm.qwen-code-vscode-ide-companion",
]


def check_vscode_ext(ext_id):
    url = f"https://marketplace.visualstudio.com/items?itemName={ext_id}"
    try:
        code, _ = http_status(url, method="GET")
        return (f"vsext:{ext_id}", "OK" if code == 200 else "FAIL", f"Marketplace HTTP {code}")
    except Exception as e:
        return (f"vsext:{ext_id}", "FAIL", str(e))


def main():
    jobs = []
    with concurrent.futures.ThreadPoolExecutor(max_workers=10) as ex:
        jobs += [
            ex.submit(check_winget, "claude_desktop", "Anthropic.Claude", "msix"),
            ex.submit(check_winget, "codex_desktop", "OpenAI.ChatGPT", "msix"),
            ex.submit(check_winget, "workbuddy", "Tencent.WorkBuddy", "nullsoft"),
            ex.submit(check_winget, "codebuddy_desktop", "Tencent.CodeBuddy", "inno"),
            ex.submit(check_winget, "kimi_desktop", "MoonshotAI.KimiCodeDesktop", "nullsoft"),
            ex.submit(check_winget, "qoder_desktop", "Alibaba.QoderIDE", "inno"),
            ex.submit(check_winget, "grok_bot", "xAI.GrokBot", "nullsoft"),
            ex.submit(check_claude_native, None),
            ex.submit(check_codex_cli, None),
            ex.submit(check_opencode_cli, None),
            ex.submit(check_kimi_cli, None),
            ex.submit(check_agy_cli, None),
            ex.submit(check_antigravity_desktop, None),
            ex.submit(check_zcode_desktop, None),
            ex.submit(check_ccswitch, None),
            ex.submit(check_codex_plus, None),
            ex.submit(check_codebuddy_native, None),
            ex.submit(simple_url_check, "opencode_desktop", "OpenCodeDesktop",
                      "https://opencode.ai/update/api/latest/desktop/opencode/opencode-desktop-win-x64.exe"),
            ex.submit(simple_url_check, "qoder_cn_desktop", "QoderCnInno",
                      "https://qoder-ide-cn.oss-cn-hangzhou.aliyuncs.com/qoder/release/lastest/QoderCNIDEUserSetup-x64.exe"),
        ]
        # DSH 官网渠道 302 真实分发地址 + 校验和可达性
        jobs.append(ex.submit(check_dsh_official, True))
        jobs.append(ex.submit(check_dsh_official, False))
        for p in NPM_PKGS:
            jobs.append(ex.submit(check_npm_pkg, p))
        for eid in VS_EXT_IDS:
            jobs.append(ex.submit(check_vscode_ext, eid))
        results = [f.result() for f in jobs]
    fails = [r for r in results if r[1] == "FAIL"]
    warns = [r for r in results if r[1] not in ("OK", "FAIL")]
    for n, st, msg in sorted(results):
        print(f"[{st:4}] {n:42} {msg}")
    print(f"\n总计 {len(results)} 项：OK={sum(1 for r in results if r[1]=='OK')} WARN/INFO={len(warns)} FAIL={len(fails)}")
    sys.exit(1 if fails else 0)


def check_dsh_official(is_next):
    name = "dsh_next" if is_next else "dsh_desktop"
    ch = "&channel=next" if is_next else ""
    try:
        u = f"https://www.dshdesktop.cn/api/downloads/windows?fromweb=1{ch}"
        p = subprocess.run(["curl", "-s", "-D", "-", "-o", "NUL", "--max-time", "25", "--proxy", PROXY, "--max-redirs", "0", u], capture_output=True, text=True)
        locs = re.findall(r"(?im)^location:\s*(\S+)", p.stdout)
        if not locs:
            return (name, "FAIL", "官网 302 未返回 Location")
        loc = locs[-1].strip()
        fname = loc.split("/")[-1]
        code, _ = http_status(loc)
        sums_ok = None
        m = re.search(r"DSH-(?:NEXT|Desktop)-(.+)-x64-Setup\.exe", fname)
        if m:
            ver = m.group(1)
            try:
                sums = curl_raw(f"https://github.com/anywhere-labs/dsh-desktop/releases/download/v{ver}/SHA256SUMS.txt")
                sums_ok = fname in sums
            except Exception:
                sums_ok = False
        ok = code in (200, 206) and sums_ok is not False
        return (name, "OK" if ok else "FAIL", f"302 -> {loc[:95]} (HTTP {code}, sha256={'ok' if sums_ok else 'unverified'})")
    except Exception as e:
        return (name, "FAIL", str(e))


if __name__ == "__main__":
    main()
