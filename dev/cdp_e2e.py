"""通过 WebView2 远程调试端口（9222）驱动真实应用做端到端核对。
前置：以 WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9222 启动 evanone-connect.exe
用法：python dev/cdp_e2e.py
"""
import json
import sys
import time
import urllib.request

import websocket


def targets():
    return json.load(urllib.request.urlopen("http://127.0.0.1:9222/json", timeout=5))


class Cdp:
    def __init__(self):
        ts = [t for t in targets() if t.get("type") == "page"]
        if not ts:
            raise SystemExit("no page target on 9222")
        self.ws = websocket.create_connection(ts[0]["webSocketDebuggerUrl"], timeout=30, suppress_origin=True)
        self.i = 0

    def ev(self, expr, await_promise=True):
        self.i += 1
        mid = self.i
        self.ws.send(json.dumps({
            "id": mid,
            "method": "Runtime.evaluate",
            "params": {"expression": expr, "awaitPromise": await_promise, "returnByValue": True},
        }))
        while True:
            msg = json.loads(self.ws.recv())
            if msg.get("id") == mid:
                r = msg.get("result", {})
                if "exceptionDetails" in r:
                    ex = r["exceptionDetails"]
                    return {"__error__": (ex.get("exception") or {}).get("description") or str(ex)}
                return r.get("result", {}).get("value")

    def close(self):
        self.ws.close()


def main():
    c = Cdp()
    print("1) DOM:", c.ev("document.title + ' | targets=' + document.querySelectorAll('#targets .target').length"))
    print("   cards:", c.ev(
        "Array.from(document.querySelectorAll('#targets .target')).map(e => e.dataset.id + (e.classList.contains('on') ? '[x]' : '[ ]')).join(' ')"))

    info = c.ev("window.__TAURI__.core.invoke('app_info')")
    print("2) app_info:", json.dumps(info, ensure_ascii=False) if isinstance(info, dict) else info)

    filled = c.ev("""(function(){
        var k = document.querySelector('#key');
        k.value = 'sk-e2e-demo-key-0123456789';
        k.dispatchEvent(new Event('input', { bubbles: true }));
        return k.value;
    })()""")
    print("3) typed key:", filled)
    time.sleep(1.0)
    print("   previewBtn disabled after key+selected:", c.ev("document.querySelector('#previewBtn').disabled"))
    print("   settings.json content:", c.ev("window.__TAURI__.core.invoke('load_settings').then(s => JSON.stringify({saved_key: s.saved_key, login_mode: s.login_mode, remember: s.remember_key}))"))

    c.ev("document.querySelector('#fetchModelsBtn').click()")
    time.sleep(2.5)
    print("4) fetch with invalid key -> toast:", c.ev("document.querySelector('#toast').textContent"))

    err = c.ev("""window.__TAURI__.core.invoke('site_login', {site:'https://evanone.com', user:'__probe_not_exist__', pass:'wrong-password-123'}).then(() => 'UNEXPECTED OK', e => String(e))""")
    print("5) real site_login wrong creds ->", err)

    c.close()


if __name__ == "__main__":
    main()
