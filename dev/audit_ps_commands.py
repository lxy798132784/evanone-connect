"""Audit every PowerShell cmdlet/parameter used by the Rust installer code.

Checks two classes of upstream drift:
  1. Cmdlet + named parameter pairs emitted by our Rust code against the real
     Windows PowerShell 5.1 command metadata (catches e.g. Add-AppxPackage -LiteralPath).
  2. Named parameters passed to downloaded official install.ps1 scripts against
     the param(...) block currently published upstream.

Usage: python dev/audit_ps_commands.py
"""

from __future__ import annotations

import os
import re
import subprocess
import sys
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "src-tauri" / "src"

# Cmdlets that appear in our emitted PowerShell snippets / scripts.
CMDLETS = [
    "Add-AppxPackage", "Get-AppxPackage", "Remove-AppxPackage",
    "Get-Item", "Test-Path", "Remove-Item",
    "Start-Process", "Stop-Process", "Get-Process", "Wait-Process",
    "New-Object", "Get-StartApps", "Get-CimInstance", "Get-Date", "Start-Sleep",
    "Add-Type", "Write-Output", "Out-Null", "Where-Object", "Select-Object",
    "ConvertTo-Json", "New-Item", "Set-Location",
]
COMMON_PARAMS = {
    "ErrorAction", "ErrorVariable", "WarningAction", "WarningVariable",
    "InformationAction", "InformationVariable", "Verbose", "Debug",
    "WhatIf", "Confirm", "OutVariable", "OutBuffer", "PipelineVariable",
}
# PowerShell comparison / logical operators, not cmdlet parameters.
OPERATORS = {
    "eq", "ne", "gt", "ge", "lt", "le", "ieq", "ine", "igt", "ige", "ilt", "ile",
    "like", "notlike", "ilike", "inotlike", "match", "notmatch", "imatch", "inotmatch",
    "contains", "notcontains", "in", "notin", "and", "or", "xor", "not", "bnot",
    "band", "bor", "bxor", "replace", "join", "split", "is", "isnot", "as",
}

# Official install.ps1 scripts invoked via run_official_ps1(...) in plans.rs.
OFFICIAL_SCRIPTS = {
    "MCode": ("https://filecdn.minimax.chat/public/install.ps1", []),
    "Hermes": (
        "https://hermes-agent.nousresearch.com/install.ps1",
        ["HermesHome", "InstallDir", "NonInteractive", "NoGatewayService", "SkipBrowser"],
    ),
    "OMP": ("https://omp.sh/install.ps1", ["Binary"]),
}

PARAM_RE = re.compile(r"(?<![\w`])-([A-Za-z][A-Za-z0-9]*)\b")
CMDLET_RE = re.compile(r"\b(" + "|".join(re.escape(c) for c in CMDLETS) + r")\b", re.IGNORECASE)
CANONICAL = {c.lower(): c for c in CMDLETS}


def iter_ps_lines():
    """Yield (file, line_no, normalized_text) for source lines containing PS code."""
    for path in sorted(SRC.rglob("*.rs")):
        text = path.read_text(encoding="utf-8")
        for idx, line in enumerate(text.splitlines(), 1):
            if CMDLET_RE.search(line) or ("$" in line and ("'" in line or '"' in line)):
                norm = line.replace("{{", "{").replace("}}", "}").replace('\\"', '"')
                yield path.relative_to(ROOT).as_posix(), idx, norm


def extract_pairs():
    """Collect (cmdlet, param) pairs from emitted PowerShell lines."""
    pairs: set[tuple[str, str]] = set()
    for file, line_no, norm in iter_ps_lines():
        # Skip Rust comments and #[test] assertions quoting expected strings.
        stripped = norm.strip()
        if stripped.startswith("//") or stripped.startswith("assert!"):
            continue
        matches = list(CMDLET_RE.finditer(norm))
        for i, m in enumerate(matches):
            cmdlet = CANONICAL[m.group(1).lower()]
            end = matches[i + 1].start() if i + 1 < len(matches) else len(norm)
            # Segment from this cmdlet to the next cmdlet.
            seg = norm[m.end():end]
            # Stop at statement separators / pipeline boundaries.
            seg = re.split(r"[;|]", seg, maxsplit=1)[0]
            # Truncate at the first quoted literal start so '-ForceApplicationShutdown'
            # inside a string (if any) is not attributed to the preceding cmdlet.
            for flag in PARAM_RE.findall(seg):
                if flag in COMMON_PARAMS or flag.lower() in COMMON_PARAMS or flag.lower() in OPERATORS:
                    continue
                pairs.add((cmdlet, flag))
    return sorted(pairs)


