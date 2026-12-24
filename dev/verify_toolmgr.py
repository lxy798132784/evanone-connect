"""验证一键安装/更新功能：卡片按钮、Desktop/CLI 区分、自定义目录、后台进度与完成/失败流程、双主题对比度。"""
import base64
import json
import pathlib
import subprocess
import sys
import tempfile
import time
import urllib.request

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from verify_style import Page, contrast, EDGE  # noqa: E402

ROOT = pathlib.Path(__file__).resolve().parent.parent
DEV = ROOT / "dev"
PORT = 9241


def shot(p, name):
    data = p.cmd("Page.captureScreenshot", {"format": "png"})["data"]
    (DEV / name).write_bytes(base64.b64decode(data))


def navigate(p, url):
    p.cmd("Page.navigate", {"url": url})
    time.sleep(1.8)
    p.ev("document.querySelectorAll('*').forEach(e => { e.style.animation = 'none'; })")
    time.sleep(0.15)


def contrast_of(p, selector):
    return p.ev(f"""(function(){{
        const el = document.querySelector({json.dumps(selector)});
        if (!el) return -1;
        function bgOf(node) {{
            while (node && node.nodeType === 1) {{
                const bg = getComputedStyle(node).backgroundColor;
                const m = bg.match(/rgba?\\(([^)]+)\\)/);
                if (m) {{
                    const parts = m[1].split(',').map(Number);
                    if (parts.length === 3 || parts[3] > 0.9) return bg;
                }}
                node = node.parentElement;
            }}
            return 'rgb(255,255,255)';
        }}
        return ({contrast_js})(getComputedStyle(el).color, bgOf(el));
    }})()""")


contrast_js = """(function(c1, c2){
    function lum(s){
        const n = s.slice(s.indexOf('(')+1, s.lastIndexOf(')')).split(',').map(Number).slice(0,3).map(v => { const c = v/255; return c <= 0.04045 ? c/12.92 : Math.pow((c+0.055)/1.055, 2.4); });
        return 0.2126*n[0] + 0.7152*n[1] + 0.0722*n[2];
    }
    const a = lum(c1), b = lum(c2);
    return Math.round(((Math.max(a,b)+0.05)/(Math.min(a,b)+0.05))*100)/100;
})"""


