"""验证官网跳转按钮、应用 Logo、编辑按钮与自定义 JSON 写入预览。"""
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
PORT = 9237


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
    url_base = f"file:///{(DEV / 'preview-home.html').as_posix()}"
    with tempfile.TemporaryDirectory(prefix="edge-custom-") as prof:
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
            p.cmd("Emulation.setDeviceMetricsOverride", {"width": 1180, "height": 820, "deviceScaleFactor": 1, "mobile": False})

            navigate(p, url_base + "?theme=dark")

            # 1) Logo 加载与编辑按钮存在（切到全部）
            logo_res = json.loads(p.ev("""(function(){
                document.querySelector('.nav-item[data-nav="targets"]').click();
                document.querySelector('#targetFilter button[data-filter="all"]').click();
                const cards = Array.from(document.querySelectorAll('#targets .target'));
                const imgs = cards.map(c => c.querySelector('.t-avatar img'));
                return JSON.stringify({
                    total: cards.length,
                    withImg: imgs.filter(Boolean).length,
                    broken: imgs.filter(im => im && (im.complete && im.naturalWidth === 0)).map(im => im.src),
                    withEdit: cards.filter(c => c.querySelector('.t-edit')).length,
                });
            })()"""))
            print("logos:", logo_res)
            if not (logo_res["total"] == 36 and logo_res["withImg"] == 36 and logo_res["withEdit"] == 36 and not logo_res["broken"]):
                failures.append(f"logo check failed: {logo_res}")
            shot(p, "shot-custom-targets-dark.png")

            # 2) 编辑按钮不切换勾选，打开弹窗预填并自动预览（Key 打码）
            ed_open = json.loads(p.ev("""(function(){
                selected = new Set(['claude_code']);
                renderTargets();
                const beforeSel = selected.has('claude_code');
                document.querySelector('#targets .target[data-id="claude_code"] .t-edit').click();
                return JSON.stringify({ beforeSel, afterSelStill: selected.has('claude_code'), open: !document.getElementById('overlay').hidden, wide: document.getElementById('modal').classList.contains('modal-xl') });
            })()"""))
            time.sleep(1.2)
            ed_first = json.loads(p.ev("""(function(){
                const pre = document.querySelector('#ovPrevBody .ov-pre');
                return JSON.stringify({
                    cards: document.querySelectorAll('#ovFilesList .ov-file-card').length,
                    path: document.querySelector('.ov-path') && document.querySelector('.ov-path').value,
                    hasAfter: !!pre && pre.textContent.includes('ANTHROPIC_BASE_URL'),
                    keyLeaked: pre ? pre.textContent.includes('sk-evanone-demo-key-00009f2c') : false,
                    btnSel: document.querySelector('#targets .target[data-id="claude_code"] .t-edit').className
                });
            })()"""))
            print("editor open:", ed_open, "first preview:", ed_first)
            if not (ed_open["beforeSel"] and ed_open["afterSelStill"] and ed_open["open"] and ed_open["wide"] and ed_first["cards"] == 1 and ed_first["hasAfter"] and not ed_first["keyLeaked"]):
                failures.append(f"editor open/prefill failed: {ed_open} {ed_first}")
            shot(p, "shot-custom-editor-dark.png")

            # 3) 合并片段 + 改路径 + 实时预览
            p.ev("""(function(){
                const card = document.querySelector('.ov-file-card');
                const pathIn = card.querySelector('.ov-path');
                pathIn.value = 'C:////custom////my-claude.json';
                pathIn.dispatchEvent(new Event('input'));
                card.querySelector('.ov-merge').value = 'merge';
                card.querySelector('.ov-merge').dispatchEvent(new Event('change'));
                const ta = card.querySelector('.ov-content');
                ta.value = '{"env":{"CUSTOM_FLAG":"1","OLD":null}}';
                ta.dispatchEvent(new Event('input'));
            })()""")
            time.sleep(1.0)
            merge_res = json.loads(p.ev("""(function(){
                const pre = document.querySelector('#ovPrevBody .ov-pre');
                return JSON.stringify({
                    pre: pre ? pre.textContent : '',
                    pathText: (document.querySelector('.ov-prev-path') || {}).textContent || ''
                });
            })()"""))
            try:
                pv = json.loads(merge_res["pre"])
                merge_ok = pv.get("env", {}).get("CUSTOM_FLAG") == "1" and pv.get("env", {}).get("OLD") is None and pv.get("env", {}).get("KEEP") == "yes" and "custom" in merge_res["pathText"]
            except Exception:
                merge_ok = False
            print("merge preview ok:", merge_ok)
            if not merge_ok:
                failures.append(f"merge preview failed: {merge_res}")

            # 4) 非法 JSON 报错且不能保存
            p.ev("""(function(){
                const ta = document.querySelector('.ov-content');
                ta.value = '{ broken json ';
                ta.dispatchEvent(new Event('input'));
            })()""")
            time.sleep(1.0)
            bad_res = json.loads(p.ev("""(function(){
                const errShown = !!document.querySelector('#ovPrevBody .ov-err-box');
                document.getElementById('ovSaveBtn').click();
                return JSON.stringify({ errShown });
            })()"""))
            time.sleep(0.8)
            still_open = p.ev("!document.getElementById('overlay').hidden")
            err_pop = json.loads(p.ev("""(function(){
                const open = !document.getElementById('errorOverlay').hidden;
                const title = document.getElementById('errModalTitle').textContent;
                if (open) document.getElementById('errOkBtn').click();
                return JSON.stringify({ open, title });
            })()"""))
            print("invalid json blocked:", bad_res, "stillOpen:", still_open, "errPop:", err_pop)
            if not (bad_res["errShown"] and still_open):
                failures.append("invalid JSON was not blocked or error not shown")
            if not (err_pop["open"] and err_pop["title"] == "自定义规则校验未通过"):
                failures.append(f"invalid JSON save did not show error modal: {err_pop}")

            # 5) 改回合法 JSON 保存 -> 卡片出现自定义徽标 -> 再打开载入保存值 -> 恢复默认
            p.ev("""(function(){
                const ta = document.querySelector('.ov-content');
                ta.value = '{"env":{"CUSTOM_FLAG":"2"}}';
                ta.dispatchEvent(new Event('input'));
            })()""")
            time.sleep(0.9)
            p.ev("document.getElementById('ovSaveBtn').click()")
            time.sleep(1.0)
            saved_state = json.loads(p.ev("""(function(){
                return JSON.stringify({
                    closed: document.getElementById('overlay').hidden,
                    badge: !!document.querySelector('#targets .target[data-id="claude_code"] .ov-pill'),
                    ovEnabled: !!(settings.target_overrides && settings.target_overrides.claude_code && settings.target_overrides.claude_code.enabled),
                    pathSaved: settings.target_overrides.claude_code.files[0].path
                });
            })()"""))
            print("saved override:", saved_state)
            if not (saved_state["closed"] and saved_state["badge"] and saved_state["ovEnabled"] and "custom" in saved_state["pathSaved"]):
                failures.append(f"save override failed: {saved_state}")

            p.ev("document.querySelector('#targets .target[data-id=\"claude_code\"] .t-edit').click()")
            time.sleep(1.2)
            reopen_ok = p.ev("document.querySelector('.ov-path').value.includes('custom')")
            p.ev("document.getElementById('ovResetBtn').click()")
            time.sleep(0.8)
            reset_ok = p.ev("!settings.target_overrides.claude_code && !document.querySelector('#targets .target[data-id=\"claude_code\"] .ov-pill')")
            print("reopen saved & reset default:", reopen_ok, reset_ok)
            if not (reopen_ok and reset_ok):
                failures.append("reopen/reset override failed")

            # 6) 多文件（Codex）与 CC Switch 编辑弹窗
            p.ev("openTargetEditor('codex')")
            time.sleep(1.2)
            codex_cnt = p.ev("document.querySelectorAll('#ovFilesList .ov-file-card').length")
            p.ev("document.getElementById('ovCloseBtn') ? null : document.getElementById('modalClose').click()")
            p.ev("openTargetEditor('ccswitch')")
            time.sleep(1.2)
            cc_ok = p.ev("!!document.getElementById('ovDbPath') && document.getElementById('ovAddFileBtn').hidden")
            p.ev("closeModal()")
            print("codex files:", codex_cnt, "ccswitch special UI:", cc_ok)
            if codex_cnt < 1 or not cc_ok:
                failures.append(f"multi-file/ccswitch modal failed: codex={codex_cnt}, cc={cc_ok}")

            # 7) 官网跳转按钮触发 open_external，且不跳转当前 WebView
            jump_res = json.loads(p.ev("""(function(){
                window.__openedUrls = [];
                document.getElementById('siteJumpTop').click();
                document.getElementById('promoSiteBtn').click();
                document.querySelector('.nav-item[data-nav="connect"]').click();
                document.querySelector('#manualPane [data-open-site]').click();
                return JSON.stringify({ href: location.href });
            })()"""))
            time.sleep(0.6)
            opened = p.ev("JSON.stringify(window.__openedUrls || [])")
            opened_list = json.loads(opened)
            print("jump urls:", opened_list)
            if opened_list != ["https://evanone.com", "https://evanone.com", "https://evanone.com"] or not jump_res["href"].endswith("preview-home.html?theme=dark"):
                failures.append(f"open_external jump failed: {opened_list}")

            # 8) 双主题对比度、无溢出与截图（编辑器弹窗 & 连接页）
            for theme in ("dark", "light"):
                navigate(p, f"{url_base}?theme={theme}")
                p.ev("openTargetEditor('claude_code')")
                time.sleep(1.2)
                m = json.loads(p.ev("""(function(){
                    const r = document.getElementById('modal').getBoundingClientRect();
                    return JSON.stringify({ left: r.left, right: r.right, top: r.top, bottom: r.bottom, iw: window.innerWidth, ih: window.innerHeight,
                        sw: document.documentElement.scrollWidth, msW: document.getElementById('modalBody').scrollWidth, msC: document.getElementById('modalBody').clientWidth });
                })()"""))
                ok_m = m["left"] >= 0 and m["right"] <= m["iw"] and m["bottom"] <= m["ih"] and m["msW"] <= m["msC"] + 1
                print(f"modal fit {theme}:", ok_m, m)
                if not ok_m:
                    failures.append(f"modal overflow {theme}: {m}")
                if theme == "light":
                    shot(p, "shot-custom-editor-light.png")
                else:
                    shot(p, "shot-custom-editor-1280-dark.png")

                # 对比度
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
                    return JSON.stringify({ topSub: sel('.ov-top-sub'), varChip: sel('.ov-var-chip code'), fileName: sel('.ov-file-basename'), pre: sel('.ov-pre'), prevPath: sel('.ov-prev-path') });
                })()"""))
                for k, v in pairs.items():
                    if v:
                        c = contrast(v["fg"], v["bg"])
                        print(f"contrast[{theme}] {k}: {c}:1")
                        if c < 4.5:
                            failures.append(f"contrast {theme} {k} = {c}")
                p.ev("closeModal()")

                # 连接页推广按钮与跳转链接对比度 + 无溢出
                p.ev("document.querySelector('.nav-item[data-nav=\"connect\"]').click()")
                time.sleep(0.2)
                if theme == "light":
                    shot(p, "shot-custom-connect-light.png")
                cpairs = json.loads(p.ev("""(function(){
                    function parse(c){ const m=c.match(/[\\d.]+/g); if(!m) return [0,0,0,1]; return [+m[0],+m[1],+m[2], m.length>3?+m[3]:1]; }
                    function sel(s){ const e=document.querySelector(s); if(!e) return null;
                        const cs=getComputedStyle(e);
                        const layers=[]; let n=e;
                        while(n){ const b=getComputedStyle(n).backgroundColor; if(b && b!=='transparent') layers.push(parse(b)); n=n.parentElement; }
                        let bg=[255,255,255];
                        for(let i=layers.length-1;i>=0;i--){ const [r,g,b,a]=layers[i]; bg=[r*a+bg[0]*(1-a), g*a+bg[1]*(1-a), b*a+bg[2]*(1-a)]; }
                        return {fg: cs.color, bg: 'rgb(' + bg.map(Math.round).join(', ') + ')'};
                    }
                    return JSON.stringify({ sitePill: sel('.site-pill'), promoBtn: sel('.promo-btn'), linkBtn: sel('.link-btn'), sw: document.documentElement.scrollWidth, iw: window.innerWidth });
                })()"""))
                for k in ("sitePill", "promoBtn", "linkBtn"):
                    c = contrast(cpairs[k]["fg"], cpairs[k]["bg"])
                    print(f"contrast[{theme}] {k}: {c}:1")
                    if c < 4.5:
                        failures.append(f"promo contrast {theme} {k} = {c}")
                if cpairs["sw"] > cpairs["iw"]:
                    failures.append(f"page overflow {theme}")

            # 窄窗口 980x700 弹窗检查
            p.cmd("Emulation.setDeviceMetricsOverride", {"width": 980, "height": 700, "deviceScaleFactor": 1, "mobile": False})
            navigate(p, url_base + "?theme=dark")
            p.ev("openTargetEditor('claude_code')")
            time.sleep(1.2)
            small_m = json.loads(p.ev("""(function(){
                const r = document.getElementById('modal').getBoundingClientRect();
                return JSON.stringify({ left: r.left, right: r.right, top: r.top, bottom: r.bottom, iw: window.innerWidth, ih: window.innerHeight });
            })()"""))
            ok_sm = small_m["left"] >= 0 and small_m["right"] <= small_m["iw"] and small_m["bottom"] <= small_m["ih"]
            print("modal fit 980x700:", ok_sm, small_m)
            if not ok_sm:
                failures.append(f"modal overflow 980: {small_m}")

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
    print("ALL CUSTOM EDITOR / LOGO / PROMO CHECKS PASSED")


if __name__ == "__main__":
    main()
