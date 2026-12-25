"""v0.8 综合验证：36 独立版本分组（含 VS Code 插件、VS 2022 插件、原生 CLI 与新增桌面版）、
四按钮三态矩阵、VS 实例下拉兼容性禁用、宿主未就绪禁用、纯账号插件安全跳过、单版本安装/更新/卸载、
第三方站点 20 模板、手动 Key 自定义地址、双主题对比度与响应式无溢出。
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
from verify_style import Page, contrast, EDGE  # noqa: E402

ROOT = pathlib.Path(__file__).resolve().parent.parent
DEV = ROOT / "dev"
PORT = 9241


def shot(p, name, full=False):
    params = {"format": "png"}
    if full:
        h = p.ev("Math.min(Math.ceil(document.documentElement.scrollHeight), 4200)")
        p.cmd("Emulation.setDeviceMetricsOverride", {"width": 1180, "height": h, "deviceScaleFactor": 1, "mobile": False})
        time.sleep(0.2)
        params["captureBeyondViewport"] = True
    data = p.cmd("Page.captureScreenshot", params)["data"]
    (DEV / name).write_bytes(base64.b64decode(data))
    if full:
        p.cmd("Emulation.setDeviceMetricsOverride", {"width": 1180, "height": 820, "deviceScaleFactor": 1, "mobile": False})


def evj(p, expr):
    r = p.cmd("Runtime.evaluate", {"expression": expr, "returnByValue": True, "awaitPromise": True})
    if "exceptionDetails" in r:
        raise RuntimeError(f"JS exception in {expr[:120]}: {r['exceptionDetails']}")
    return r.get("result", {}).get("value")


def navigate(p, name, theme="dark"):
    url = f"file:///{(DEV / name).as_posix()}?theme={theme}"
    p.cmd("Page.navigate", {"url": url})
    time.sleep(2.2)
    p.ev("document.querySelectorAll('*').forEach(e => { e.style.animation = 'none'; })")
    time.sleep(0.15)


CONTRAST_JS = r"""(function(sels){
    function parse(c){ const m=c.match(/[\d.]+/g); if(!m) return [0,0,0,1]; return [+m[0],+m[1],+m[2], m.length>3?+m[3]:1]; }
    function info(s){
        const e=document.querySelector(s); if(!e || e.offsetParent === null) return null;
        const cs=getComputedStyle(e);
        const layers=[]; let n=e;
        while(n){ const b=getComputedStyle(n).backgroundColor; if(b && b!=='transparent') layers.push(parse(b)); n=n.parentElement; }
        let bg=[255,255,255];
        for(let i=layers.length-1;i>=0;i--){ const [r,g,b,a]=layers[i]; bg=[r*a+bg[0]*(1-a), g*a+bg[1]*(1-a), b*a+bg[2]*(1-a)]; }
        return {fg: cs.color, bg: 'rgb(' + bg.map(Math.round).join(', ') + ')'};
    }
    const out={}; for(const [k,s] of Object.entries(sels)) out[k]=info(s);
    return out;
})"""


def check_contrast(p, label, sels, failures):
    res = evj(p, f"{CONTRAST_JS}({json.dumps(sels, ensure_ascii=False)})") or {}
    for k, v in res.items():
        if not v:
            failures.append(f"contrast[{label}] missing element {k}: {sels.get(k)}")
            continue
        c = contrast(v["fg"], v["bg"])
        print(f"contrast[{label}] {k}: {c}:1")
        if c < 4.5:
            failures.append(f"contrast {label} {k} = {c}")


def main():
    failures = []

    def ok(cond, msg):
        if not cond:
            failures.append(msg)
            print("FAIL:", msg)

    with tempfile.TemporaryDirectory(prefix="edge-v07-") as prof:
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

            # ============ 1) 分组、筛选、全选与四按钮矩阵 ============
            navigate(p, "preview-targets.html", "dark")
            g = evj(p, """(function(){
                const groups = Array.from(document.querySelectorAll('#targets .t-group')).map(el => ({
                    key: el.dataset.group, cards: el.querySelectorAll('.target').length,
                    title: el.querySelector('.t-group-title').textContent
                }));
                const vis = () => Array.from(document.querySelectorAll('#targets .target')).filter(e => !e.offsetParent && false || !e.hidden).filter(e => {
                    let n = e; while(n && n.id !== 'targets'){ if(n.hidden) return false; n = n.parentElement; } return true;
                }).length;
                const sel = document.getElementById('targetGroupFilter');
                sel.value = 'alibaba'; sel.dispatchEvent(new Event('change'));
                const aliVis = vis(), aliGroupsVisible = Array.from(document.querySelectorAll('#targets .t-group')).filter(e => !e.hidden).length;
                document.querySelector('.t-group[data-group="alibaba"] .g-sel-none').click();
                const noneCount = selected.size;
                document.querySelector('.t-group[data-group="alibaba"] .g-sel-all').click();
                const aliSelected = ['qoder','qoder_cn','qoder_desktop','qoder_cn_desktop'].every(id => selected.has(id));
                sel.value = 'all'; sel.dispatchEvent(new Event('change'));
                const search = document.getElementById('targetSearch');
                search.value = 'qoder'; search.dispatchEvent(new Event('input'));
                const qoderVis = vis();
                search.value = ''; search.dispatchEvent(new Event('input'));
                const pairKeys = new Set(targets.map(t => t.app_id + '/' + t.edition_id));
                return {
                    count: targets.length, groupCount: groups.length, lastGroup: groups[groups.length-1].key,
                    sumCards: groups.reduce((s,x) => s + x.cards, 0), optionCount: sel.options.length,
                    aliVis, aliGroupsVisible, noneCount, aliSelected, qoderVis, pairKeys: pairKeys.size,
                    qoderBadges: ['qoder','qoder_cn','qoder_desktop'].map(id => (document.querySelector(`#targets .target[data-id="${id}"] .surf`)||{}).textContent || '')
                };
            })()""")
            print("groups:", g)
            ok(g["count"] == 36 and g["sumCards"] == 36 and g["pairKeys"] == 36, f"36 unique cards: {g}")
            ok(g["groupCount"] == 12 and g["lastGroup"] == "opensource" and g["optionCount"] == 13, f"group ordering/select: {g}")
            ok(g["aliVis"] == 4 and g["aliGroupsVisible"] == 1 and g["aliSelected"], f"group filter/select-all: {g}")
            ok(g["qoderVis"] == 4 and "国际" in g["qoderBadges"][0] and "国内" in g["qoderBadges"][1], f"qoder badges/search: {g}")

            m = evj(p, """(function(){
                function st(id){
                    const c = document.querySelector(`#targets .target[data-id="${id}"]`);
                    const q = s => { const b = c.querySelector(s); return b ? {h: b.hidden, d: b.disabled} : null; };
                    return { i: q('.t-install'), u: q('.t-update'), un: q('.t-uninstall'), p: q('.t-open-path'), v: q('.t-view-task'), bar: !!c.querySelector('.t-card-progress') };
                }
                const unInst = st('codex_desktop'), inst = st('codex');
                // 运行中 · 未安装（模拟 codex desktop 安装中）
                window.__mockPushRunning('codex', 'desktop', 'install');
                toolTasks = window.__mockTasks.slice(); renderTargets();
                const runUn = st('codex_desktop'), otherCard = st('codex');
                window.__mockTasks.length = 0; toolTasks = [];
                // 运行中 · 已安装（模拟 codex cli 更新中）
                window.__mockPushRunning('codex', 'cli', 'update');
                toolTasks = window.__mockTasks.slice(); renderTargets();
                const runInst = st('codex');
                window.__mockTasks.length = 0; toolTasks = []; renderTargets();
                return { unInst, inst, runUn, runInst, otherCard };
            })()""")
            print("button matrix:", m)
            u = m["unInst"]
            ok(u["i"] and not u["i"]["h"] and not u["i"]["d"] and u["u"]["h"] and u["un"]["h"] is False and u["un"]["d"] and u["p"]["d"] and not u["v"], "uninstalled button matrix wrong")
            i0 = m["inst"]
            ok(i0["i"]["h"] and not i0["u"]["h"] and not i0["u"]["d"] and not i0["un"]["d"] and not i0["p"]["d"], "installed button matrix wrong")
            ru = m["runUn"]
            ok(not ru["i"]["h"] and ru["i"]["d"] and ru["u"]["h"] and ru["un"]["d"] and ru["p"]["d"] and ru["v"] and ru["bar"], "running+uninstalled matrix wrong")
            ok(m["otherCard"]["u"] and not m["otherCard"]["u"]["h"] and not m["otherCard"]["u"]["d"], "codex desktop task leaked onto codex cli card")
            ri = m["runInst"]
            ok(ri["i"]["h"] and not ri["u"]["h"] and ri["u"]["d"] and ri["un"]["d"] and ri["p"]["d"] and ri["v"] and ri["bar"], "running+installed matrix wrong")

            # 组筛选与卡片状态截图（先恢复干净状态）
            p.ev("document.getElementById('targetSearch').value=''; document.getElementById('targetSearch').dispatchEvent(new Event('input'));")
            time.sleep(0.2)
            shot(p, "shot-toolmgr-v07-targets-dark.png")

            # ============ 1b) v0.8 十张特殊版本卡片专项验证 ============
            v08_meta = evj(p, """(function(){
                const expected = {
                    codebuddy_vscode: ['tencent', 'plugin', 'codebuddy', 'vscode_ext'],
                    codebuddy_vs: ['tencent', 'plugin', 'codebuddy', 'vs_ext'],
                    codebuddy_native: ['tencent', 'cli', 'codebuddy', 'cli_native'],
                    claude_code_vscode: ['anthropic', 'plugin', 'claude_code', 'vscode_ext'],
                    codex_vscode: ['openai', 'plugin', 'codex', 'vscode_ext'],
                    gemini_cli_vscode: ['google', 'plugin', 'gemini_cli', 'vscode_ext'],
                    kimi_vscode: ['moonshot', 'plugin', 'kimi', 'vscode_ext'],
                    opencode_vscode: ['opensource', 'plugin', 'opencode', 'vscode_ext'],
                    opencode_desktop: ['opensource', 'desktop', 'opencode', 'desktop'],
                    qoder_cn_desktop: ['alibaba', 'desktop', 'qoder', 'desktop_cn']
                };
                const mismatches = [];
                for (const [id, exp] of Object.entries(expected)) {
                    const t = targets.find(x => x.id === id);
                    if (!t) { mismatches.push(id + ' missing'); continue; }
                    const got = [t.group, t.kind, t.app_id, t.edition_id];
                    if (JSON.stringify(got) !== JSON.stringify(exp)) mismatches.push(id + ' got ' + JSON.stringify(got));
                }
                const gcounts = {};
                for (const t of targets) gcounts[t.group] = (gcounts[t.group] || 0) + 1;
                // 搜索 VS Code 应命中 6 张插件卡
                const search = document.getElementById('targetSearch');
                search.value = 'VS Code'; search.dispatchEvent(new Event('input'));
                const visCards = Array.from(document.querySelectorAll('#targets .target')).filter(e => {
                    let n = e; while(n && n.id !== 'targets'){ if(n.hidden) return false; n = n.parentElement; } return true;
                }).length;
                search.value = ''; search.dispatchEvent(new Event('input'));
                return { mismatches, gcounts, visCards };
            })()""")
            print("v08 card meta:", v08_meta)
            ok(not v08_meta["mismatches"], f"v08 card meta mismatches: {v08_meta['mismatches']}")
            ok(v08_meta["gcounts"] == {"anthropic": 3, "openai": 3, "google": 4, "moonshot": 3, "tencent": 6, "alibaba": 4, "deepseek": 1, "minimax": 1, "zai": 1, "xai": 1, "github": 1, "opensource": 8}, f"group counts: {v08_meta['gcounts']}")
            ok(v08_meta["visCards"] == 6, f"VS Code search should match 6 plugin cards: {v08_meta['visCards']}")

            v08_vs_card = evj(p, """(function(){
                function st(id){
                    const c = document.querySelector(`#targets .target[data-id="${id}"]`);
                    const q = s => { const b = c.querySelector(s); return b ? {h: b.hidden, d: b.disabled} : null; };
                    return { i: q('.t-install'), u: q('.t-update'), un: q('.t-uninstall'), p: q('.t-open-path'), v: q('.t-view-task') };
                }
                window.__mockSetCardInstalled('codebuddy_vs', false);
                renderTargets();
                const un0 = st('codebuddy_vs');
                window.__mockSetCardInstalled('codebuddy_vs', true);
                renderTargets();
                const inst = st('codebuddy_vs');
                window.__mockSetCardInstalled('codebuddy_vs', false);
                renderTargets();
                window.__mockPushRunning('codebuddy', 'vs_ext', 'install');
                toolTasks = window.__mockTasks.slice(); renderTargets();
                const runUn = st('codebuddy_vs');
                window.__mockTasks.length = 0; toolTasks = [];
                window.__mockSetCardInstalled('codebuddy_vs', true);
                renderTargets();
                window.__mockPushRunning('codebuddy', 'vs_ext', 'update');
                toolTasks = window.__mockTasks.slice(); renderTargets();
                const run = st('codebuddy_vs'), sibling = st('codebuddy_vscode'), npmCard = st('codebuddy');
                window.__mockTasks.length = 0; toolTasks = []; renderTargets();
                // 批量勾选跳过 codebuddy_vs（即便它已安装）
                selected.clear();
                document.getElementById('selectInstalled').click();
                const inSelectInstalled = selected.has('codebuddy_vs');
                document.querySelector('.t-group[data-group="tencent"] .g-sel-all').click();
                const inGroupAll = selected.has('codebuddy_vs'), groupOther = selected.has('codebuddy_vscode');
                selected.clear();
                // 手动点卡可勾选但弹出提示
                document.querySelector('#targets .target[data-id="codebuddy_vs"]').click();
                const manualOn = selected.has('codebuddy_vs');
                document.querySelector('#targets .target[data-id="codebuddy_vs"]').click();
                const manualOff = selected.has('codebuddy_vs');
                // 铅笔按钮不打开编辑器
                document.querySelector('#targets .target[data-id="codebuddy_vs"] .t-edit').click();
                const editorOpened = !document.getElementById('overlay').hidden;
                window.__mockSetCardInstalled('codebuddy_vs', false);
                selected.clear(); renderTargets();
                return { un0, inst, runUn, run, sibling, npmCard, inSelectInstalled, inGroupAll, groupOther, manualOn, manualOff, editorOpened };
            })()""")
            print("v08 codebuddy_vs matrix & selection:", v08_vs_card)
            u0 = v08_vs_card["un0"]
            ok(not u0["i"]["h"] and not u0["i"]["d"] and u0["u"]["h"] and not u0["un"]["h"] and u0["un"]["d"] and u0["p"]["d"], "codebuddy_vs uninstalled matrix")
            ins = v08_vs_card["inst"]
            ok(ins["i"]["h"] and not ins["u"]["h"] and not ins["u"]["d"] and not ins["un"]["h"] and not ins["un"]["d"] and not ins["p"]["h"] and not ins["p"]["d"], "codebuddy_vs installed matrix")
            runun = v08_vs_card["runUn"]
            ok(not runun["i"]["h"] and runun["i"]["d"] and runun["u"]["h"] and runun["un"]["d"] and runun["p"]["d"], "codebuddy_vs running-uninstalled matrix")
            rn = v08_vs_card["run"]
            ok(rn["i"]["h"] and not rn["u"]["h"] and rn["u"]["d"] and rn["un"]["d"] and rn["p"]["d"] and rn["v"], "codebuddy_vs running-installed matrix")
            ok(not v08_vs_card["sibling"]["u"]["d"] and not v08_vs_card["npmCard"]["i"]["d"], "codebuddy_vs task leaked to sibling cards")
            ok(not v08_vs_card["inSelectInstalled"] and not v08_vs_card["inGroupAll"] and v08_vs_card["groupOther"], "batch selection did not skip codebuddy_vs")
            ok(v08_vs_card["manualOn"] and not v08_vs_card["manualOff"] and not v08_vs_card["editorOpened"], "manual toggle / editor guard for codebuddy_vs failed")

            # VS 插件安装弹窗：无自定义目录、实例下拉 18.x 禁用、默认选中 17.x、截图与真实启动传参
            vs_modal = evj(p, """(async function(){
                await openInstallModal('codebuddy_vs', 'install');
                const sel = document.getElementById('imVsInstance');
                const opts = sel ? Array.from(sel.options).map(o => ({ v: o.value, dis: o.disabled, sel: o.selected })) : [];
                return {
                    dirInput: !!document.getElementById('imDirInput'), browse: !!document.getElementById('imBrowseBtn'),
                    mirror: !!document.getElementById('imMirror'), sysDir: (document.querySelector('.im-sys-dir')||{}).textContent || '',
                    kindPill: (document.querySelector('.im-kind')||{}).textContent || '', opts,
                    selectedOpt: sel ? sel.value : '', note: (document.getElementById('imVsNote')||{}).textContent || '',
                    startDisabled: (document.getElementById('imStartBtn')||{disabled:true}).disabled
                };
            })()""")
            print("codebuddy_vs modal:", vs_modal)
            ok(not vs_modal["dirInput"] and not vs_modal["browse"] and not vs_modal["mirror"] and "扩展目录" in vs_modal["sysDir"] and vs_modal["kindPill"] == "编辑器插件", f"codebuddy_vs install location UI: {vs_modal}")
            ok(len(vs_modal["opts"]) == 2 and not vs_modal["opts"][0]["dis"] and vs_modal["opts"][1]["dis"] and vs_modal["selectedOpt"] == "2717fc54" and not vs_modal["startDisabled"], f"VS instance dropdown wrong: {vs_modal['opts']} sel={vs_modal['selectedOpt']}")
            shot(p, "shot-toolmgr-v08-vs-plugin-modal-dark.png")
            p.ev("document.documentElement.setAttribute('data-theme','light')")
            time.sleep(0.25)
            shot(p, "shot-toolmgr-v08-vs-plugin-modal-light.png")
            p.ev("document.documentElement.setAttribute('data-theme','dark')")
            time.sleep(0.2)
            p.ev("document.getElementById('imStartBtn').click()")
            time.sleep(0.5)
            vs_started = evj(p, "({ instId: (window.__lastStartArgs||{}).instanceId, prog: !!document.getElementById('imProgress') })")
            ok(vs_started["instId"] == "2717fc54" and vs_started["prog"], f"codebuddy_vs start payload: {vs_started}")
            time.sleep(5.8)
            vs_done = evj(p, """(function(){
                return {
                    status: (document.getElementById('imProgStatus')||{}).textContent || '',
                    body: (document.getElementById('modalBody')||{}).textContent || '',
                    importBtn: !!document.getElementById('imImportNowBtn'),
                    selHas: selected.has('codebuddy_vs')
                };
            })()""")
            print("codebuddy_vs install done:", vs_done)
            ok("安装成功" in vs_done["status"] and "CodeBuddy" in vs_done["body"] and not vs_done["importBtn"] and not vs_done["selHas"], f"codebuddy_vs done state wrong: {vs_done}")
            p.ev("closeModal(); window.__mockTasks.length = 0; toolTasks = []; renderTargets();")
            time.sleep(0.2)

            # 宿主未就绪时开始按钮禁用（VS 只有 18.x / 未装 VS Code）
            host_block = evj(p, """(async function(){
                window.__mockVsHostReady = false;
                await openInstallModal('codebuddy_vs', 'install');
                const vsBtnDis = document.getElementById('imStartBtn').disabled, vsErr = !!document.getElementById('imHostNotReady');
                closeModal();
                window.__mockVsHostReady = true;
                window.__mockCodeHostReady = false;
                await openInstallModal('codebuddy_vscode', 'install');
                const vcBtnDis = document.getElementById('imStartBtn').disabled, vcInfo = document.getElementById('modalBody').textContent;
                closeModal();
                window.__mockCodeHostReady = true;
                await openInstallModal('codebuddy_vscode', 'install');
                const vcNormal = {
                    dirInput: !!document.getElementById('imDirInput'), btnDis: document.getElementById('imStartBtn').disabled,
                    vsSel: !!document.getElementById('imVsInstance'), plugCls: (document.querySelector('.im-kind')||{}).className || ''
                };
                closeModal();
                return { vsBtnDis, vsErr, vcBtnDis, vcHasMsg: vcInfo.includes('code.cmd'), vcNormal };
            })()""")
            print("host readiness gates:", host_block)
            ok(host_block["vsBtnDis"] and host_block["vsErr"] and host_block["vcBtnDis"] and host_block["vcHasMsg"], f"host not ready gate failed: {host_block}")
            ok(not host_block["vcNormal"]["dirInput"] and not host_block["vcNormal"]["btnDis"] and not host_block["vcNormal"]["vsSel"] and "plug" in host_block["vcNormal"]["plugCls"], f"codebuddy_vscode modal: {host_block['vcNormal']}")

            # 纯账号插件导入预览：files 为空且给出能力差异警告，不崩溃
            prev_keyless = evj(p, """(async function(){
                const kEl = document.getElementById('key');
                kEl.value = 'sk-evanone-demo-key-00009f2c'; kEl.dispatchEvent(new Event('input', {bubbles: true}));
                await new Promise(r => setTimeout(r, 150));
                selected = new Set(['codebuddy_vs']);
                renderTargets();
                document.getElementById('previewBtn').click();
                await new Promise(r => setTimeout(r, 500));
                const open = !document.getElementById('overlay').hidden;
                const txt = document.getElementById('modalBody').textContent || '';
                const hasWarn = txt.includes('官方账号登录') || txt.includes('能力差异');
                const sub = document.getElementById('modalSub').textContent || '';
                closeModal();
                selected.clear(); renderTargets();
                return { open, hasWarn, sub, txt: txt.slice(0, 200) };
            })()""")
            print("codebuddy_vs preview:", prev_keyless)
            ok(prev_keyless["open"] and prev_keyless["hasWarn"] and "0 处" in prev_keyless["sub"], f"codebuddy_vs preview mismatch: {prev_keyless}")

            # 打开本地路径 + 不改动勾选
            op = evj(p, """(async function(){
                const before = selected.has('codex');
                document.querySelector('#targets .target[data-id="codex"] .t-open-path').click();
                await new Promise(r => setTimeout(r, 250));
                return { before, after: selected.has('codex'), opened: (window.__openedPaths || []).slice(-1)[0] || null };
            })()""")
            ok(op["opened"] and op["opened"]["targetId"] == "codex" and op["before"] == op["after"], f"open local path failed: {op}")

            # ============ 2) 单版本安装/更新弹窗（CLI 与 MSIX Desktop 分开） ============
            inst_msix = evj(p, """(async function(){
                await openInstallModal('codex_desktop', 'install');
                return {
                    rows: document.querySelectorAll('.im-ed-row').length,
                    eid: (document.querySelector('.im-ed-row')||{}).dataset && document.querySelector('.im-ed-row').dataset.eid,
                    dirInput: !!document.getElementById('imDirInput'), sysDir: !!document.querySelector('.im-sys-dir'),
                    btn: (document.getElementById('imStartBtn')||{}).textContent || '',
                    title: document.getElementById('modalTitle').textContent
                };
            })()""")
            print("codex_desktop modal:", inst_msix)
            ok(inst_msix["rows"] == 1 and inst_msix["eid"] == "desktop" and not inst_msix["dirInput"] and inst_msix["sysDir"] and "安装最新版" in inst_msix["btn"], f"codex_desktop single modal: {inst_msix}")
            shot(p, "shot-toolmgr-install-dark.png")
            p.ev("closeModal()")
            time.sleep(0.2)

            # Qoder 三版本各自单版本弹窗与路径隔离
            q_res = evj(p, """(async function(){
                const out = {};
                for (const [id, eid] of [['qoder','cli'],['qoder_cn','cli_cn'],['qoder_desktop','desktop']]) {
                    await openInstallModal(id);
                    out[id] = { rows: document.querySelectorAll('.im-ed-row').length, eid: (document.querySelector('.im-ed-row')||{dataset:{}}).dataset.eid };
                    closeModal();
                    await new Promise(r => setTimeout(r, 80));
                }
                const paths = targets.filter(t => t.app_id === 'qoder').map(t => t.id + ':' + t.path_hint);
                return { out, paths };
            })()""")
            print("qoder separate modals:", q_res)
            ok(all(v["rows"] == 1 and v["eid"] == exp for (k, v), exp in zip(q_res["out"].items(), ["cli", "cli_cn", "desktop"])), f"qoder modals: {q_res}")
            ok(any(".qoder-cn/settings.json" in x for x in q_res["paths"]), f"qoder cn path: {q_res}")

            # Codex CLI 更新：自定义目录、浏览、镜像开关、进度、不串扰桌面版
            cli_start = evj(p, """(async function(){
                await openInstallModal('codex', 'update');
                document.getElementById('imMirror').click();
                document.getElementById('imBrowseBtn').click();
                await new Promise(r => setTimeout(r, 200));
                const dirAfterBrowse = document.getElementById('imDirInput').value;
                const input = document.getElementById('imDirInput');
                input.value = 'D:\\\\My AI\\\\Codex CLI';
                input.dispatchEvent(new Event('input', {bubbles: true}));
                return {
                    rows: document.querySelectorAll('.im-ed-row').length,
                    mirror: installModalState.mirror, dirAfterBrowse, btn: document.getElementById('imStartBtn').textContent
                };
            })()""")
            print("codex cli update form:", cli_start)
            ok(cli_start["rows"] == 1 and cli_start["mirror"] and cli_start["dirAfterBrowse"] and "更新" in cli_start["btn"], f"codex cli form: {cli_start}")
            p.ev("document.documentElement.setAttribute('data-theme','light'); document.documentElement.setAttribute('data-theme','light')")
            time.sleep(0.2)
            shot(p, "shot-toolmgr-install-light.png")
            p.ev("document.documentElement.setAttribute('data-theme','dark')")
            evj(p, "(function(){ document.getElementById('imStartBtn').click(); return true; })()")
            time.sleep(0.6)
            during = evj(p, """(function(){
                const desk = document.querySelector('#targets .target[data-id="codex_desktop"]');
                return {
                    prog: !!document.getElementById('imProgress'),
                    deskView: desk && !!desk.querySelector('.t-view-task'),
                    deskInstallEnabled: desk && !desk.querySelector('.t-install').hidden && !desk.querySelector('.t-install').disabled
                };
            })()""")
            ok(during["prog"] and not during["deskView"] and during["deskInstallEnabled"], f"task leaked to codex_desktop during run: {during}")
            time.sleep(6.0)
            done = evj(p, """(function(){
                const card = document.querySelector('#targets .target[data-id="codex"]');
                return {
                    status: (document.getElementById('imProgStatus')||{}).textContent || '',
                    importBtn: !!document.getElementById('imImportNowBtn'),
                    selected: selected.has('codex'), deskInst: targets.find(t=>t.id==='codex_desktop').installed,
                    cardViewTask: !!card.querySelector('.t-view-task'), cardUpdateDisabled: card.querySelector('.t-update').disabled
                };
            })()""")
            print("install done:", done)
            ok("安装成功" in done["status"] and done["importBtn"] and done["selected"] and not done["deskInst"] and not done["cardViewTask"] and not done["cardUpdateDisabled"], f"install done state: {done}")
            p.ev("closeModal()")

            # ============ 3) 卸载确认、执行、失败重试 ============
            evj(p, """(function(){
                if (!selected.has('qoder')) selected.add('qoder');
                renderTargets();
                document.querySelector('#targets .target[data-id="qoder"] .t-uninstall').click();
                return true;
            })()""")
            time.sleep(0.3)
            un_box = evj(p, """(function(){
                return {
                    open: !document.getElementById('overlay').hidden,
                    title: document.getElementById('modalTitle').textContent,
                    bodyHasKeep: document.getElementById('modalBody').textContent.includes('不会删除配置文件'),
                    selKept: selected.has('qoder')
                };
            })()""")
            ok(un_box["open"] and un_box["bodyHasKeep"] and un_box["selKept"], f"uninstall confirm modal: {un_box}")
            shot(p, "shot-toolmgr-v07-uninstall-confirm.png")
            p.ev("document.querySelector('#modalFoot .btn.danger').click()")
            time.sleep(6.0)
            un_done = evj(p, """(function(){
                const c = document.querySelector('#targets .target[data-id="qoder"]');
                return {
                    status: (document.getElementById('imProgStatus')||{}).textContent || '',
                    doneBtn: !!document.getElementById('imDoneBtn'), importBtn: !!document.getElementById('imImportNowBtn'),
                    cardInst: targets.find(t => t.id === 'qoder').installed, selHas: selected.has('qoder'),
                    installEnabled: !c.querySelector('.t-install').hidden && !c.querySelector('.t-install').disabled
                };
            })()""")
            print("uninstall done:", un_done)
            ok("卸载完成" in un_done["status"] and un_done["doneBtn"] and not un_done["importBtn"] and un_done["cardInst"] is False and not un_done["selHas"] and un_done["installEnabled"], f"uninstall completion: {un_done}")
            p.ev("closeModal()")

            # 卸载失败 -> 重试成功
            evj(p, """(function(){
                window.__mockFailNext = true;
                openUninstallModal('gemini_cli');
                document.querySelector('#modalFoot .btn.danger').click();
                return true;
            })()""")
            time.sleep(6.0)
            un_err = evj(p, "({ retry: !!document.getElementById('imRetryUnBtn'), stillInst: targets.find(t=>t.id==='gemini_cli').installed })")
            ok(un_err["retry"] and un_err["stillInst"], f"uninstall error retry button missing: {un_err}")
            p.ev("document.getElementById('imRetryUnBtn').click()")
            time.sleep(6.0)
            un_ret = evj(p, "({ done: (document.getElementById('imProgStatus')||{}).textContent || '', inst: targets.find(t=>t.id==='gemini_cli').installed })")
            ok("卸载完成" in un_ret["done"] and not un_ret["inst"], f"uninstall retry failed: {un_ret}")
            p.ev("closeModal()")

            # ============ 4) 第三方站点模板与手动 Key 自定义地址 ============
            navigate(p, "preview-thirdparty.html", "dark")
            tp = evj(p, """(async function(){
                const visCards = () => Array.from(document.querySelectorAll('#tpPresetGrid .tp-card')).filter(c => !c.hidden).length;
                const cats = document.querySelectorAll('.tp-cat-btn');
                document.querySelector('.tp-cat-btn[data-tpcat="cn_official"]').click();
                const cnVis = visCards();
                document.querySelector('.tp-cat-btn[data-tpcat="all"]').click();
                const allVis = visCards();
                document.querySelector('.tp-card[data-pid="deepseek"]').click();
                await new Promise(r => setTimeout(r, 100));
                const afterDeep = {
                    mode: mode, thirdShown: !document.getElementById('thirdPane').hidden,
                    manualHidden: document.getElementById('manualPane').hidden, acctHidden: document.getElementById('accountPane').hidden,
                    cards: allVis, cats: cats.length, cnVis,
                    tpOpenai: document.getElementById('tpBaseOpenai').value, advOpenai: document.getElementById('baseOpenai').value,
                    mOpenai: document.getElementById('mBaseOpenai').value,
                    preset: settings.thirdparty_preset, selTitle: document.getElementById('tpSelectedTitle').textContent
                };
                const kEl = document.getElementById('tpKey');
                kEl.value = 'sk-deepseek-test-key-123456'; kEl.dispatchEvent(new Event('input', {bubbles: true}));
                document.getElementById('toggleTpKey').click();
                const typeShown = kEl.type;
                document.getElementById('toggleTpKey').click();
                const typeHidden = kEl.type;
                document.getElementById('tpFetchModelsBtn').click();
                await new Promise(r => setTimeout(r, 800));
                const fetchLast = (window.__fetchCalls || []).slice(-1)[0] || null;
                const modelsAfterFetch = settings.models.slice();
                // Groq wire_api=chat 与下拉同步
                document.querySelector('.tp-card[data-pid="groq"]').click();
                const groqWire = [document.getElementById('tpWireApi').value, document.getElementById('codexWireApi').value, settings.codex_wire_api];
                document.getElementById('tpWireApi').value = 'responses'; document.getElementById('tpWireApi').dispatchEvent(new Event('change'));
                const wireSynced = document.getElementById('codexWireApi').value;
                // Gemini 原生模型拉取配置
                document.querySelector('.tp-card[data-pid="google-gemini"]').click();
                const gem = { fmt: settings.api_format, murl: settings.models_url, tpMurl: document.getElementById('tpModelsUrl').value };
                document.getElementById('tpOpenSiteBtn').click();
                const lastUrl = (window.__openedUrls || []).slice(-1)[0];
                // 记住 Key 双勾选同步
                document.getElementById('tpRememberKey').checked = true; document.getElementById('tpRememberKey').dispatchEvent(new Event('change'));
                const remSync = document.getElementById('rememberKey').checked && collectSettings().thirdparty_key.length > 0;
                return Object.assign(afterDeep, { typeShown, typeHidden, effKey: effectiveKey(), fetchLast, modelsAfterFetch, groqWire, wireSynced, gem, lastUrl, remSync });
            })()""")
            print("thirdparty:", tp)
            ok(tp["mode"] == "thirdparty" and tp["thirdShown"] and tp["manualHidden"] and tp["acctHidden"], "thirdparty pane visibility wrong")
            ok(tp["cards"] == 20 and tp["cats"] == 5 and tp["cnVis"] == 9, f"preset library counts: {tp}")
            ok(tp["tpOpenai"] == "https://api.deepseek.com/v1" and tp["advOpenai"] == tp["tpOpenai"] and tp["mOpenai"] == tp["tpOpenai"] and tp["preset"] == "deepseek", f"preset fill: {tp}")
            ok(tp["typeShown"] == "text" and tp["typeHidden"] == "password" and tp["effKey"] == "sk-deepseek-test-key-123456", "tp key effective/show-hide wrong")
            ok(tp["fetchLast"] and tp["fetchLast"]["key"] == "sk-deepseek-test-key-123456" and "deepseek" in (tp["modelsAfterFetch"][0] or ""), f"tp model fetch: {tp.get('fetchLast')}")
            ok(tp["groqWire"] == ["chat", "chat", "chat"] and tp["wireSynced"] == "responses", f"wire_api sync: {tp['groqWire']}")
            ok(tp["gem"]["fmt"] == "gemini" and "/v1beta/models" in tp["gem"]["murl"] and tp["gem"]["tpMurl"] == tp["gem"]["murl"], f"gemini api_format: {tp['gem']}")
            ok(tp["lastUrl"] == "https://aistudio.google.com/apikey" and tp["remSync"], f"open site / remember key: {tp['lastUrl']}")

            # 截图（DeepSeek 选中态）双主题
            p.ev("applyProviderPreset('deepseek', true); setMode('thirdparty', true);")
            time.sleep(0.3)
            shot(p, "shot-thirdparty-dark.png", full=True)
            check_contrast(p, "thirdparty dark", {
                "catOn": ".tp-cat-btn.on", "cardName": ".tp-card.on .tp-card-name", "cardMeta": ".tp-card.on .tp-card-meta",
                "selTitle": "#tpSelectedTitle", "selSub": "#tpSelectedSub", "note": "#tpPresetNote",
                "modeOn": "#modeSwitch button.on", "lbl": ".tp-form-card label"
            }, failures)
            p.ev("document.documentElement.setAttribute('data-theme','light')")
            time.sleep(0.3)
            shot(p, "shot-thirdparty-light.png", full=True)
            check_contrast(p, "thirdparty light", {
                "catOn": ".tp-cat-btn.on", "cardName": ".tp-card.on .tp-card-name", "cardMeta": ".tp-card.on .tp-card-meta",
                "selTitle": "#tpSelectedTitle", "selSub": "#tpSelectedSub", "note": "#tpPresetNote",
                "modeOn": "#modeSwitch button.on", "lbl": ".tp-form-card label"
            }, failures)
            p.ev("document.documentElement.setAttribute('data-theme','dark')")

            # 手动粘贴 Key：自定义中转站地址、推导 Anthropic、恢复默认、预览变量
            man = evj(p, """(async function(){
                document.querySelector('#modeSwitch button[data-mode="manual"]').click();
                const mIn = document.getElementById('mBaseOpenai');
                mIn.value = 'https://relay.example.com/v1'; mIn.dispatchEvent(new Event('input', {bubbles: true}));
                const synced = document.getElementById('baseOpenai').value;
                document.getElementById('mDeriveAnthropic').click();
                const anth = document.getElementById('mBaseAnthropic').value;
                const kEl = document.getElementById('key');
                kEl.value = 'sk-relay-test-key-123456'; kEl.dispatchEvent(new Event('input', {bubbles: true}));
                selected = new Set(['claude_code', 'codex']);
                document.getElementById('previewBtn').click();
                await new Promise(r => setTimeout(r, 700));
                const txt = document.getElementById('modalBody').textContent;
                const settingsAnth = settings.base_anthropic;
                closeModal();
                document.getElementById('mResetEvanone').click();
                return {
                    manualShown: !document.getElementById('manualPane').hidden,
                    synced, anth, settingsAnth, previewHasRelay: txt.includes('relay.example.com'),
                    previewCards: txt.includes('Claude') && txt.includes('Codex'),
                    resetBack: document.getElementById('mBaseOpenai').value
                };
            })()""")
            print("manual key custom relay:", man)
            ok(man["manualShown"] and man["synced"] == "https://relay.example.com/v1" and man["anth"].startswith("https://relay.example.com") and man["settingsAnth"] == man["anth"], f"manual custom base url: {man}")
            ok(man["previewHasRelay"] and man["previewCards"], f"preview with custom relay url: {man}")
            ok(man["resetBack"] == "https://api.evanone.com/v1", f"reset evanone default: {man}")

            # ============ 5) 响应式无溢出（1180 / 980 / 640） ============
            overflow = []
            for width in (1180, 980, 640):
                p.cmd("Emulation.setDeviceMetricsOverride", {"width": width, "height": 880, "deviceScaleFactor": 1, "mobile": False})
                navigate(p, "preview-home.html", "dark")
                for view, mode_name in (("targets", None), ("connect", "thirdparty"), ("connect", "manual")):
                    res = evj(p, f"""(function(){{
                        switchView('{view}');
                        {f"setMode('{mode_name}', true);" if mode_name else ""}
                        {f"applyProviderPreset('deepseek', true);" if mode_name == 'thirdparty' else ""}
                        const ms = document.getElementById('mainScroll');
                        return {{ sw: document.documentElement.scrollWidth, iw: window.innerWidth, msS: ms.scrollWidth, msC: ms.clientWidth }};
                    }})()""")
                    time.sleep(0.1)
                    res = evj(p, "({ sw: document.documentElement.scrollWidth, iw: window.innerWidth, msS: document.getElementById('mainScroll').scrollWidth, msC: document.getElementById('mainScroll').clientWidth })")
                    good = res["sw"] <= res["iw"] and res["msS"] <= res["msC"] + 1
                    print(f"overflow[{width} {view} {mode_name}] ok={good} {res}")
                    if not good:
                        overflow.append((width, view, mode_name, res))
                # 窄屏弹窗不超出视口
                mfit = evj(p, """(async function(){
                    switchView('targets');
                    await openInstallModal('codex', 'update');
                    const r1 = document.querySelector('.modal').getBoundingClientRect();
                    closeModal();
                    return { left: r1.left, right: r1.right, iw: window.innerWidth };
                })()""")
                if mfit["left"] < -1 or mfit["right"] > mfit["iw"] + 1:
                    overflow.append(("modal", width, mfit))
            ok(not overflow, f"responsive overflow failures: {overflow}")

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
    print("ALL v0.8 TOOLMGR / SPECIAL EDITIONS / THIRDPARTY / BUTTON MATRIX CHECKS PASSED")


if __name__ == "__main__":
    main()
