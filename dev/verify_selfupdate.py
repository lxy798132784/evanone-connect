#!/usr/bin/env python3
"""软件左下角版本号与新版本弹窗（含更新内容展示、暂不更新、立即更新进度、失败重试）浏览器回归验证。
前置：先运行 python dev/gen_preview.py 生成最新 preview-targets.html。
"""
import base64
import json
import pathlib
import subprocess
import sys
import tempfile
import time
import urllib.request

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from verify_style import Page, EDGE  # noqa: E402

ROOT = pathlib.Path(__file__).resolve().parent.parent
DEV = ROOT / "dev"
PORT = 9247

failures = []


def ok(cond, msg):
    if not cond:
        failures.append(msg)
        print("[FAIL]", msg)
    else:
        print("[OK]", msg)


def evj(p, expr):
    r = p.cmd("Runtime.evaluate", {"expression": expr, "returnByValue": True, "awaitPromise": True})
    if "exceptionDetails" in r:
        raise RuntimeError(f"JS exception in {expr[:120]}: {r['exceptionDetails']}")
    return r.get("result", {}).get("value")


def shot(p, name):
    data = p.cmd("Page.captureScreenshot", {"format": "png"})["data"]
    (DEV / name).write_bytes(base64.b64decode(data))


def main():
    conf = json.loads((ROOT / "src-tauri" / "tauri.conf.json").read_text(encoding="utf-8"))
    cur_ver = conf["version"]
    with tempfile.TemporaryDirectory(prefix="edge-selfupd-") as prof:
        proc = subprocess.Popen([
            EDGE, "--headless=new", "--disable-gpu", "--no-first-run", "--hide-scrollbars",
            f"--remote-debugging-port={PORT}", f"--user-data-dir={prof}",
            "--window-size=1280,900", "about:blank",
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
            p.cmd("Emulation.setDeviceMetricsOverride", {"width": 1280, "height": 900, "deviceScaleFactor": 1, "mobile": False})
            url = f"file:///{(DEV / 'preview-targets.html').as_posix()}?theme=dark"
            p.cmd("Page.navigate", {"url": url})
            time.sleep(2.4)

            base = evj(p, """(function(){
                const btn = document.getElementById('appVersionBtn');
                const r = btn.getBoundingClientRect();
                const foot = btn.parentElement.getBoundingClientRect();
                return {
                    txt: document.getElementById('appVerText').textContent.trim(),
                    st: document.getElementById('appVerStatus').textContent.trim(),
                    inFoot: r.left >= foot.left - 1 && r.right <= foot.right + 1,
                    btnW: Math.round(r.width), footW: Math.round(foot.width),
                    overflow: btn.scrollWidth <= btn.clientWidth + 1,
                    overlayHidden: document.getElementById('overlay').hidden,
                    modalCloseBottomGap: Math.round(document.querySelector('.sidebar').getBoundingClientRect().bottom - r.bottom)
                };
            })()""")
            print("initial badge:", base)
            ok(base["txt"] == f"v{cur_ver}", f"左下角显示当前版本号 v{cur_ver}: {base}")
            ok(base["st"] == "检查更新" and base["overlayHidden"], f"默认状态显示「检查更新」且不自动弹窗: {base}")
            ok(base["inFoot"] and base["overflow"], f"版本按钮不超出侧栏宽度: {base}")

            notes_md = (
                "- **新增软件自动更新**：左下角版本号支持一键检查更新\n"
                "- **弹窗展示更新内容**：支持列表、**加粗** 与 `代码` 样式\n"
                "### 兼容与修复\n"
                "- 修复安装包解析 <img src=x onerror='window.__xss=1'> 问题\n\n"
                "普通段落说明文字。"
            )
            auto_res = evj(p, f"""(async function(){{
                window.__mockAppUpdate = {{
                    latest_version: "9.9.1",
                    update_available: true,
                    release_notes: {json.dumps(notes_md, ensure_ascii=False)}
                }};
                appLatestInfo = null;
                await checkAppUpdateNow(false);
                const box = document.getElementById('appUpdNotesBox');
                return {{
                    open: !document.getElementById('overlay').hidden,
                    title: document.getElementById('modalTitle').textContent,
                    sub: document.getElementById('modalSub').textContent,
                    curCard: document.querySelector('.upd-ver-card strong')?.textContent || '',
                    newCard: document.querySelector('.upd-ver-card.on strong')?.textContent || '',
                    notesText: box ? box.textContent : '',
                    liCount: box ? box.querySelectorAll('li').length : 0,
                    strongCount: box ? box.querySelectorAll('strong').length : 0,
                    imgCount: box ? box.querySelectorAll('img').length : 0,
                    xss: !!window.__xss,
                    btnHasUpd: document.getElementById('appVersionBtn').classList.contains('has-update'),
                    btnStatus: document.getElementById('appVerStatus').textContent.trim(),
                    footBtns: Array.from(document.querySelectorAll('#modalFoot button')).map(b => b.textContent.trim())
                }};
            }})()""")
            print("auto modal:", {k: v for k, v in auto_res.items() if k != "notesText"})
            ok(auto_res["open"] and auto_res["title"] == "发现新版本 v9.9.1", f"发现新版本自动弹窗: {auto_res['title']}")
            ok(auto_res["curCard"] == f"v{cur_ver}" and auto_res["newCard"] == "v9.9.1", "弹窗内展示当前版本与最新版本对比")
            ok("新增软件自动更新" in auto_res["notesText"] and "弹窗展示更新内容" in auto_res["notesText"] and "普通段落说明文字。" in auto_res["notesText"], "弹窗清晰展示完整更新内容")
            ok(auto_res["liCount"] == 3 and auto_res["strongCount"] >= 2 and auto_res["imgCount"] == 0 and not auto_res["xss"], "更新内容列表/加粗渲染正常且 HTML 已安全转义")
            ok(auto_res["btnHasUpd"] and auto_res["btnStatus"] == "新版本 v9.9.1" and auto_res["footBtns"] == ["暂不更新", "立即更新"], "版本徽标高亮新版本的按钮为「暂不更新 / 立即更新」")
            shot(p, "shot-self-update-dark.png")

            # 浅色主题截图
            evj(p, "document.documentElement.dataset.theme = 'light'")
            time.sleep(0.15)
            shot(p, "shot-self-update-light.png")
            evj(p, "document.documentElement.dataset.theme = 'dark'")

            skip_res = evj(p, """(async function(){
                const cancelBtn = Array.from(document.querySelectorAll('#modalFoot button')).find(b => b.textContent.trim() === '暂不更新');
                cancelBtn.click();
                const closedAfterSkip = document.getElementById('overlay').hidden;
                // 同一版本再次自动检查不应反复弹窗骚扰
                await checkAppUpdateNow(false);
                const closedOnRepeatAuto = document.getElementById('overlay').hidden;
                const stillBadge = document.getElementById('appVersionBtn').classList.contains('has-update');
                // 手动点击版本徽标立即重新打开更新弹窗
                document.getElementById('appVersionBtn').click();
                await new Promise(r => setTimeout(r, 50));
                const reopenedByClick = !document.getElementById('overlay').hidden && document.getElementById('modalTitle').textContent === '发现新版本 v9.9.1';
                return { closedAfterSkip, closedOnRepeatAuto, stillBadge, reopenedByClick };
            })()""")
            print("skip & reopen:", skip_res)
            ok(all(skip_res.values()), f"暂不更新关闭、同版本不重复弹窗、点版本徽标可重新打开: {skip_res}")

            # 模拟下载/安装进度成功流程：更新期间禁止关闭弹窗
            prog_res = evj(p, """(async function(){
                Array.from(document.querySelectorAll('#modalFoot button')).find(b => b.textContent.trim() === '立即更新').click();
                await new Promise(r => setTimeout(r, 150));
                const wrapShown = !document.getElementById('appUpdProgWrap').hidden;
                const btnsDisabledDuring = Array.from(document.querySelectorAll('#modalFoot button')).every(b => b.disabled);
                closeModal(); // 更新中应被拒绝
                const stillOpenDuringInstall = !document.getElementById('overlay').hidden;
                let finalStage = '', finalPct = '';
                for (let i = 0; i < 30; i++) {
                    await new Promise(r => setTimeout(r, 100));
                    finalStage = document.getElementById('appUpdStage').textContent;
                    finalPct = document.getElementById('appUpdPct').textContent;
                    if (finalPct === '100%') break;
                }
                return { wrapShown, btnsDisabledDuring, stillOpenDuringInstall, finalStage, finalPct, started: window.__appUpdateStarted || 0 };
            })()""")
            print("progress:", prog_res)
            ok(prog_res["wrapShown"] and prog_res["btnsDisabledDuring"] and prog_res["stillOpenDuringInstall"] and prog_res["finalPct"] == "100%" and prog_res["started"] == 1, f"立即更新触发进度与防误关: {prog_res}")

            # 模拟失败可重试
            fail_res = evj(p, """(async function(){
                appUpdating = false;
                appUpdateModalOpen = false;
                closeModal();
                window.__mockAppUpdate.installError = '模拟下载中断：网络连接重置';
                appPromptedVersions.clear();
                await checkAppUpdateNow(true);
                Array.from(document.querySelectorAll('#modalFoot button')).find(b => b.textContent.trim() === '立即更新').click();
                let errVisible = false, errMsg = '', retryTxt = '';
                for (let i = 0; i < 40; i++) {
                    await new Promise(r => setTimeout(r, 100));
                    const eb = document.getElementById('appUpdErr');
                    if (eb && !eb.hidden) {
                        errVisible = true; errMsg = eb.textContent;
                        retryTxt = document.querySelectorAll('#modalFoot button')[1].textContent.trim();
                        break;
                    }
                }
                const canCloseAfterFail = !appUpdating;
                return { errVisible, errMsg, retryTxt, canCloseAfterFail };
            })()""")
            print("fail retry:", fail_res)
            ok(fail_res["errVisible"] and "网络连接重置" in fail_res["errMsg"] and fail_res["retryTxt"] == "重试更新" and fail_res["canCloseAfterFail"], f"失败显示原因并可重试/关闭: {fail_res}")

            # 已是最新版手动点击 toast；检查失败手动点击弹错误弹窗
            misc_res = evj(p, """(async function(){
                appUpdating = false;
                closeModal();
                window.__mockAppUpdate = { latest_version: "9.9.1", update_available: false };
                appLatestInfo = null;
                document.getElementById('appVersionBtn').click();
                await new Promise(r => setTimeout(r, 120));
                const toastTxt = document.getElementById('toast').textContent;
                const toastShown = !document.getElementById('toast').hidden;
                const modalClosedOnLatest = document.getElementById('overlay').hidden;

                window.__mockAppUpdate = { failCheck: 'TLS 握手失败（模拟）' };
                appLatestInfo = null;
                await new Promise(r => setTimeout(r, 50));
                document.getElementById('appVersionBtn').click();
                for (let i = 0; i < 20 && document.getElementById('errorOverlay').hidden; i++) await new Promise(r => setTimeout(r, 50));
                const errOpen = !document.getElementById('errorOverlay').hidden;
                const errTitle = document.getElementById('errModalTitle').textContent;
                closeErrorModal();
                return { toastTxt, toastShown, modalClosedOnLatest, errOpen, errTitle };
            })()""")
            print("misc:", misc_res)
            ok(misc_res["toastShown"] and "已是最新版本" in misc_res["toastTxt"] and misc_res["modalClosedOnLatest"], "已是最新版手动检查只提示 toast 不弹窗")
            ok(misc_res["errOpen"] and misc_res["errTitle"] == "检查软件更新失败", "手动检查失败弹出可重试/去 GitHub 下载的错误弹窗")

            p.close()
        finally:
            proc.terminate()
            try:
                proc.wait(timeout=5)
            except Exception:
                proc.kill()

    if failures:
        print(f"\n=== RESULT: {len(failures)} FAILED ===")
        sys.exit(1)
    print("\n=== RESULT ===\nALL SELF-UPDATE BADGE / MODAL / PROGRESS CHECKS PASSED")


if __name__ == "__main__":
    main()
