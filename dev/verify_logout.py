"""验证账号退出登录：登录态展示退出按钮、退出彻底清空内存与 Key、重登可用。"""
import base64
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
PORT = 9232


def main():
    with tempfile.TemporaryDirectory(prefix="edge-logout-") as prof:
        proc = subprocess.Popen([
            EDGE, "--headless=new", "--disable-gpu", "--no-first-run", "--hide-scrollbars",
            f"--remote-debugging-port={PORT}", f"--user-data-dir={prof}",
            "--window-size=1280,1000", "about:blank",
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
            ws = websocket.create_connection(pages[0]["webSocketDebuggerUrl"], timeout=30, suppress_origin=True)
            seq = [0]

            def cmd(method, params=None):
                seq[0] += 1
                mid = seq[0]
                ws.send(json.dumps({"id": mid, "method": method, "params": params or {}}))
                while True:
                    m = json.loads(ws.recv())
                    if m.get("id") == mid:
                        return m.get("result", {})

            def ev(expr):
                r = cmd("Runtime.evaluate", {"expression": expr, "returnByValue": True, "awaitPromise": True})
                return r.get("result", {}).get("value")

            cmd("Page.enable")
            url = f"file:///{(DEV / 'preview-account.html').as_posix()}?theme=dark"
            cmd("Page.navigate", {"url": url})
            time.sleep(2.2)
            ev("document.querySelectorAll('*').forEach(e => { e.style.animation = 'none'; })")

            s1 = json.loads(ev("""JSON.stringify({
                loggedIn: account.loggedIn, keys: account.keys.length,
                keyLen: effectiveKey().length, logoutHidden: document.getElementById('logoutBtn').hidden,
                loginText: document.getElementById('loginBtn').textContent,
                previewDisabled: document.getElementById('previewBtn').disabled
            })"""))
            print("1) logged in:", s1)
            assert s1["loggedIn"] and s1["keys"] == 2 and s1["keyLen"] > 0 and not s1["logoutHidden"]
            assert s1["loginText"] == "重新登录" and not s1["previewDisabled"]

            shot = cmd("Page.captureScreenshot", {"format": "png"})["data"]
            (DEV / "shot-account-loggedin.png").write_bytes(base64.b64decode(shot))

            ev("document.getElementById('logoutBtn').click()")
            time.sleep(0.2)
            s2 = json.loads(ev("""JSON.stringify({
                loggedIn: account.loggedIn, token: account.token, user: account.user,
                keys: account.keys.length, keyIndex: account.keyIndex,
                effKey: effectiveKey(), logoutHidden: document.getElementById('logoutBtn').hidden,
                loginText: document.getElementById('loginBtn').textContent,
                accHidden: document.getElementById('accResult').hidden,
                accHtmlLen: document.getElementById('accResult').innerHTML.length,
                passVal: document.getElementById('accPass').value,
                previewDisabled: document.getElementById('previewBtn').disabled,
                actionText: document.getElementById('actionText').textContent,
                toast: document.getElementById('toast').textContent
            })"""))
            print("2) after logout:", s2)
            assert not s2["loggedIn"] and s2["token"] == "" and s2["user"] is None
            assert s2["keys"] == 0 and s2["keyIndex"] == -1 and s2["effKey"] == ""
            assert s2["logoutHidden"] and s2["loginText"] == "登录本站"
            assert s2["accHidden"] and s2["accHtmlLen"] == 0 and s2["passVal"] == ""
            assert s2["previewDisabled"] and "还缺 API Key" in s2["actionText"]

            shot = cmd("Page.captureScreenshot", {"format": "png"})["data"]
            (DEV / "shot-account-logout.png").write_bytes(base64.b64decode(shot))

            # 切手动模式填 Key 后预览仍可用
            s3 = json.loads(ev("""(function(){
                document.querySelector('#modeSwitch button[data-mode="manual"]').click();
                const k = document.getElementById('key');
                k.value = 'sk-manual-key-after-logout-123';
                k.dispatchEvent(new Event('input', { bubbles: true }));
                return JSON.stringify({ mode: mode, previewDisabled: document.getElementById('previewBtn').disabled });
            })()"""))
            print("3) manual mode after logout:", s3)
            assert s3["mode"] == "manual" and not s3["previewDisabled"]

            # 回到账号模式重新登录
            ev("""(function(){
                document.querySelector('#modeSwitch button[data-mode="account"]').click();
                document.getElementById('accPass').value = 'demo-password';
                document.getElementById('loginBtn').click();
            })()""")
            time.sleep(1.5)
            s4 = json.loads(ev("JSON.stringify({ loggedIn: account.loggedIn, keys: account.keys.length, logoutHidden: document.getElementById('logoutBtn').hidden, loginText: document.getElementById('loginBtn').textContent })"))
            print("4) re-login:", s4)
            assert s4["loggedIn"] and s4["keys"] == 2 and not s4["logoutHidden"] and s4["loginText"] == "重新登录"

            print("ALL LOGOUT CHECKS PASSED")
            ws.close()
        finally:
            proc.terminate()
            try:
                proc.wait(timeout=10)
            except Exception:
                proc.kill()


if __name__ == "__main__":
    main()
