"""风格统一验证：无头 Edge + CDP 截图、横向溢出、对比度与主题切换检查。"""
import json
import pathlib
import subprocess
import tempfile
import time
import urllib.request

import websocket

ROOT = pathlib.Path(__file__).resolve().parent.parent
DEV = ROOT / "dev"
EDGE = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"
PORT = 9231


def rgb_lum(rgb_str):
    # "rgb(r, g, b)" or "rgba(r, g, b, a)"
    nums = [float(x) for x in rgb_str[rgb_str.index("(") + 1: rgb_str.rindex(")")].split(",")]
    r, g, b = [x / 255.0 for x in nums[:3]]
    def f(c):
        return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4
    return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b)


def contrast(c1, c2):
    l1, l2 = rgb_lum(c1), rgb_lum(c2)
    hi, lo = max(l1, l2), min(l1, l2)
    return round((hi + 0.05) / (lo + 0.05), 2)


class Page:
    def __init__(self, ws_url):
        self.ws = websocket.create_connection(ws_url, timeout=30, suppress_origin=True)
        self.i = 0

    def cmd(self, method, params=None):
        self.i += 1
        mid = self.i
        self.ws.send(json.dumps({"id": mid, "method": method, "params": params or {}}))
        while True:
            msg = json.loads(self.ws.recv())
            if msg.get("id") == mid:
                return msg.get("result", {})

    def ev(self, expr):
        r = self.cmd("Runtime.evaluate", {"expression": expr, "returnByValue": True, "awaitPromise": True})
        return r.get("result", {}).get("value")

    def close(self):
        self.ws.close()


def main():
    with tempfile.TemporaryDirectory(prefix="edge-style-") as prof:
        proc = subprocess.Popen([
            EDGE, "--headless=new", "--disable-gpu", "--no-first-run", "--hide-scrollbars",
            f"--remote-debugging-port={PORT}", f"--user-data-dir={prof}",
            f"--window-size=1440,1000", "about:blank",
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

            overflow_report = []
            for width in (1440, 980, 640):
                p.cmd("Emulation.setDeviceMetricsOverride", {"width": width, "height": 900, "deviceScaleFactor": 1, "mobile": False})
                for scene in ("home", "account", "modal"):
                    for theme in ("dark", "light"):
                        url = f"file:///{(DEV / f'preview-{scene}.html').as_posix()}?theme={theme}"
                        p.cmd("Page.navigate", {"url": url})
                        time.sleep(1.8)
                        # 停掉入场动画以便截图稳定
                        p.ev("document.querySelectorAll('*').forEach(e => { e.style.animation = 'none'; })")
                        time.sleep(0.1)
                        m = p.ev("""JSON.stringify({
                            theme: document.documentElement.getAttribute('data-theme'),
                            sw: document.documentElement.scrollWidth,
                            bw: document.body.scrollWidth,
                            iw: window.innerWidth,
                            cards: document.querySelectorAll('#targets .target').length
                        })""")
                        info = json.loads(m)
                        ok = info["sw"] <= info["iw"] and info["bw"] <= info["iw"]
                        overflow_report.append((scene, theme, width, ok, info["sw"], info["iw"]))

                        # 关键页在桌面宽度截图（全页高度）
                        if width == 1440:
                            h = p.ev("Math.min(Math.ceil(document.documentElement.scrollHeight), 6000)")
                            p.cmd("Emulation.setDeviceMetricsOverride", {"width": width, "height": h, "deviceScaleFactor": 1, "mobile": False})
                            time.sleep(0.15)
                            shot = p.cmd("Page.captureScreenshot", {"format": "png", "captureBeyondViewport": True})["data"]
                            import base64
                            out = DEV / f"shot-{theme}-{scene}.png"
                            out.write_bytes(base64.b64decode(shot))
                            # 截完恢复，避免影响后续测量
                            p.cmd("Emulation.setDeviceMetricsOverride", {"width": width, "height": 900, "deviceScaleFactor": 1, "mobile": False})

                        # 对比度检查（在 1440 档做一遍）
                        if width == 1440:
                            pairs = p.ev("""(function(){
                                function sel(s){ const e=document.querySelector(s); if(!e) return null;
                                    const cs=getComputedStyle(e);
                                    function parse(c){ const m=c.match(/[\\d.]+/g); if(!m) return [0,0,0,1]; return [+m[0],+m[1],+m[2], m.length>3?+m[3]:1]; }
                                    // 自底向上合成半透明背景层
                                    const layers=[]; let n=e;
                                    while(n){ const b=getComputedStyle(n).backgroundColor; if(b && b!=='transparent') layers.push(parse(b)); n=n.parentElement; }
                                    let bg=[255,255,255];
                                    for(let i=layers.length-1;i>=0;i--){ const [r,g,b,a]=layers[i]; bg=[r*a+bg[0]*(1-a), g*a+bg[1]*(1-a), b*a+bg[2]*(1-a)]; }
                                    return {fg: cs.color, bg: 'rgb(' + bg.map(Math.round).join(', ') + ')'};
                                }
                                return JSON.stringify({
                                    body: sel('.brand-sub'),
                                    desc: sel('.t-desc'),
                                    hint: sel('.acc-note'),
                                    fieldLabel: sel('.key-field input'),
                                    secNo: sel('.sec-no'),
                                    muted: sel('.sec-hint')
                                });
                            })()""")
                            if pairs:
                                pd = json.loads(pairs)
                                for k, v in pd.items():
                                    if v:
                                        print(f"contrast[{theme}] {k}: {contrast(v['fg'], v['bg'])}:1 ({v['fg']} on {v['bg']})")

            # 主题按钮点击切换验证
            p.cmd("Emulation.setDeviceMetricsOverride", {"width": 1280, "height": 900, "deviceScaleFactor": 1, "mobile": False})
            p.cmd("Page.navigate", {"url": f"file:///{(DEV / 'preview-home.html').as_posix()}"})
            time.sleep(1.2)
            p.ev("localStorage.removeItem('evanone.theme');")
            t0 = p.ev("document.documentElement.getAttribute('data-theme')")
            p.ev("document.getElementById('themeToggle').click()")
            t1 = p.ev("document.documentElement.getAttribute('data-theme') + '|' + document.getElementById('themeLabel').textContent + '|' + localStorage.getItem('evanone.theme')")
            p.ev("document.getElementById('themeToggle').click()")
            t2 = p.ev("document.documentElement.getAttribute('data-theme')")
            print(f"theme toggle: {t0} -> {t1} -> {t2}")

            bad = [r for r in overflow_report if not r[3]]
            print(f"overflow checks: {len(overflow_report) - len(bad)}/{len(overflow_report)} passed; failures={bad}")
            p.close()
        finally:
            proc.terminate()
            try:
                proc.wait(timeout=10)
            except Exception:
                proc.kill()


if __name__ == "__main__":
    main()
