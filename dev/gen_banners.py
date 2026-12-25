"""将 EvanOne 站点推广横幅与海报 HTML 导出为精确尺寸 PNG（无头 Edge + CDP）。

用法：python dev/gen_banners.py
"""
import base64
import json
import pathlib
import subprocess
import tempfile
import time
import urllib.request

import websocket

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "assets" / "banners" / "evanone-connect"
EDGE = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"
PORT = 9244

SPECS = [
    ("gradient-1500x500.html", "gradient-1500x500.png", 1500, 500),
    ("social-1280x640.html", "social-1280x640.png", 1280, 640),
    ("poster-1080x1080.html", "poster-1080x1080.png", 1080, 1080),
]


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
        r = self.cmd("Runtime.evaluate", {"expression": expr, "returnByValue": True})
        return r.get("result", {}).get("value")

    def close(self):
        self.ws.close()


def main():
    with tempfile.TemporaryDirectory(prefix="edge-banners-") as prof:
        proc = subprocess.Popen([
            EDGE, "--headless=new", "--disable-gpu", "--no-first-run", "--hide-scrollbars",
            f"--remote-debugging-port={PORT}", f"--user-data-dir={prof}",
            "--window-size=1600,1200", "about:blank",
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
            if not pages:
                raise RuntimeError("无法连接无头 Edge 调试端口")

            p = Page(pages[0]["webSocketDebuggerUrl"])
            p.cmd("Page.enable")
            p.cmd("Runtime.enable")

            for html_name, png_name, w, h in SPECS:
                p.cmd("Emulation.setDeviceMetricsOverride", {
                    "width": w, "height": h, "deviceScaleFactor": 1, "mobile": False,
                })
                p.cmd("Page.navigate", {"url": (OUT / html_name).as_uri()})
                time.sleep(1.4)
                # 等待 @font-face 与图片加载完毕
                for _ in range(20):
                    ready = p.ev("document.fonts.status === 'loaded' && [...document.images].every(i => i.complete && i.naturalWidth > 0)")
                    if ready:
                        break
                    time.sleep(0.15)
                data = p.cmd("Page.captureScreenshot", {
                    "format": "png", "captureBeyondViewport": True,
                })["data"]
                out = OUT / png_name
                out.write_bytes(base64.b64decode(data))
                print(f"{png_name}: {w}x{h} ({out.stat().st_size} bytes)")
            p.close()
        finally:
            proc.terminate()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()


if __name__ == "__main__":
    main()
