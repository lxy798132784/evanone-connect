"""v0.8 综合验证：38 独立版本分组（含 VS Code 插件、VS 2022 插件、原生 CLI、Codex++ 与 DSH NEXT 桌面版）、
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
            ok(g["count"] == 44 and g["sumCards"] == 44 and g["pairKeys"] == 44, f"44 unique cards: {g}")
            ok(g["groupCount"] == 12 and g["lastGroup"] == "opensource" and g["optionCount"] == 13, f"group ordering/select: {g}")
            ok(g["aliVis"] == 6 and g["aliGroupsVisible"] == 1 and g["aliSelected"], f"group filter/select-all: {g}")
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
            ok(v08_meta["gcounts"] == {"anthropic": 3, "openai": 4, "google": 4, "moonshot": 3, "tencent": 6, "alibaba": 6, "deepseek": 3, "minimax": 1, "zai": 1, "xai": 2, "github": 1, "opensource": 10}, f"group counts: {v08_meta['gcounts']}")
            ok(v08_meta["visCards"] == 7, f"VS Code search should match 7 plugin cards: {v08_meta['visCards']}")

            # v0.8.2 新增 Codex++ 与 DSH NEXT 桌面版卡片：元数据、分组归属、共享配置提示与单版本弹窗
            v082 = evj(p, """(async function(){
                const cp = targets.find(t => t.id === 'codex_plus');
                const dd = targets.find(t => t.id === 'dsh_desktop');
                const metaOk = !!(cp && dd
                    && cp.group === 'openai' && cp.kind === 'desktop' && cp.app_id === 'codex_plus' && cp.edition_id === 'desktop' && cp.path_hint === '~/.codex/config.toml'
                    && dd.group === 'deepseek' && dd.kind === 'desktop' && dd.app_id === 'dsh' && dd.edition_id === 'desktop' && dd.path_hint.indexOf('.dsh') >= 0
                    && document.querySelector('#targets .target[data-id="codex_plus"]')
                    && document.querySelector('#targets .target[data-id="dsh_desktop"]'));
                const modals = {};
                for (const id of ['codex_plus', 'dsh_desktop']) {
                    await openInstallModal(id, 'install');
                    modals[id] = {
                        title: document.getElementById('modalTitle').textContent,
                        rows: document.querySelectorAll('.im-ed-row').length,
                        eid: (document.querySelector('.im-ed-row')||{dataset:{}}).dataset.eid,
                        dirInput: !!document.getElementById('imDirInput'),
                        mirror: (document.getElementById('imMirror') && !document.getElementById('imMirror').closest('[hidden]')) ? true : false
                    };
                    closeModal();
                    await new Promise(r => setTimeout(r, 80));
                }
                return { metaOk, modals, cliName: (targets.find(t => t.id === 'dsh')||{}).name || '' };
            })()""")
            print("v0.8.2 Codex++ / DSH desktop cards:", v082)
            ok(v082["metaOk"], f"v0.8.2 card metadata mismatch: {v082}")
            ok(v082["modals"]["codex_plus"]["rows"] == 1 and v082["modals"]["codex_plus"]["eid"] == "desktop" and v082["modals"]["codex_plus"]["dirInput"] and "Codex++" in v082["modals"]["codex_plus"]["title"], f"codex_plus modal: {v082['modals']['codex_plus']}")
            ok(v082["modals"]["dsh_desktop"]["rows"] == 1 and v082["modals"]["dsh_desktop"]["eid"] == "desktop" and v082["modals"]["dsh_desktop"]["dirInput"], f"dsh_desktop modal: {v082['modals']['dsh_desktop']}")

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

            # Grok Bot 桌面版卡（第 39 张卡，xAI 组，仅官方账号、NSIS 桌面安装/卸载/启动/版本）
            gb = evj(p, """(async function(){
                window.__mockSetCardInstalled('grok_bot', false);
                renderTargets();
                const card0 = document.querySelector('#targets .target[data-id="grok_bot"]');
                const meta = targets.find(x => x.id === 'grok_bot');
                const st0 = card0.querySelector('.t-status').textContent.trim();
                const l0 = card0.querySelector('.t-launch');
                window.__mockSetCardInstalled('grok_bot', true);
                renderTargets();
                await refreshTargetVersions(false);
                const card = document.querySelector('#targets .target[data-id="grok_bot"]');
                const st1 = card.querySelector('.t-status').textContent.trim();
                const verCur = (card.querySelector('.t-ver-cur') || {}).textContent || '';
                const verNew = (card.querySelector('.t-ver-new') || {}).textContent || '';
                const lBtn = card.querySelector('.t-launch'), rBtn = card.querySelector('.t-restart');

                // 批量勾选跳过、手动可勾选
                selected.clear();
                document.getElementById('selectInstalled').click();
                const inSelAll = selected.has('grok_bot');
                const grp = card.closest('.t-group');
                grp.querySelector('.g-sel-all').click();
                const inGrpAll = selected.has('grok_bot');
                card.click();
                const manualSel = selected.has('grok_bot');
                card.click();

                // 铅笔编辑拦截
                document.querySelector('#targets .target[data-id="grok_bot"] .t-edit').click();
                await new Promise(r => setTimeout(r, 60));
                const editOpened = !document.getElementById('overlay').hidden;

                // 导入预览安全跳过
                selected = new Set(['grok_bot']);
                renderTargets();
                document.getElementById('previewBtn').click();
                await new Promise(r => setTimeout(r, 450));
                const prevTxt = document.getElementById('modalBody').textContent;
                const prevSub = document.getElementById('modalSub').textContent;
                closeModal();
                selected.clear();

                // 安装弹窗：支持自定义目录，底部提示仅官方账号
                await openInstallModal('grok_bot', 'install');
                await new Promise(r => setTimeout(r, 120));
                const imFoot = document.getElementById('modalFoot').textContent;
                const imDirInput = !!document.getElementById('imDirInput');
                const imTitle = document.getElementById('modalTitle').textContent;
                closeModal();

                // 卸载弹窗提示云端数据不受影响
                openUninstallModal('grok_bot');
                const unTxt = document.getElementById('modalBody').textContent;
                closeModal();

                // 截图前重新装回已安装展示状态
                renderTargets();
                return { group: meta.group, kind: meta.kind, appId: meta.app_id, eid: meta.edition_id, badge: meta.badge, pathHint: meta.path_hint, st0, l0null: !l0, st1, verCur, verNew, lDis: lBtn.disabled, rDis: rBtn.disabled, inSelAll, inGrpAll, manualSel, editOpened, prevOk: prevTxt.includes('官方账号') && prevSub.includes('0 处'), imFoot, imDirInput, imTitle, unTxt };
            })()""")
            print("grok_bot card:", gb)
            ok(gb["group"] == "xai" and gb["kind"] == "desktop" and gb["appId"] == "grok_bot" and gb["eid"] == "desktop" and "仅账号" in gb["badge"], f"grok_bot metadata wrong: {gb}")
            ok(gb["st0"] == "未安装 · 仅官方账号" and gb["l0null"] and gb["st1"] == "已安装 · 登录账号使用" and not gb["lDis"] and not gb["rDis"], f"grok_bot status / launch buttons wrong: {gb}")
            ok(gb["verCur"] == "v1.12.0" and "1.15.1" in gb["verNew"], f"grok_bot version/update badge wrong: {gb}")
            ok(not gb["inSelAll"] and not gb["inGrpAll"] and gb["manualSel"] and not gb["editOpened"], f"grok_bot selection/editor guard failed: {gb}")
            ok(gb["prevOk"], f"grok_bot preview skip failed: {gb}")
            ok("仅支持官方账号登录" in gb["imFoot"] and gb["imDirInput"] and "Grok Bot" in gb["imTitle"], f"grok_bot install modal wrong: {gb}")
            ok("云端 Bot" in gb["unTxt"], f"grok_bot uninstall modal note wrong: {gb['unTxt']}")

            # v0.8.5 DSH 三卡拆分（CLI / NEXT / 原版 Desktop）与新增 Qwen Code、iFlow、Crush 卡片验证
            dsh_new = evj(p, """(async function(){
                window.__mockSetCardInstalled('dsh', false);
                window.__mockSetCardInstalled('dsh_desktop', false);
                window.__mockSetCardInstalled('dsh_next', true);
                window.__mockVerOverride = Object.assign(window.__mockVerOverride || {}, {
                  dsh_next: { local_version: '2.0.29-next', latest_version: '2.0.29-next', update_available: false }
                });
                renderTargets();
                await refreshTargetVersions(false);

                const metaOf = id => { const t = targets.find(x => x.id === id); return t ? [t.group, t.kind, t.app_id, t.edition_id] : null; };
                const cardNext = document.querySelector('#targets .target[data-id="dsh_next"]');
                const cardDesk = document.querySelector('#targets .target[data-id="dsh_desktop"]');
                const verNext = (cardNext.querySelector('.t-ver-cur') || {}).textContent || '';
                const nextSt = cardNext.querySelector('.t-status').textContent.trim();
                const deskSt = cardDesk.querySelector('.t-status').textContent.trim();

                const modals = {};
                for (const id of ['dsh_next', 'dsh_desktop', 'dsh', 'qwen_code', 'qwen_code_vscode', 'iflow', 'crush']) {
                    await openInstallModal(id, 'install');
                    const inp = document.getElementById('imDirInput');
                    modals[id] = {
                        rows: document.querySelectorAll('.im-ed-row').length,
                        eid: (document.querySelector('.im-ed-row') || { dataset: {} }).dataset.eid,
                        dir: inp ? inp.value : null
                    };
                    closeModal();
                    await new Promise(r => setTimeout(r, 50));
                }

                // 截图前展示 DeepSeek 三张独立卡片
                targetGroupFilter = 'deepseek'; targetFilter = 'all';
                const sel = document.getElementById('targetGroupFilter'); if (sel) sel.value = 'deepseek';
                document.getElementById('targetSearch').value = '';
                applyTargetFilter();
                document.querySelector('#targets .target[data-id="dsh_next"]').scrollIntoView({block:'center'});
                window.__dshTestSnapshot = { metaOf, verNext, nextSt, deskSt, modals };

                // 新增 CLI 卡片铅笔编辑不被拦截（非 keyless）
                document.querySelector('#targets .target[data-id="qwen_code"] .t-edit').click();
                await new Promise(r => setTimeout(r, 250));
                const qwenDraftFiles = !document.getElementById('overlay').hidden && (document.getElementById('modalBody').textContent || '').length > 30;
                closeModal();

                return {
                    dshNextMeta: metaOf('dsh_next'), dshDeskMeta: metaOf('dsh_desktop'), dshCliMeta: metaOf('dsh'),
                    qwenMeta: metaOf('qwen_code'), qwenVsMeta: metaOf('qwen_code_vscode'),
                    iflowMeta: metaOf('iflow'), crushMeta: metaOf('crush'),
                    verNext, nextSt, deskSt, modals, qwenDraftFiles
                };
            })()""")
            print("v0.8.5 dsh split & new clis:", dsh_new)
            ok(dsh_new["dshNextMeta"] == ["deepseek", "desktop", "dsh", "next"] and dsh_new["dshDeskMeta"] == ["deepseek", "desktop", "dsh", "desktop"] and dsh_new["dshCliMeta"] == ["deepseek", "cli", "dsh", "cli"], f"dsh 3-card meta wrong: {dsh_new}")
            ok(dsh_new["qwenMeta"] == ["alibaba", "cli", "qwen_code", "cli"] and dsh_new["qwenVsMeta"] == ["alibaba", "plugin", "qwen_code", "vscode_ext"] and dsh_new["iflowMeta"] == ["opensource", "cli", "iflow", "cli"] and dsh_new["crushMeta"] == ["opensource", "cli", "crush", "cli"], f"new cli card meta wrong: {dsh_new}")
            ok("2.0.29-next" in dsh_new["verNext"] and dsh_new["nextSt"].startswith("已安装") and dsh_new["deskSt"].startswith("未安装"), f"dsh_next/dsh_desktop detection must be isolated: {dsh_new}")
            m = dsh_new["modals"]
            ok(m["dsh_next"]["rows"] == 1 and m["dsh_next"]["eid"] == "next" and "DSH NEXT" in (m["dsh_next"]["dir"] or ""), f"dsh_next install modal wrong: {m['dsh_next']}")
            ok(m["dsh_desktop"]["rows"] == 1 and m["dsh_desktop"]["eid"] == "desktop" and "DSH NEXT" not in (m["dsh_desktop"]["dir"] or "") and "DSH Desktop" in (m["dsh_desktop"]["dir"] or ""), f"dsh_desktop install modal wrong: {m['dsh_desktop']}")
            ok(m["qwen_code"]["eid"] == "cli" and m["qwen_code_vscode"]["eid"] == "vscode_ext" and m["qwen_code_vscode"]["dir"] is None, f"qwen install modals wrong: {m}")
            ok(m["iflow"]["eid"] == "cli" and m["crush"]["eid"] == "cli", f"iflow/crush install modals wrong: {m}")
            ok(dsh_new["qwenDraftFiles"], f"qwen_code pencil editor should open draft: {dsh_new['qwenDraftFiles']}")

            time.sleep(0.2)
            shot(p, "shot-dsh-split-v085.png")
            evj(p, """(function(){
                window.__mockSetCardInstalled('dsh_next', false);
                window.__mockVerOverride = {};
                targetGroupFilter = 'all'; targetFilter = 'all';
                const sel = document.getElementById('targetGroupFilter'); if (sel) sel.value = 'all';
                applyTargetFilter(); renderTargets();
            })()""")

            # 截图：xAI 分组下的 Grok Bot 桌面版卡片
            evj(p, """(function(){
                targetGroupFilter = 'xai'; targetFilter = 'all';
                const sel = document.getElementById('targetGroupFilter'); if (sel) sel.value = 'xai';
                document.getElementById('targetSearch').value = '';
                applyTargetFilter();
                document.querySelector('#targets .target[data-id="grok_bot"]').scrollIntoView({block:'center'});
            })()""")
            time.sleep(0.2)
            shot(p, "shot-grok-bot-card-v085.png")
            evj(p, """(function(){
                targetGroupFilter = 'all';
                document.getElementById('targetGroupFilter').value = 'all';
                applyTargetFilter();
                window.__mockSetCardInstalled('grok_bot', false);
                targetVersions.delete('grok_bot');
                selected.clear();
                renderTargets();
            })()""")

            # 打开本地路径 + 不改动勾选
            op = evj(p, """(async function(){
                const before = selected.has('codex');
                document.querySelector('#targets .target[data-id="codex"] .t-open-path').click();
                await new Promise(r => setTimeout(r, 250));
                return { before, after: selected.has('codex'), opened: (window.__openedPaths || []).slice(-1)[0] || null };
            })()""")
            ok(op["opened"] and op["opened"]["targetId"] == "codex" and op["before"] == op["after"], f"open local path failed: {op}")

            # 启动 / 重启按钮矩阵、确认弹窗、CLI 新会话、错误弹窗
            lr = evj(p, """(async function(){
                const st = (id) => {
                    const c = document.querySelector(`#targets .target[data-id="${id}"]`);
                    const q = s => { const b = c.querySelector(s); return b ? {h: b.hidden, d: b.disabled} : null; };
                    return { l: q('.t-launch'), r: q('.t-restart') };
                };
                const un0 = st('codex_desktop');
                window.__mockSetCardInstalled('codex_desktop', true);
                renderTargets();
                const inst0 = st('codex_desktop');
                const cEl = document.querySelector('#targets .target[data-id="codex_desktop"]');
                const ra = cEl.querySelector('.t-run-actions'), ta = cEl.querySelector('.t-actions');
                const layoutOk = ra.scrollWidth <= ra.clientWidth + 1 && ta.scrollWidth <= ta.clientWidth + 1;
                // 运行任务中禁用
                window.__mockPushRunning('codex', 'desktop', 'update');
                toolTasks = window.__mockTasks.slice(); renderTargets();
                const run0 = st('codex_desktop');
                window.__mockTasks.length = 0; toolTasks = [];
                renderTargets();

                // 点击启动：直接调用、不弹确认、不改勾选
                selected.delete('codex_desktop');
                cEl.querySelector('.t-launch').click();
                await new Promise(r => setTimeout(r, 200));
                const launched = (window.__launchedTargets || []).slice();
                const overlayAfterLaunch = !document.getElementById('overlay').hidden;

                // 点击重启：弹确认框，取消不执行
                document.querySelector('#targets .target[data-id="codex_desktop"] .t-restart').click();
                await new Promise(r => setTimeout(r, 80));
                const modalTitle = document.getElementById('modalTitle').textContent;
                const modalOpen = !document.getElementById('overlay').hidden;
                document.querySelector('#modalFoot button.btn').click();
                await new Promise(r => setTimeout(r, 100));
                const afterCancel = (window.__restartedTargets || []).length;

                // 确认重启
                document.querySelector('#targets .target[data-id="codex_desktop"] .t-restart').click();
                await new Promise(r => setTimeout(r, 80));
                document.querySelector('#modalFoot .primary').click();
                await new Promise(r => setTimeout(r, 200));
                const restarted = (window.__restartedTargets || []).slice();

                // VS 插件与 CLI 重启文案差异
                window.__mockSetCardInstalled('codebuddy_vs', true);
                window.__mockSetCardInstalled('claude_code', true);
                renderTargets();
                openRestartConfirm(targets.find(x => x.id === 'codebuddy_vs'));
                const vsBody = document.getElementById('modalBody').textContent;
                closeModal();
                openRestartConfirm(targets.find(x => x.id === 'claude_code'));
                const cliBody = document.getElementById('modalBody').textContent;
                closeModal();

                // 启动失败走统一错误弹窗
                window.__mockFailCmds = { launch_target_app: { message: '启动程序失败 C:/no-such/app.exe：sk-abcdef1234567890abcdef1234567890', once: true } };
                document.querySelector('#targets .target[data-id="codex_desktop"] .t-launch').click();
                for (let i = 0; i < 40 && document.getElementById('errorOverlay').hidden; i++) await new Promise(r => setTimeout(r, 50));
                const errOpen = !document.getElementById('errorOverlay').hidden;
                const errTitle = document.getElementById('errModalTitle').textContent;
                const errText = document.getElementById('errModalBody').textContent;
                closeErrorModal();
                renderTargets();
                return { un0, inst0, run0, layoutOk, launched, overlayAfterLaunch, modalTitle, modalOpen, afterCancel, restarted, vsBody, cliBody, errOpen, errTitle, errText };
            })()""")
            print("launch/restart:", lr)
            ok(lr["un0"]["l"] is None and lr["un0"]["r"] is None, f"uninstalled card should not render launch/restart: {lr}")
            ok(lr["inst0"]["l"] and not lr["inst0"]["l"]["h"] and not lr["inst0"]["l"]["d"] and lr["inst0"]["r"] and not lr["inst0"]["r"]["d"], f"installed launch/restart enabled: {lr}")
            ok(lr["run0"]["l"] and lr["run0"]["l"]["d"] and lr["run0"]["r"] and lr["run0"]["r"]["d"], f"running task disables launch/restart: {lr}")
            ok(lr["layoutOk"], "launch/restart rows overflow card width")
            ok(len(lr["launched"]) == 1 and lr["launched"][0]["targetId"] == "codex_desktop" and not lr["overlayAfterLaunch"], f"direct launch failed: {lr}")
            ok(lr["modalOpen"] and "重启应用" in lr["modalTitle"] and lr["afterCancel"] == 0 and len(lr["restarted"]) == 1 and lr["restarted"][0]["targetId"] == "codex_desktop", f"restart confirm/cancel flow failed: {lr}")
            ok("devenv.exe" in lr["vsBody"] and "所有 Visual Studio" in lr["vsBody"], f"VS restart warning missing: {lr['vsBody']}")
            ok("新的终端窗口" in lr["cliBody"] and "不会强制关闭" in lr["cliBody"], f"CLI restart warning missing: {lr['cliBody']}")
            ok(lr["errOpen"] and lr["errTitle"] == "启动失败" and "sk-abcdef1234567890abcdef1234567890" not in lr["errText"] and "sk-ab" in lr["errText"], f"launch error modal failed: {lr}")

            # 截图：启动/重启按钮行与重启确认框
            evj(p, """(function(){
                targetGroupFilter = 'all'; targetFilter = 'all';
                document.getElementById('targetSearch').value = 'Codex';
                applyTargetFilter();
                document.querySelector('#targets .target[data-id="codex_desktop"] .t-restart').scrollIntoView({block:'center'});
            })()""")
            time.sleep(0.2)
            shot(p, "shot-launch-restart-dark.png")
            evj(p, "openRestartConfirm(targets.find(x => x.id === 'codex_desktop'))")
            time.sleep(0.15)
            shot(p, "shot-restart-confirm-dark.png")
            evj(p, "closeModal(); window.__mockSetCardInstalled('codex_desktop', false); window.__mockSetCardInstalled('codebuddy_vs', false); document.getElementById('targetSearch').value = ''; applyTargetFilter(); renderTargets();")

            # 已安装卡片版本号与新版本展示（参考 CC Switch：当前版本号 + 「有新版本 x.y.z」）
            vr = evj(p, """(async function(){
                window.__mockSetCardInstalled('codex_desktop', true);
                window.__mockSetCardInstalled('workbuddy', true);
                window.__mockSetCardInstalled('claude_desktop', true);
                window.__mockSetCardInstalled('codebuddy_vs', true);
                window.__mockSetCardInstalled('codebuddy_vscode', true);
                renderTargets();
                await refreshTargetVersions(false);
                const q = id => {
                    const c = document.querySelector(`#targets .target[data-id="${id}"]`);
                    const cur = c.querySelector('.t-ver-cur');
                    const nw = c.querySelector('.t-ver-new');
                    const ub = c.querySelector('.t-update');
                    return {
                        cur: cur ? cur.textContent.trim() : null,
                        nw: nw ? nw.textContent.trim() : null,
                        updBtnHasNew: ub ? ub.classList.contains('has-new') : false,
                        ubTitle: ub ? ub.title : '',
                    };
                };
                const codex = q('codex_desktop');
                const wb = q('workbuddy');
                const claude = q('claude_desktop');
                const cbVs = q('codebuddy_vs');
                const unInst = q('dsh_desktop');
                // 卡片宽度不溢出
                const cEl = document.querySelector('#targets .target[data-id="codex_desktop"]');
                const rowEl = cEl.querySelector('.t-ver-row');
                const noOverflow = rowEl.scrollWidth <= rowEl.clientWidth + 1;
                // 未安装卡不显示版本行高度
                const unCard = document.querySelector('#targets .target[data-id="dsh_desktop"]');
                const unRowH = unCard.querySelector('.t-ver-row').getBoundingClientRect().height;
                const infoText = document.getElementById('detectInfo').textContent;

                // 手动点击刷新版本按钮：强刷并提示
                await refreshTargetVersions(true);
                const forceArgs = window.__lastVersionProbeArgs;
                const btnRestored = !document.getElementById('refreshVersions').disabled && document.getElementById('refreshVersions').textContent === '刷新版本';

                // 手动刷新失败弹错误弹窗
                window.__mockFailCmds = { probe_target_versions: { message: '网络请求超时 sk-abcdef1234567890abcdef1234567890', once: true } };
                document.getElementById('refreshVersions').click();
                for (let i = 0; i < 40 && document.getElementById('errorOverlay').hidden; i++) await new Promise(r => setTimeout(r, 50));
                const errOpen = !document.getElementById('errorOverlay').hidden;
                const errTitle = document.getElementById('errModalTitle').textContent;
                const errText = document.getElementById('errModalBody').textContent;
                closeErrorModal();

                // 自动后台刷新失败静默（不弹错误弹窗）
                window.__mockFailCmds = { probe_target_versions: { message: '离线环境 latest 查询失败', once: true } };
                await refreshTargetVersions(false);
                const silentOk = document.getElementById('errorOverlay').hidden;
                // 本机版本仍保留显示
                const codexAfterSilent = q('codex_desktop');
                return { codex, wb, claude, cbVs, unInst, noOverflow, unRowH, infoText, forceArgs, btnRestored, errOpen, errTitle, errText, silentOk, codexAfterSilent };
            })()""")
            print("card versions:", vr)
            ok(vr["codex"]["cur"] == "v26.1218.5643.0" and vr["codex"]["nw"] == "有新版本 v26.1218.6710.0", f"codex version row wrong: {vr}")
            ok(vr["codex"]["updBtnHasNew"] and "26.1218.6710.0" in vr["codex"]["ubTitle"], f"codex update button highlight wrong: {vr['codex']}")
            ok(vr["wb"]["cur"] == "v5.12.2" and vr["wb"]["nw"] == "有新版本 v5.13.2", f"workbuddy version row wrong: {vr['wb']}")
            ok(vr["claude"]["cur"] == "v19.56994.1.0" and vr["claude"]["nw"] is None and not vr["claude"]["updBtnHasNew"], f"up-to-date card should show version without new badge: {vr['claude']}")
            ok(vr["cbVs"]["cur"] is None and vr["cbVs"]["nw"] is None, f"unknown local version must not show fake version or update: {vr['cbVs']}")
            ok(vr["unInst"]["cur"] is None and vr["unInst"]["nw"] is None and vr["unRowH"] == 0, f"uninstalled card must not reserve version row: {vr}")
            ok(vr["noOverflow"], "version row overflows card width")
            ok("有新版本可更新" in vr["infoText"], f"detectInfo missing update summary: {vr['infoText']}")
            ok(vr["forceArgs"] and vr["forceArgs"]["forceLatest"] is True and vr["btnRestored"], f"manual refresh button state wrong: {vr}")
            ok(vr["errOpen"] and vr["errTitle"] == "检查新版本失败" and "sk-abcdef1234567890abcdef1234567890" not in vr["errText"], f"manual refresh error modal failed: {vr}")
            ok(vr["silentOk"] and vr["codexAfterSilent"]["cur"] == "v26.1218.5643.0", f"auto refresh failure must be silent and keep local version: {vr}")

            # 无感更新完成后：版本号必须立即刷新、不被进行中的旧全量探测或慢 detect_targets 回滚，并走定向复查
            instVer = evj(p, """(async function(){
                window.__mockSetCardInstalled('workbuddy', true);
                window.__mockVerOverride = Object.assign(window.__mockVerOverride || {}, {
                  workbuddy: { local_version: '5.12.2', latest_version: '5.13.2', update_available: true }
                });
                renderTargets();
                await refreshTargetVersions(true);
                const q = id => {
                    const c = document.querySelector(`#targets .target[data-id="${id}"]`);
                    const cur = c.querySelector('.t-ver-cur');
                    const nw = c.querySelector('.t-ver-new');
                    const ub = c.querySelector('.t-update');
                    return { cur: cur ? cur.textContent.trim() : null, nw: nw ? nw.textContent.trim() : null, hasNew: ub ? ub.classList.contains('has-new') : false };
                };
                const before = q('workbuddy');

                window.__targetedVersionProbes = [];
                const snapAt = { wbLocal: '5.12.2' }; // 模拟全量探测启动时抓取的旧注册表快照
                window.__mockInvokeHook = async (cmd, args, base) => {
                    if (cmd === 'probe_target_versions' && !args.cardIds) {
                        await new Promise(r => setTimeout(r, 1200));
                        return [{ id: 'workbuddy', installed: true, local_version: snapAt.wbLocal, latest_version: '5.13.2', update_available: true, latest_checked: true }];
                    }
                    if (cmd === 'detect_targets') {
                        await new Promise(r => setTimeout(r, 800));
                        return base(cmd, args);
                    }
                    return undefined;
                };
                // 发起一个慢全量探测（更新前已启动，verProbeLoading 占用中）
                const slowFull = refreshTargetVersions(false);
                await new Promise(r => setTimeout(r, 40));
                // 模拟卡片后台任务完成回调（toast 与卡片刷新同一帧触发）
                const wbMeta = targets.find(x => x.id === 'workbuddy');
                const task = { task_id: 'tt-test-ver-immediate', app_id: wbMeta.app_id, edition_id: wbMeta.edition_id, edition_label: wbMeta.edition_label || '桌面版',
                    mode: 'update', status: 'done', version_after: '5.13.2', started_at: Date.now(), finished_at: Date.now(), logs: [] };
                const t0 = performance.now();
                handleToolTasksList([task]);
                const afterSync = q('workbuddy');
                const syncMs = Math.round(performance.now() - t0);
                await slowFull; // 旧的 1.2s 全量探测返回旧快照
                const afterStaleFull = q('workbuddy');
                await new Promise(r => setTimeout(r, 1200)); // 等慢 detect_targets 完成重绘
                const afterSlowDetect = q('workbuddy');
                const targetedDuring = window.__targetedVersionProbes.slice();
                await new Promise(r => setTimeout(r, 1700)); // 等 2.5s 延迟二次定向复核也跑完
                const finalState = q('workbuddy');

                // 清理测试状态
                window.__mockInvokeHook = null;
                cardVerTouchedAt.clear();
                cardVerExpect.clear();
                window.__mockVerOverride.workbuddy = { local_version: '5.13.2', latest_version: '5.13.2', update_available: false };
                await refreshTargetVersions(true);
                return { before, afterSync, syncMs, afterStaleFull, afterSlowDetect, targetedDuring, finalState };
            })()""")
            print("instant version after update:", instVer)
            ok(instVer["before"]["cur"] == "v5.12.2" and instVer["before"]["nw"] == "有新版本 v5.13.2", f"pre-update state wrong: {instVer}")
            ok(instVer["afterSync"]["cur"] == "v5.13.2" and instVer["afterSync"]["nw"] is None and not instVer["afterSync"]["hasNew"], f"version must update synchronously on task completion: {instVer}")
            ok(instVer["afterStaleFull"]["cur"] == "v5.13.2", f"stale pre-update full probe must not overwrite new version: {instVer}")
            ok(instVer["afterSlowDetect"]["cur"] == "v5.13.2" and instVer["finalState"]["cur"] == "v5.13.2", f"slow detect_targets or delayed confirm reverted version: {instVer}")
            ok(any(ids == ["workbuddy"] for ids in instVer["targetedDuring"]), f"post-update refresh must use targeted cardIds probe: {instVer['targetedDuring']}")
            ok(instVer["syncMs"] < 200, f"immediate DOM update took too long: {instVer['syncMs']}ms")

            # 截图：已安装卡片当前版本号 + 有新版本徽标
            evj(p, """(function(){
                targetGroupFilter = 'all'; targetFilter = 'all';
                document.getElementById('targetSearch').value = '';
                applyTargetFilter();
                document.querySelector('#targets .target[data-id="codex_desktop"]').scrollIntoView({block:'center'});
            })()""")
            time.sleep(0.2)
            shot(p, "shot-card-versions-dark.png")
            evj(p, """(function(){
                document.documentElement.dataset.theme = 'light';
                localStorage.setItem('ev_theme', 'light');
            })()""")
            time.sleep(0.1)
            shot(p, "shot-card-versions-light.png")
            evj(p, """(function(){
                document.documentElement.dataset.theme = 'dark';
                localStorage.removeItem('ev_theme');
                window.__mockSetCardInstalled('codex_desktop', false);
                window.__mockSetCardInstalled('workbuddy', false);
                window.__mockSetCardInstalled('claude_desktop', false);
                window.__mockSetCardInstalled('codebuddy_vs', false);
                window.__mockSetCardInstalled('codebuddy_vscode', false);
                targetVersions.clear();
                renderTargets();
            })()""")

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

            # 卸载失败 -> 弹出错误弹窗（叠加在进度弹窗上，不吞底层） -> 关闭错误弹窗后重试成功
            evj(p, """(function(){
                window.__mockFailNext = true;
                openUninstallModal('gemini_cli');
                document.querySelector('#modalFoot .btn.danger').click();
                return true;
            })()""")
            time.sleep(6.0)
            un_err = evj(p, """({
                retry: !!document.getElementById('imRetryUnBtn'),
                stillInst: targets.find(t=>t.id==='gemini_cli').installed,
                errOpen: !document.getElementById('errorOverlay').hidden,
                baseOpen: !document.getElementById('overlay').hidden,
                errTitle: document.getElementById('errModalTitle').textContent,
                errMsg: document.getElementById('errModalMsg').textContent,
                logsDetail: !!document.querySelector('.err-logs-details'),
                failStrip: !!document.querySelector('#targets .target[data-id="gemini_cli"] .t-fail-strip')
            })""")
            print("uninstall error modal:", un_err)
            ok(un_err["retry"] and un_err["stillInst"], f"uninstall error retry button missing: {un_err}")
            ok(un_err["errOpen"] and un_err["baseOpen"] and "卸载失败" in un_err["errTitle"] and "network timeout" in un_err["errMsg"] and un_err["logsDetail"] and un_err["failStrip"], f"uninstall error popup/stack mismatch: {un_err}")
            check_contrast(p, "err modal dark", {"title": "#errModalTitle", "msg": "#errModalMsg", "hint": ".err-hint-box"}, failures)
            shot(p, "shot-error-modal-dark.png")

            # 复制详情按钮反馈
            evj(p, "document.getElementById('errCopyBtn').click(); true")
            time.sleep(0.4)
            copy_state = evj(p, "({ label: document.getElementById('errCopyBtn').textContent, toast: document.getElementById('toast').textContent })")
            ok("已复制" in copy_state["label"] or "复制" in copy_state["toast"], f"copy feedback failed: {copy_state}")

            # Escape 只关闭错误弹窗，不连带关闭底层卸载进度弹窗
            p.ev("window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))")
            time.sleep(0.2)
            after_esc = evj(p, "({ errOpen: !document.getElementById('errorOverlay').hidden, baseOpen: !document.getElementById('overlay').hidden, retry: !!document.getElementById('imRetryUnBtn') })")
            ok(not after_esc["errOpen"] and after_esc["baseOpen"] and after_esc["retry"], f"escape propagation wrong: {after_esc}")

            p.ev("document.getElementById('imRetryUnBtn').click()")
            time.sleep(6.0)
            un_ret = evj(p, "({ done: (document.getElementById('imProgStatus')||{}).textContent || '', inst: targets.find(t=>t.id==='gemini_cli').installed, errClosed: document.getElementById('errorOverlay').hidden })")
            ok("卸载完成" in un_ret["done"] and not un_ret["inst"] and un_ret["errClosed"], f"uninstall retry failed: {un_ret}")
            p.ev("closeModal()")

            # ============ 3b) 运行错误弹窗专项（多场景、队列去重、后台失败、部分失败、窄屏与浅色） ============
            # 1) 打开本地路径失败 + 弹窗队列依次展示
            open_path_err = evj(p, """(async function(){
                window.__mockFailCmds = { open_target_location: '指定路径不存在：E:\\\\no-such-dir\\\\demo-1001' };
                await openLocalPath('qoder');
                showErrorModal({ title: '第二条排队错误', message: 'queued-second-error-msg' });
                const firstTitle = document.getElementById('errModalTitle').textContent;
                const firstMsg = document.getElementById('errModalMsg').textContent;
                document.getElementById('errOkBtn').click();
                const secondMsg = document.getElementById('errModalMsg').textContent;
                const stillOpen = !document.getElementById('errorOverlay').hidden;
                document.getElementById('errOkBtn').click();
                const closed = document.getElementById('errorOverlay').hidden;
                window.__mockFailCmds = {};
                return { firstTitle, firstMsg, secondMsg, stillOpen, closed };
            })()""")
            ok(open_path_err["firstTitle"] == "打开本地路径失败" and "no-such-dir" in open_path_err["firstMsg"] and open_path_err["secondMsg"] == "queued-second-error-msg" and open_path_err["stillOpen"] and open_path_err["closed"], f"open path / error queue mismatch: {open_path_err}")

            # 2) 相同错误 5 秒内去重 + Key 脱敏
            dedupe = evj(p, """(function(){
                showErrorModal({ title: 'Key 脱敏测试', message: 'auth failed with sk-ABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890 token' });
                const shown = !document.getElementById('errorOverlay').hidden;
                const txt = document.getElementById('errModalMsg').textContent;
                document.getElementById('errOkBtn').click();
                showErrorModal({ title: 'Key 脱敏测试', message: 'auth failed with sk-ABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890 token' });
                const dedupedClosed = document.getElementById('errorOverlay').hidden;
                return { shown, txt, dedupedClosed };
            })()""")
            ok(dedupe["shown"] and "ABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890" not in dedupe["txt"] and "••••••" in dedupe["txt"] and dedupe["dedupedClosed"], f"dedupe/mask failed: {dedupe}")

            # 3) 登录失败弹窗
            login_err = evj(p, """(async function(){
                window.__mockFailCmds = { site_login: '用户名或密码错误（模拟 code 1003）' };
                setMode('account');
                document.getElementById('accUser').value = 'tester';
                document.getElementById('accPass').value = 'wrong-pass-1';
                await doLogin();
                const r = { open: !document.getElementById('errorOverlay').hidden, title: document.getElementById('errModalTitle').textContent, msg: document.getElementById('errModalMsg').textContent, note: document.getElementById('accNote').textContent };
                closeModal();
                window.__mockFailCmds = {};
                document.getElementById('accPass').value = '';
                return r;
            })()""")
            ok(login_err["open"] and login_err["title"] == "账号登录失败" and "用户名或密码错误" in login_err["msg"] and "wrong-pass-1" not in login_err["note"], f"login error popup: {login_err}")

            # 4) 手动拉取模型失败弹窗；输入防抖的自动拉取失败仅提示不弹窗（避免打扰）
            fetch_err = evj(p, """(async function(){
                setMode('manual');
                const keyEl = document.getElementById('key');
                keyEl.value = 'sk-manual-test-key-00001234abcd';
                keyEl.dispatchEvent(new Event('input', { bubbles: true }));
                window.__mockFailCmds = { fetch_models: 'HTTP 401 Unauthorized: invalid api key' };
                await fetchModels(false);
                const manualPop = !document.getElementById('errorOverlay').hidden;
                const title = document.getElementById('errModalTitle').textContent;
                closeModal();
                await fetchModels(true);
                const autoPop = !document.getElementById('errorOverlay').hidden;
                window.__mockFailCmds = {};
                return { manualPop, title, autoPop };
            })()""")
            ok(fetch_err["manualPop"] and fetch_err["title"] == "获取模型列表失败" and not fetch_err["autoPop"], f"fetch models popup policy mismatch: {fetch_err}")

            # 5) 全局未捕获 Promise 异常弹窗
            unhandled = evj(p, """(async function(){
                window.dispatchEvent(new PromiseRejectionEvent('unhandledrejection', { promise: Promise.resolve(), reason: new Error('simulated-unhandled-promise-boom-7788') }));
                await new Promise(r => setTimeout(r, 80));
                const r = { open: !document.getElementById('errorOverlay').hidden, title: document.getElementById('errModalTitle').textContent, msg: document.getElementById('errModalMsg').textContent };
                closeModal();
                return r;
            })()""")
            ok(unhandled["open"] and unhandled["title"] == "后台运行异常" and "simulated-unhandled-promise-boom-7788" in unhandled["msg"], f"unhandledrejection popup: {unhandled}")

            # 6) 部分写入失败：底层「导入结果」弹窗保留，上层错误弹窗带「回滚本次导入」动作
            partial = evj(p, """(async function(){
                setMode('manual');
                const keyEl = document.getElementById('key');
                keyEl.value = 'sk-manual-test-key-00001234abcd';
                keyEl.dispatchEvent(new Event('input', { bubbles: true }));
                selected = new Set(['claude_code', 'codex']);
                window.__mockApplyPartialFail = true;
                await onPreview();
                const previewOpened = !document.getElementById('overlay').hidden;
                await doApply();
                const baseOpen = !document.getElementById('overlay').hidden;
                const baseTitle = document.getElementById('modalTitle').textContent;
                const errOpen = !document.getElementById('errorOverlay').hidden;
                const errTitle = document.getElementById('errModalTitle').textContent;
                const rbBtn = Array.from(document.querySelectorAll('#errFootActions button')).find(b => b.textContent.includes('回滚本次导入'));
                window.__mockApplyPartialFail = false;
                closeModal();
                renderTargets();
                return { previewOpened, baseOpen, baseTitle, errOpen, errTitle, hasRb: !!rbBtn };
            })()""")
            ok(partial["previewOpened"] and partial["baseOpen"] and partial["baseTitle"] == "导入结果" and partial["errOpen"] and partial["errTitle"] == "部分应用写入失败" and partial["hasRb"], f"partial apply error popup: {partial}")

            # 7) 后台任务失败（用户已关闭进度窗口）：全局轮询弹错误弹窗，点击「查看日志详情」打开完整日志与重试入口
            bg_fail_start = evj(p, """(function(){
                closeModal();
                window.__mockSetCardInstalled('qoder', true);
                renderTargets();
                window.__mockFailNext = true;
                openUninstallModal('qoder');
                document.querySelector('#modalFoot .btn.danger').click();
                return true;
            })()""")
            time.sleep(1.2)
            p.ev("closeModal()")
            deadline = time.time() + 22.0
            bg_err = {}
            while time.time() < deadline:
                bg_err = evj(p, """({
                    errOpen: !document.getElementById('errorOverlay').hidden,
                    baseClosed: document.getElementById('overlay').hidden,
                    title: document.getElementById('errModalTitle').textContent,
                    detailBtn: Array.from(document.querySelectorAll('#errFootActions button')).some(b => b.textContent.includes('查看日志详情'))
                })""")
                if bg_err["errOpen"] and bg_err["detailBtn"]:
                    break
                time.sleep(0.5)
            print("background task error popup:", bg_err)
            ok(bg_err["errOpen"] and bg_err["baseClosed"] and "卸载失败" in bg_err["title"] and bg_err["detailBtn"], f"background failure popup mismatch: {bg_err}")
            p.ev("Array.from(document.querySelectorAll('#errFootActions button')).find(b => b.textContent.includes('查看日志详情')).click()")
            time.sleep(0.8)
            bg_detail = evj(p, """({
                baseOpen: !document.getElementById('overlay').hidden,
                errClosed: document.getElementById('errorOverlay').hidden,
                logs: (document.getElementById('imLogs')||{}).textContent || '',
                retryBtn: !!document.getElementById('imRetryUnBtn')
            })""")
            ok(bg_detail["baseOpen"] and bg_detail["errClosed"] and "curl" in bg_detail["logs"] and bg_detail["retryBtn"], f"task detail from error popup mismatch: {bg_detail}")
            p.ev("closeModal(); window.__mockTasks.length = 0; toolTasks = []; window.__mockSetCardInstalled('qoder', true); renderTargets();")

            # 8) 浅色主题截图、对比度与 640px 窄屏无横向溢出
            p.ev("document.documentElement.setAttribute('data-theme', 'light')")
            p.ev("showErrorModal({ title: '安装失败 · CodeBuddy CLI', context: 'CodeBuddy CLI（CLI · 原生）', message: '下载安装包失败：连接服务器超时（timeout after 30000ms）。', hint: '网络请求未成功：请检查网络连接与系统代理设置；也可勾选国内镜像加速后重试。', logs: ['[stage] resolving download url', 'GET https://example.com/pkg.zip -> timeout', '✘ 安装失败'] })")
            time.sleep(0.3)
            check_contrast(p, "err modal light", {"title": "#errModalTitle", "msg": "#errModalMsg", "hint": ".err-hint-box"}, failures)
            shot(p, "shot-error-modal-light.png")
            p.cmd("Emulation.setDeviceMetricsOverride", {"width": 640, "height": 900, "deviceScaleFactor": 1, "mobile": False})
            time.sleep(0.2)
            narrow_err = evj(p, """(function(){
                const m = document.getElementById('errorModal');
                const r = m.getBoundingClientRect();
                return { left: r.left, right: r.right, bottom: r.bottom, iw: window.innerWidth, ih: window.innerHeight, sw: m.scrollWidth, cw: m.clientWidth };
            })()""")
            ok(narrow_err["left"] >= -1 and narrow_err["right"] <= narrow_err["iw"] + 1 and narrow_err["bottom"] <= narrow_err["ih"] + 1 and narrow_err["sw"] <= narrow_err["cw"] + 1, f"error modal narrow overflow: {narrow_err}")
            p.cmd("Emulation.setDeviceMetricsOverride", {"width": 1180, "height": 820, "deviceScaleFactor": 1, "mobile": False})
            p.ev("closeModal(); document.documentElement.setAttribute('data-theme', 'dark')")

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
