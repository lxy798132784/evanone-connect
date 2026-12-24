"""新布局验证：侧栏切换、应用/模型筛选、底部操作栏常驻、响应式、对比度与截图。"""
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
PORT = 9236


def shot(p, name):
    data = p.cmd("Page.captureScreenshot", {"format": "png"})["data"]
    (DEV / name).write_bytes(base64.b64decode(data))


def navigate(p, url):
    p.cmd("Page.navigate", {"url": url})
    time.sleep(1.8)
    p.ev("document.querySelectorAll('*').forEach(e => { e.style.animation = 'none'; })")
    time.sleep(0.15)


def main():
    failures = []
    with tempfile.TemporaryDirectory(prefix="edge-layout-") as prof:
        proc = subprocess.Popen([
            EDGE, "--headless=new", "--disable-gpu", "--no-first-run", "--hide-scrollbars",
            f"--remote-debugging-port={PORT}", f"--user-data-dir={prof}",
            "--window-size=1180,820", "about:blank",
        ], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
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

            # 1) 真实桌面窗口 1180x820 下遍历 5 个面板 x 双主题
            p.cmd("Emulation.setDeviceMetricsOverride", {"width": 1180, "height": 820, "deviceScaleFactor": 1, "mobile": False})
            for theme in ("dark", "light"):
                navigate(p, f"file:///{(DEV / 'preview-home.html').as_posix()}?theme={theme}")
                for view in ("connect", "models", "targets", "advanced", "history"):
                    m = json.loads(p.ev("""(function(){
                        document.querySelector('.nav-item[data-nav="%s"]').click();
                        const panels = Array.from(document.querySelectorAll('.view-panel')).filter(e => !e.hidden);
                        const ab = document.querySelector('.actionbar').getBoundingClientRect();
                        return JSON.stringify({
                            visiblePanels: panels.map(x => x.dataset.panel),
                            title: document.getElementById('viewTitle').textContent,
                            sw: document.documentElement.scrollWidth, iw: window.innerWidth,
                            sh: document.documentElement.scrollHeight, ih: window.innerHeight,
                            msClient: document.getElementById('mainScroll').clientWidth,
                            msScroll: document.getElementById('mainScroll').scrollWidth,
                            abBottom: Math.round(ab.bottom), abLeft: Math.round(ab.left), abRight: Math.round(ab.right)
                        });
                    })()""" % view))
                    ok = (
                        m["visiblePanels"] == [view]
                        and m["sw"] <= m["iw"] and m["sh"] <= m["ih"]
                        and m["msScroll"] <= m["msClient"] + 1
                        and m["abBottom"] <= m["ih"] and m["abBottom"] > m["ih"] - 70
                        and m["abLeft"] >= 0 and m["abRight"] <= m["iw"]
                    )
                    print(f"[shell {theme} {view}] ok={ok} title={m['title']} innerScroll={m['msScroll']}/{m['msClient']} abBottom={m['abBottom']}")
                    if not ok:
                        failures.append(f"shell {theme} {view}: {m}")
                    if (view in ("connect", "models", "targets", "advanced")) or theme == "dark":
                        shot(p, f"shot-layout-{theme}-{view}.png")

            # 2) 应用筛选 / 模型批量启停与搜索
            nav_home = f"file:///{(DEV / 'preview-home.html').as_posix()}?theme=dark"
            navigate(p, nav_home)
            t_res = json.loads(p.ev("""(function(){
                const vis = () => Array.from(document.querySelectorAll('#targets .target')).filter(e => !e.hidden).length;
                document.querySelector('.nav-item[data-nav="targets"]').click();
                const initialFilter = targetFilter, initialVis = vis();
                document.querySelector('#targetFilter button[data-filter="installed"]').click();
                const installedOnlyVis = vis();
                document.querySelector('#targetFilter button[data-filter="all"]').click();
                const allVis = vis();
                document.getElementById('targetSearch').value = 'claude';
                document.getElementById('targetSearch').dispatchEvent(new Event('input'));
                const claudeVis = vis();
                document.getElementById('targetSearch').value = '';
                document.getElementById('targetSearch').dispatchEvent(new Event('input'));
                document.getElementById('clearTargets').click();
                const cleared = selected.size;
                document.getElementById('selectInstalled').click();
                const reselected = selected.size;
                document.querySelector('.nav-item[data-nav="models"]').click();
                document.getElementById('disableAllModels').click();
                const afterDisable = enabledModels().length;
                document.querySelectorAll('.m-chip')[0].click();
                const afterOneClick = enabledModels().length;
                document.getElementById('modelSearch').value = 'claude';
                document.getElementById('modelSearch').dispatchEvent(new Event('input'));
                const visibleModels = Array.from(document.querySelectorAll('.m-chip')).filter(e => !e.hidden).map(e => e.dataset.id);
                document.getElementById('enableAllModels').click();
                const afterEnable = enabledModels().length;
                const expectedInstalled = targets.filter(x => x.installed).length;
                return JSON.stringify({ initialFilter, initialVis, installedOnlyVis, expectedInstalled, allVis, claudeVis, cleared, reselected, afterDisable, afterOneClick, visibleModels, afterEnable });
            })()"""))
            expected_all = p.ev("targets.filter(x => x.supported).length")
            expected_claude = p.ev('targets.filter(x => x.supported && (x.name + " " + x.id).toLowerCase().includes("claude")).length')
            t_ok = (
                t_res["initialFilter"] == "all"
                and t_res["initialVis"] == expected_all
                and t_res["installedOnlyVis"] == t_res["expectedInstalled"]
                and t_res["allVis"] == expected_all
                and t_res["claudeVis"] == expected_claude and t_res["claudeVis"] < expected_all
                and t_res["cleared"] == 0
                and t_res["afterDisable"] == 0 and t_res["afterOneClick"] == 1
                and all("claude" in m for m in t_res["visibleModels"])
                and t_res["afterEnable"] > 0
            )
            print("filter/model interactions:", "PASS" if t_ok else "FAIL", t_res)
            if not t_ok:
                failures.append(f"filter interactions: {t_res}")

            # 3) 对比度（合成半透明层）
            for theme in ("dark", "light"):
                navigate(p, f"file:///{(DEV / 'preview-home.html').as_posix()}?theme={theme}")
                for view in ("connect", "targets"):
                    p.ev(f"switchView('{view}')")
                    pairs = json.loads(p.ev("""(function(){
                        function parse(c){ const m=c.match(/[\\d.]+/g); if(!m) return [0,0,0,1]; return [+m[0],+m[1],+m[2], m.length>3?+m[3]:1]; }
                        function sel(s){ const e=document.querySelector(s); if(!e) return null;
                            const cs=getComputedStyle(e);
                            const layers=[]; let n=e;
                            while(n){ const b=getComputedStyle(n).backgroundColor; if(b && b!=='transparent') layers.push(parse(b)); n=n.parentElement; }
                            let bg=[255,255,255];
                            for(let i=layers.length-1;i>=0;i--){ const [r,g,b,a]=layers[i]; bg=[r*a+bg[0]*(1-a), g*a+bg[1]*(1-a), b*a+bg[2]*(1-a)]; }
                            return {fg: cs.color, bg: 'rgb(' + bg.map(Math.round).join(', ') + ')'};
                        }
                        return JSON.stringify({
                            navActive: sel('.nav-item.on'),
                            sub: sel('.view-sub'),
                            tip: sel('.tip-text'),
                            fieldLabel: sel('.field-label'),
                            detect: sel('#detectInfo'),
                            tStatus: sel('.target.on .t-status'),
                            surf: sel('.target.on .surf'),
                            action: sel('.actions-text')
                        });
                    })()"""))
                    for k, v in pairs.items():
                        if v:
                            c = contrast(v["fg"], v["bg"])
                            print(f"contrast[{theme} {view}] {k}: {c}:1")
                            if c < 4.5:
                                failures.append(f"contrast {theme} {view} {k} = {c}")

            # 4) 三档宽度响应式与预览弹窗
            for width, height in ((1440, 900), (980, 820), (640, 900)):
                p.cmd("Emulation.setDeviceMetricsOverride", {"width": width, "height": height, "deviceScaleFactor": 1, "mobile": False})
                for view in ("connect", "models", "targets"):
                    for theme in ("dark", "light"):
                        navigate(p, f"file:///{(DEV / 'preview-home.html').as_posix()}?theme={theme}&view={view}")
                        ok = p.ev("""(function(){
                            const ms = document.getElementById('mainScroll');
                            const ab = document.querySelector('.actionbar').getBoundingClientRect();
                            return document.documentElement.scrollWidth <= window.innerWidth
                                && ms.scrollWidth <= ms.clientWidth + 1
                                && ab.bottom <= window.innerHeight + 1 && ab.right <= window.innerWidth + 1;
                        })()""")
                        if not ok:
                            failures.append(f"responsive overflow {width} {view} {theme}")
                        if width == 640 and theme == "dark":
                            shot(p, f"shot-layout-mobile-{view}.png")
                navigate(p, f"file:///{(DEV / 'preview-modal.html').as_posix()}?theme=dark")
                ok_modal = p.ev("!document.getElementById('overlay').hidden && document.querySelector('.modal').getBoundingClientRect().width <= window.innerWidth")
                if not ok_modal:
                    failures.append(f"modal overflow at {width}")
                if width == 1440:
                    shot(p, "shot-layout-modal-dark.png")
                    p.ev("document.documentElement.setAttribute('data-theme','light')")
                    time.sleep(0.2)
                    shot(p, "shot-layout-modal-light.png")

            p.close()
        finally:
            proc.terminate()
            try:
                proc.wait(timeout=10)
            except Exception:
                proc.kill()
    print("=== RESULT ===")
    if failures:
        print("FAILURES:", failures)
        sys.exit(1)
    print("ALL LAYOUT CHECKS PASSED")


if __name__ == "__main__":
    main()