def validate_cmdlets(pairs):
    if not pairs:
        return []
    payload = "; ".join(f"'{c}:{p}'" for c, p in pairs)
    ps = (
        "$ErrorActionPreference='Stop'; "
        "$items=@(" + payload + "); "
        "$bad=@(); "
        "foreach($it in $items){ "
        "  $parts=$it.Split(':'); "
        "  $cmd=Get-Command $parts[0] -ErrorAction SilentlyContinue; "
        "  if($null -eq $cmd){ $bad += ('MISSING_CMDLET ' + $parts[0]); continue }; "
        "  if($parts[1] -notin $cmd.Parameters.Keys -and $parts[1] -notin @('ErrorAction','ErrorVariable','WarningAction','WarningVariable','Verbose','Debug','WhatIf','Confirm')){ "
        "    $bad += ('BAD_PARAM ' + $parts[0] + ' -' + $parts[1]) "
        "  } "
        "}; "
        "if($bad.Count){ $bad | ForEach-Object { Write-Output $_ }; exit 1 } else { Write-Output ('PS_OK ' + $items.Count) }"
    )
    p = subprocess.run(
        ["powershell.exe", "-NoLogo", "-NoProfile", "-NonInteractive", "-Command", ps],
        capture_output=True, text=True, encoding="utf-8", errors="replace",
    )
    lines = [l.strip() for l in (p.stdout or "").splitlines() if l.strip()]
    if p.returncode != 0:
        return lines + [f"PS_RUN_ERR rc={p.returncode} {(p.stderr or '').strip()[:200]}"]
    return []


def fetch(url: str) -> str:
    """Fetch script text using curl, trying direct then local proxy."""
    last_err = ""
    for px in [None, "http://127.0.0.1:7890"]:
        cmd = ["curl", "-sS", "-L", "--max-time", "40", "--retry", "2"]
        if px:
            cmd += ["--proxy", px]
        cmd.append(url)
        p = subprocess.run(cmd, capture_output=True)
        if p.returncode == 0 and p.stdout:
            return p.stdout.decode("utf-8", errors="replace")
        last_err = (p.stderr or b"").decode("utf-8", errors="replace").strip()[:160]
    raise RuntimeError(f"fetch {url} failed: {last_err}")


def parse_script_params(text: str) -> set[str]:
    # Find top-level param(...) block (not nested function params).
    m = re.search(r"(?m)^param\s*\(", text)
    if not m:
        return set()
    start = m.end()
    depth = 1
    i = start
    while i < len(text) and depth > 0:
        if text[i] == "(":
            depth += 1
        elif text[i] == ")":
            depth -= 1
        i += 1
    body = text[start:i - 1]
    return {name.lstrip("$").lower() for name in re.findall(r"\$(?:[A-Za-z_]\w*)", body)}


def validate_ps_script_arg_quoting():
    """Ensure named switches stay unquoted when invoking official install.ps1."""
    probe = Path(os.environ.get("TEMP", "/tmp")) / "evanone-ps-arg-probe.ps1"
    probe.write_text(
        'param([switch]$NonInteractive, [string]$HermesHome) '
        'Write-Output ("NI=" + $NonInteractive + ";HOME=" + $HermesHome)',
        encoding="utf-8",
    )
    ps = f"& '{probe.as_posix()}' -NonInteractive -HermesHome 'C:\\My Dir'"
    try:
        p = subprocess.run(
            ["powershell.exe", "-NoLogo", "-NoProfile", "-NonInteractive", "-Command", ps],
            capture_output=True, text=True, encoding="utf-8", errors="replace",
        )
        out = (p.stdout or "").strip()
        expected = "NI=True;HOME=C:\\My Dir"
        if p.returncode == 0 and expected in out:
            print("[ OK ] named switch / spaced value binding in official scripts")
            return []
        return [f"[FAIL] PS script argument quoting broken: rc={p.returncode} out={out!r}"]
    finally:
        probe.unlink(missing_ok=True)


def validate_official_scripts():
    issues = []
    for label, (url, expected) in OFFICIAL_SCRIPTS.items():
        try:
            text = fetch(url)
        except Exception as e:  # noqa: BLE001
            issues.append(f"[FAIL] {label} script unreachable: {e}")
            continue
        params = parse_script_params(text)
        missing = [p for p in expected if p.lower() not in params]
        if missing:
            issues.append(f"[FAIL] {label} upstream script missing params: {missing} (url={url})")
        else:
            print(f"[ OK ] {label} official script params: {expected or '(none needed)'}")
    return issues


def main():
    pairs = extract_pairs()
    print(f"Extracted {len(pairs)} cmdlet/parameter pairs from Rust sources:")
    for c, p in pairs:
        print(f"  {c} -{p}")
    issues = validate_cmdlets(pairs)
    if not issues:
        print(f"[ OK ] all {len(pairs)} PowerShell cmdlet/parameter pairs valid on Windows PowerShell 5.1")
    else:
        for line in issues:
            print("[FAIL]", line)

    quoting_issues = validate_ps_script_arg_quoting()
    for line in quoting_issues:
        print(line)

    official_issues = validate_official_scripts()
    for line in official_issues:
        print(line)
    issues += quoting_issues + official_issues
    if issues:
        print(f"\nFAILED: {len(issues)} issue(s)")
        return 1
    print("\nALL PS CHECKS PASSED")
    return 0


if __name__ == "__main__":
    sys.exit(main())