def main():
    failures = []
    url_dark = f"file:///{(DEV / 'preview-home.html').as_posix()}?theme=dark"
    url_light = f"file:///{(DEV / 'preview-home.html').as_posix()}?theme=light"
    with tempfile.TemporaryDirectory(prefix="edge-toolmgr-") as prof:
        proc = subprocess.Popen([
            EDGE, "--headless=new", "--disable-gpu", "--no-first-run", "--hide-scrollbars",
            f"--remote-debugging-port={PORT}", f"--user-data-dir={prof}",
            "--window-size=1180,820", "about:blank",
        ], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            pages = []
            for _ in range(50):
                try:
                    ts = json.load(urllib.request.urlopen(f"http://127.0.0.1:{PORT}/json", timeout=2))
                    pages = [t for t in ts if t.get("type") == "page"]
                    if pages:
                        break
                except Exception:
                    pass
                time.sleep(0.2)
            p = Page(pages[0]["webSocketDebuggerUrl"])
            p.cmd("Page.enable")
            p.cmd("Runtime.enable")
            p.cmd("Emulation.setDeviceMetricsOverride", {"width": 1180, "height": 820, "deviceScaleFactor": 1, "mobile": False})

            navigate(p, url_dark)
            # 1) 卡片按钮覆盖与点击不影响勾选
            card_check = json.loads(p.ev("""(function(){
                document.querySelector('.nav-item[data-nav="targets"]').click();
                document.querySelector('#targetFilter button[data-filter="all"]').click();
                const cards = Array.from(document.querySelectorAll('#targets .target'));
                const withInst = cards.filter(c => c.querySelector('.t-install')).length;
                const instCards = cards.filter(c => c.dataset.installed === '1');
                const withUpd = cards.filter(c => c.querySelector('.t-update')).length;
                selected = new Set(['claude_code']);
                renderTargets();
                document.querySelector('#targets .target[data-id="claude_code"] .t-install').click();
                return JSON.stringify({ total: cards.length, withInst, instCount: instCards.length, withUpd, selKept: selected.has('claude_code') && selected.size === 1, modalOpen: !document.getElementById('overlay').hidden });
            })()"""))
            print("card buttons:", card_check)
            if not (card_check["total"] == 20 and card_check["withInst"] == 20 and card_check["withUpd"] == card_check["instCount"] and card_check["selKept"] and card_check["modalOpen"]):
                failures.append(f"card buttons check failed: {card_check}")

            # 2) codex 双版本区分弹窗（安装按钮打开） — 先打开 codex
            p.ev("""(function(){ closeModal(); openInstallModal('codex', 'install'); })()""")
            time.sleep(1.2)
            codex_form = json.loads(p.ev("""(function(){
                const rows = Array.from(document.querySelectorAll('.im-ed-row'));
                return JSON.stringify({
                    modalInstall: document.getElementById('modal').classList.contains('modal-install'),
                    count: rows.length,
                    kinds: rows.map(r => r.dataset.eid),
                    cliSelected: document.querySelector('.im-ed-row.on')?.dataset.eid,
                    dirVal: document.getElementById('imDirInput')?.value || '',
                    hasDesktopVer: document.querySelector('.im-ed-row[data-eid="desktop"]')?.textContent.includes('26.1218.5643.0'),
                    newPill: document.querySelector('.im-ed-row[data-eid="desktop"] .im-new-pill')?.textContent || '',
                    startLabel: document.getElementById('imStartBtn')?.textContent,
                    selKept: selected.size === 1 && selected.has('claude_code'),
                });
            })()"""))
            print("codex form:", codex_form)
            if not (codex_form["modalInstall"] and codex_form["count"] == 2 and codex_form["cliSelected"] == "cli" and "Codex" in codex_form["dirVal"] and codex_form["hasDesktopVer"] and codex_form["newPill"] == "有新版本" and codex_form["selKept"]):
                failures.append(f"codex form failed: {codex_form}")

            # 3) 切到桌面版 -> 不支持自定义目录提示 + 按钮变更新
            desk_form = json.loads(p.ev("""(function(){
                document.querySelector('.im-ed-row[data-eid="desktop"]').click();
                return JSON.stringify({
                    sysDir: !!document.querySelector('.im-sys-dir'),
                    dirInputGone: !document.getElementById('imDirInput'),
                    startLabel: document.getElementById('imStartBtn').textContent,
                    bigWarn: document.querySelector('.im-warn-note') !== null,
                });
            })()"""))
            print("desktop switch:", desk_form)
            if not (desk_form["sysDir"] and desk_form["dirInputGone"] and desk_form["startLabel"] == "更新到最新版" and desk_form["bigWarn"]):
                failures.append(f"desktop switch failed: {desk_form}")

            # 4) 切回 CLI，浏览按钮 + 手动输入目录保留
            dir_res = json.loads(p.ev("""(function(){
                document.querySelector('.im-ed-row[data-eid="cli"]').click();
                const inp = document.getElementById('imDirInput');
                inp.value = 'D:\\\\Tools With Space\\\\Codex测试';
                inp.dispatchEvent(new Event('input', { bubbles: true }));
                return JSON.stringify({ stored: installModalState.edDirs['cli'] });
            })()"""))
            time.sleep(0.2)
            p.ev("""document.getElementById('imBrowseBtn').click()""")
            time.sleep(0.6)
            browsed = p.ev("document.getElementById('imDirInput').value")
            p.ev("""(function(){
                const inp = document.getElementById('imDirInput');
                inp.value = 'D:\\\\Tools With Space\\\\Codex测试';
                inp.dispatchEvent(new Event('input', { bubbles: true }));
                document.querySelector('.im-ed-row[data-eid="desktop"]').click();
                document.querySelector('.im-ed-row[data-eid="cli"]').click();
            })()""")
            kept_dir = p.ev("document.getElementById('imDirInput').value")
            print("dir check:", dir_res, "browsed:", browsed, "kept:", kept_dir)
            if kept_dir != dir_res["stored"] or browsed != "D:\\CustomTools\\PickedApp":
                failures.append(f"dir check failed: {dir_res}, browsed={browsed}, kept={kept_dir}")

            # 深浅主题截图与对比度（安装表单）
            shot(p, "shot-toolmgr-install-dark.png")
            c_dark_1 = contrast_of(p, "#imStartBtn")
            c_dark_2 = contrast_of(p, ".im-ed-label")
            p.ev("""document.documentElement.setAttribute('data-theme', 'light')""")
            time.sleep(0.3)
            shot(p, "shot-toolmgr-install-light.png")
            c_light_1 = contrast_of(p, "#imStartBtn")
            c_light_2 = contrast_of(p, ".im-ed-label")
            print("contrast install form:", {"darkBtn": c_dark_1, "darkText": c_dark_2, "lightBtn": c_light_1, "lightText": c_light_2})
            if c_dark_2 < 4.5 or c_light_2 < 4.5 or c_light_1 < 3.5:
                failures.append("install form contrast too low")
            p.ev("""document.documentElement.setAttribute('data-theme', 'dark')""")

            # 5) 启动安装 -> 进度 -> 关闭窗口后台继续 -> 卡片状态与自动勾选
            p.ev("document.getElementById('imStartBtn').click()")
            time.sleep(1.0)
            prog1 = json.loads(p.ev("""(function(){
                return JSON.stringify({ hasProg: !!document.getElementById('imProgress'), barW: document.getElementById('imBarFill')?.style.width, logs: document.getElementById('imLogs')?.textContent.length || 0, taskId: installModalState.taskId });
            })()"""))
            print("progress start:", prog1)
            if not (prog1["hasProg"] and prog1["taskId"] and prog1["logs"] > 10):
                failures.append(f"progress start failed: {prog1}")
            shot(p, "shot-toolmgr-progress-dark.png")

            # 关闭窗口让后台继续
            p.ev("""(document.getElementById('imBgBtn') || document.getElementById('modalClose')).click()""")
            time.sleep(0.3)
            closed_bg = json.loads(p.ev("""(function(){
                return JSON.stringify({ hidden: document.getElementById('overlay').hidden, modalState: installModalState });
            })()"""))
            if not (closed_bg["hidden"] and closed_bg["modalState"] is None):
                failures.append(f"close to background failed: {closed_bg}")

            # 等后台任务完成（全局 2.5s 轮询负责卡片刷新）
            done_ok = False
            for _ in range(16):
                time.sleep(0.8)
                st = json.loads(p.ev("""(function(){
                    const t = toolTasks.find(x => x.app_id === 'codex');
                    const card = document.querySelector('#targets .target[data-id="codex"]');
                    return JSON.stringify({ status: t && t.status, selCodex: selected.has('codex'), cardUpd: !!(card && card.querySelector('.t-update')), hasRunningBtn: !!(card && card.querySelector('.t-running')) });
                })()"""))
                if st["status"] == "done" and st["cardUpd"] and not st["hasRunningBtn"]:
                    done_ok = st["selCodex"]
                    break
            print("background install finished:", st, "done_ok:", done_ok)
            if not done_ok:
                failures.append(f"background task did not complete or auto-select: {st}")

            # 6) Qoder 3 个版本选项 + 失败分支与返回修改
            p.ev("openInstallModal('qoder', 'install')")
            time.sleep(1.0)
            q_count = p.ev("document.querySelectorAll('.im-ed-row').length")
            p.ev("""(function(){
                window.__mockFailNext = true;
                document.querySelector('.im-ed-row[data-eid="cli_cn"]').click();
                document.getElementById('imDirInput').value = 'D:\\\\QoderCN';
                document.getElementById('imDirInput').dispatchEvent(new Event('input', { bubbles: true }));
                document.getElementById('imStartBtn').click();
            })()""")
            time.sleep(6.5)
            err_state = json.loads(p.ev("""(function(){
                return JSON.stringify({ hasErr: !!document.querySelector('#imSummaryBox .im-err-box'), errText: document.querySelector('#imSummaryBox .im-err-box')?.textContent || '', hasRetry: !!document.getElementById('imRetryBtn') });
            })()"""))
            print("error flow:", "q_count=", q_count, err_state)
            if q_count != 3 or not (err_state["hasErr"] and "超时" in err_state["errText"] and err_state["hasRetry"]):
                failures.append(f"error flow failed: count={q_count} {err_state}")
            shot(p, "shot-toolmgr-error-dark.png")
            p.ev("document.getElementById('imBackFormBtn').click()")
            time.sleep(1.2)
            back_ok = json.loads(p.ev("""JSON.stringify({ formBack: !document.getElementById('imProgress') && !!document.getElementById('imDirInput'), dirKept: document.getElementById('imDirInput')?.value || '' })"""))
            print("back to form:", back_ok)
            if not (back_ok["formBack"] and "QoderCN" in back_ok["dirKept"]):
                failures.append(f"back to form failed: {back_ok}")

            # 卡片按钮对比度（深浅主题）
            p.ev("closeModal()")
            time.sleep(0.2)
            c_card_d = contrast_of(p, "#targets .target .t-act.t-update")
            p.ev("document.documentElement.setAttribute('data-theme', 'light')")
            time.sleep(0.2)
            c_card_l = contrast_of(p, "#targets .target .t-act.t-update")
            print("card update btn contrast:", {"dark": c_card_d, "light": c_card_l})
            if c_card_d < 4.0 or c_card_l < 4.0:
                failures.append(f"card update button contrast low: dark={c_card_d} light={c_card_l}")

            # 7) 横向溢出检查（桌面与窄屏宽度）
            p.ev("openInstallModal('qoder', 'install')")
            time.sleep(1.0)
            for w in (1180, 980):
                p.cmd("Emulation.setDeviceMetricsOverride", {"width": w, "height": 820, "deviceScaleFactor": 1, "mobile": False})
                time.sleep(0.2)
                ov = json.loads(p.ev("JSON.stringify({ sw: document.documentElement.scrollWidth, iw: window.innerWidth, modalRect: document.getElementById('modal').getBoundingClientRect().right })"))
                print(f"overflow check @{w}:", ov)
                if ov["sw"] > ov["iw"] + 1 or ov["modalRect"] > ov["iw"] + 1:
                    failures.append(f"horizontal overflow at {w}: {ov}")

            p.close()
        finally:
            proc.terminate()

    if failures:
        print("FAILURES:", failures)
        sys.exit(1)
    print("ALL TOOLMGR UI CHECKS PASSED")


if __name__ == "__main__":
    main()
