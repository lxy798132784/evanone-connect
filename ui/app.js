const { invoke } = window.__TAURI__.core;
const $ = (s, root = document) => root.querySelector(s);
const $$ = (s, root = document) => Array.from(root.querySelectorAll(s));
const esc = (s) =>
  String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));

const BADGE = { create: "新建", modify: "修改", unchanged: "无变化", db: "写入数据库" };
const ADV_FIELDS = [
  "providerName", "codexModel", "baseAnthropic", "baseOpenai", "siteBase", "accUser",
  "claudeModel", "claudeOpus", "claudeSonnet", "claudeHaiku", "geminiModel",
];
const FALLBACK_SETTINGS = {
  provider_name: "Evanone",
  base_anthropic: "https://api.evanone.com",
  base_openai: "https://api.evanone.com/v1",
  site_base: "https://evanone.com",
  username: "",
  login_mode: "manual",
  claude_model: "", claude_opus: "", claude_sonnet: "", claude_haiku: "",
  codex_model: "", gemini_model: "", opencode_models: [], models: [], disabled_models: [],
  opencode_auth: "apiKey", remember_key: false, saved_key: "", target_overrides: {},
};

let settings = null;
let targets = [];
let selected = new Set();
let busy = false;
let lastKey = "";
let saveTimer = null;
let mode = "manual";
let disabledModels = new Set();
let account = { loggedIn: false, token: "", user: null, keys: [], keyIndex: -1 };
let currentView = "connect";
let modelQuery = "";
let modelOnlyEnabled = false;
let targetQuery = "";
let targetFilter = "installed";
let editorState = null;

const VIEW_META = {
  connect: { title: "连接 evanone", sub: "登录本站账号自动选择 Key，或直接粘贴已有 API Key", next: "models", nextLabel: "下一步：模型列表" },
  models: { title: "模型列表", sub: "点选要导入的模型，未启用的模型不会写入目标客户端", next: "targets", nextLabel: "下一步：目标应用" },
  targets: { title: "目标应用", sub: "自动识别本机已安装的客户端与形态，支持桌面版与 CLI", next: null, nextLabel: "" },
  advanced: { title: "高级设置", sub: "自定义接口地址与默认模型映射，通常保持默认即可", next: "targets", nextLabel: "返回目标应用" },
  history: { title: "导入记录", sub: "每次导入自动生成备份事务，出现异常可一键回滚", next: "connect", nextLabel: "去配置 Key" },
};

function switchView(name) {
  if (!VIEW_META[name]) return;
  currentView = name;
  const meta = VIEW_META[name];
  $$(".nav-item[data-nav]").forEach((b) => {
    const on = b.dataset.nav === name;
    b.classList.toggle("on", on);
    if (on) b.setAttribute("aria-current", "page");
    else b.removeAttribute("aria-current");
  });
  $$(".view-panel[data-panel]").forEach((p) => (p.hidden = p.dataset.panel !== name));
  $("#viewTitle").textContent = meta.title;
  $("#viewSub").textContent = meta.sub;
  const nextBtn = $("#nextStepBtn");
  if (nextBtn) {
    nextBtn.hidden = !meta.next;
    nextBtn.textContent = meta.nextLabel || "";
    nextBtn.dataset.next = meta.next || "";
  }
  const scroller = $("#mainScroll");
  if (scroller) scroller.scrollTop = 0;
}

/* ---------------- 基础取值 ---------------- */

function enabledModels() {
  const ms = (settings && settings.models) || [];
  return ms.filter((m) => !disabledModels.has(m));
}

function effectiveKey() {
  if (mode === "account") {
    const k = account.loggedIn ? account.keys[account.keyIndex] : null;
    return k ? k.key : "";
  }
  return $("#key").value.trim();
}

/* ---------------- settings ---------------- */

function fillSettings(s) {
  $("#providerName").value = s.provider_name || "";
  $("#baseAnthropic").value = s.base_anthropic || "";
  $("#baseOpenai").value = s.base_openai || "";
  $("#siteBase").value = s.site_base || "";
  $("#accUser").value = s.username || "";
  $("#claudeModel").value = s.claude_model || "";
  $("#claudeOpus").value = s.claude_opus || "";
  $("#claudeSonnet").value = s.claude_sonnet || "";
  $("#claudeHaiku").value = s.claude_haiku || "";
  $("#codexModel").value = s.codex_model || "";
  $("#geminiModel").value = s.gemini_model || "";
  $("#rememberKey").checked = !!s.remember_key;
  if (s.remember_key && s.saved_key) $("#key").value = s.saved_key;
}

function collectSettings() {
  const keyVal = $("#key").value.trim();
  const remember = $("#rememberKey").checked;
  return {
    provider_name: $("#providerName").value.trim() || "Evanone",
    base_anthropic: $("#baseAnthropic").value.trim() || "https://api.evanone.com",
    base_openai: $("#baseOpenai").value.trim() || "https://api.evanone.com/v1",
    site_base: $("#siteBase").value.trim() || "https://evanone.com",
    username: $("#accUser").value.trim(),
    login_mode: mode,
    claude_model: $("#claudeModel").value.trim(),
    claude_opus: $("#claudeOpus").value.trim(),
    claude_sonnet: $("#claudeSonnet").value.trim(),
    claude_haiku: $("#claudeHaiku").value.trim(),
    codex_model: $("#codexModel").value.trim(),
    gemini_model: $("#geminiModel").value.trim(),
    opencode_models: [],
    models: (settings && settings.models) || [],
    disabled_models: Array.from(disabledModels),
    opencode_auth: "apiKey",
    remember_key: remember,
    saved_key: remember ? keyVal : "",
    target_overrides: (settings && settings.target_overrides) || {},
  };
}

let saveWarned = false;
function scheduleSave() {
  clearTimeout(saveTimer);
  saveTimer = setTimeout(async () => {
    try {
      settings = collectSettings();
      await invoke("save_settings", { settings });
    } catch (e) {
      if (!saveWarned) {
        saveWarned = true;
        const msg = String(e).replace(/^Error:\s*/, "").split("\n")[0];
        toast("设置保存失败（本次修改只在本次运行生效）：" + msg);
      }
    }
  }, 250);
}

/* ---------------- 模式切换 ---------------- */

function setMode(m, silent = false) {
  mode = m;
  $$("#modeSwitch button").forEach((b) => b.classList.toggle("on", b.dataset.mode === m));
  $("#accountPane").hidden = m !== "account";
  $("#manualPane").hidden = m !== "manual";
  if (!silent) {
    updateActionState();
    scheduleSave();
  }
}

/* ---------------- 账号登录 ---------------- */

function renderAccount(notice) {
  const box = $("#accResult");
  const logoutBtn = $("#logoutBtn");
  if (logoutBtn) logoutBtn.hidden = !account.loggedIn;
  $("#loginBtn").textContent = account.loggedIn ? "重新登录" : "登录本站";
  if (!account.loggedIn) {
    box.hidden = true;
    box.innerHTML = "";
    return;
  }
  const u = account.user || {};
  const keys = account.keys || [];
  const keysHtml = keys.length
    ? `<div class="acc-keys">${keys
        .map(
          (k, i) =>
            `<label class="key-opt ${i === account.keyIndex ? "on" : ""} ${k.status !== 1 ? "disabled" : ""}">` +
            `<input type="radio" name="acckey" value="${i}" ${i === account.keyIndex ? "checked" : ""} ${k.status !== 1 ? "disabled" : ""}/>` +
            `<span class="k-name">${esc(k.name || "未命名 Key")}</span><span class="k-mask">${esc(k.masked)}</span></label>`
        )
        .join("")}</div>`
    : "";
  box.innerHTML =
    `<div class="acc-user"><span class="pill ok">已登录</span><span class="acc-name">${esc(u.display_name || u.username || "")}</span>` +
    `<span class="acc-meta">余额 $${Number(u.balance || 0).toFixed(2)} · 已用 $${(Number(u.used_quota || 0) / 500000).toFixed(2)} · 分组 ${esc(u.group || "default")}</span>` +
    `<button type="button" class="link-btn acc-open-btn" data-open-site="root">前往控制台管理 Key / 充值 ↗</button></div>` +
    keysHtml +
    (notice ? `<div class="acc-hint">${esc(notice)}</div>` : "");
  box.hidden = false;
  $$('input[name="acckey"]', box).forEach((r) =>
    r.addEventListener("change", async () => {
      account.keyIndex = Number(r.value);
      renderAccount(null);
      updateActionState();
      await fetchModels(true);
    })
  );
}

async function doLogin() {
  const site = $("#siteBase").value.trim() || "https://evanone.com";
  const user = $("#accUser").value.trim();
  const pass = $("#accPass").value;
  if (!user || !pass) {
    toast("请输入账号和密码");
    return;
  }
  if (busy) return;
  const note = $("#accNote");
  note.classList.remove("err");
  note.textContent = "正在登录…";
  $("#loginBtn").disabled = true;
  try {
    const res = await invoke("site_login", { site, user, pass });
    account.loggedIn = true;
    account.token = res.access_token || "";
    account.user = res.user || {};
    account.keys = res.keys || [];
    account.keyIndex = account.keys.findIndex((k) => k.status === 1);
    if (account.keyIndex < 0 && account.keys.length) account.keyIndex = 0;
    note.textContent = "已登录（密码不保存）；可在下方切换该账号的 API Key";
    renderAccount(res.notice || null);
    $("#accPass").value = "";
    scheduleSave();
    if (account.keyIndex >= 0) await fetchModels(true);
    else updateActionState();
  } catch (e) {
    note.classList.add("err");
    note.textContent = String(e);
    toast("登录失败");
  }
  $("#loginBtn").disabled = false;
}

function doLogout() {
  // 立即清空内存中的会话 token 与账号名下全部明文 Key
  account = { loggedIn: false, token: "", user: null, keys: [], keyIndex: -1 };
  $("#accPass").value = "";
  const note = $("#accNote");
  note.classList.remove("err");
  note.textContent = "已退出登录，内存中的账号与 Key 信息已清除；可重新登录或切换手动粘贴 Key";
  renderAccount(null);
  updateActionState();
  toast("已退出登录");
}

/* ---------------- 模型列表 ---------------- */

function refreshDatalist() {
  $("#modelOptions").innerHTML = enabledModels()
    .map((m) => `<option value="${esc(m)}"></option>`)
    .join("");
}

function applyModelFilter() {
  const q = modelQuery.trim().toLowerCase();
  let visible = 0;
  $$("#models .m-chip").forEach((b) => {
    const id = (b.dataset.id || "").toLowerCase();
    const off = disabledModels.has(b.dataset.id);
    const show = (!q || id.includes(q)) && (!modelOnlyEnabled || !off);
    b.hidden = !show;
    if (show) visible++;
  });
  const emptyMatch = $("#modelsNoMatch");
  if (emptyMatch) emptyMatch.hidden = visible > 0;
  const onlyBtn = $("#modelOnlyEnabled");
  if (onlyBtn) onlyBtn.classList.toggle("on", modelOnlyEnabled);
}

function renderModels(info) {
  const ms = (settings && settings.models) || [];
  const en = enabledModels();
  const box = $("#models");
  if (!ms.length) {
    box.innerHTML =
      '<div class="models-empty"><strong>还没有可用模型</strong>填入 Key 或登录账号后，点击上方「获取模型列表」自动拉取（优先 OpenAI /v1/models，回退 Anthropic 接口）。也可在左侧「高级设置」中直接指定默认模型。</div>';
  } else {
    box.innerHTML =
      ms
        .map(
          (m) =>
            `<button type="button" class="m-chip ${disabledModels.has(m) ? "off" : "on"}" data-id="${esc(m)}"><span class="dot"></span><span>${esc(m)}</span></button>`
        )
        .join("") + '<div class="models-empty" id="modelsNoMatch" hidden>没有匹配的模型，换个关键词或清空搜索试试。</div>';
    $$(".m-chip", box).forEach((b) =>
      b.addEventListener("click", () => {
        const id = b.dataset.id;
        if (disabledModels.has(id)) disabledModels.delete(id);
        else disabledModels.add(id);
        settings.disabled_models = Array.from(disabledModels);
        b.classList.toggle("off", disabledModels.has(id));
        b.classList.toggle("on", !disabledModels.has(id));
        $("#modelsInfo").textContent =
          (info && info.source ? "来源 " + info.source + " · " : "") +
          `共 ${ms.length} 个模型 · 已启用 ${enabledModels().length} 个`;
        applyModelFilter();
        updateActionState();
        scheduleSave();
      })
    );
  }
  $("#modelsInfo").textContent = ms.length
    ? `${info && info.source ? "来源 " + info.source + " · " : ""}共 ${ms.length} 个模型 · 已启用 ${en.length} 个`
    : "填入 Key 后自动获取，点一下模型即可启用 / 停用";
  applyModelFilter();
  refreshDatalist();
  updateActionState();
}

async function fetchModels(auto = false) {
  const key = effectiveKey();
  if (!key) {
    if (!auto) toast("请先填入 Key，或登录账号并选择 Key");
    return;
  }
  const btn = $("#fetchModelsBtn");
  if (btn.disabled) return;
  btn.disabled = true;
  btn.textContent = "获取中…";
  try {
    const s = collectSettings();
    const res = await invoke("fetch_models", { key, settings: s });
    settings.models = res.models;
    disabledModels = new Set(Array.from(disabledModels).filter((m) => res.models.includes(m)));
    settings.disabled_models = Array.from(disabledModels);
    const pick = (re) => res.models.find((m) => re.test(m)) || res.models[0] || "";
    if (!$("#claudeModel").value.trim()) $("#claudeModel").value = pick(/claude/i);
    if (!$("#codexModel").value.trim()) $("#codexModel").value = pick(/gpt|codex|sol/i);
    if (!$("#geminiModel").value.trim()) $("#geminiModel").value = pick(/gemini/i);
    renderModels({ source: res.source });
    settings = collectSettings();
    await invoke("save_settings", { settings });
    toast(`已获取 ${res.models.length} 个模型`);
  } catch (e) {
    const msg = String(e).replace(/^Error:\s*/, "");
    toast("获取模型失败：" + msg.split("\n")[0]);
    renderModels();
  }
  btn.disabled = false;
  btn.textContent = "获取模型列表";
  updateActionState();
}

/* ---------------- 目标应用 ---------------- */

function nameOf(id) {
  const t = targets.find((x) => x.id === id);
  return t ? t.name : id;
}

const APP_CODES = {
  claude_code: "CC", claude_desktop: "CD", codex: "CX", opencode: "OC", ccswitch: "CS",
  gemini_cli: "GM", workbuddy: "WB", codebuddy: "CB", openclaw: "CL", hermes: "HM",
  pi: "PI", kimi: "KM", zcode: "ZC", qoder: "QD", grok_build: "GK", dsh: "DS",
  agy: "AG", omp: "OM", mcode: "MC", copilot_cli: "CP",
};

const APP_LOGOS = {
  claude_code: "claude_code.svg", claude_desktop: "claude_desktop.svg", codex: "codex.svg",
  opencode: "opencode.svg", ccswitch: "ccswitch.png", gemini_cli: "gemini_cli.svg",
  workbuddy: "workbuddy.png", codebuddy: "codebuddy.svg", openclaw: "openclaw.svg",
  hermes: "hermes.png", pi: "pi.svg", kimi: "kimi.svg", zcode: "zcode.png", qoder: "qoder.svg",
  grok_build: "grok_build.svg", dsh: "dsh.svg", agy: "agy.svg", omp: "omp.svg",
  mcode: "mcode.svg", copilot_cli: "copilot_cli.svg",
};

const EDIT_SVG = '<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 20h9"/><path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4z"/></svg>';

function monogram(name, id) {
  if (id && APP_CODES[id]) return APP_CODES[id];
  const parts = String(name || "?").replace(/[()]/g, " ").trim().split(/[\s·-]+/).filter(Boolean);
  if (parts.length >= 2) return (parts[0][0] + parts[1][0]).toUpperCase();
  return String(name || "?").replace(/[^A-Za-z0-9]/g, "").slice(0, 2).toUpperCase() || "AI";
}

function applyTargetFilter() {
  const q = targetQuery.trim().toLowerCase();
  $$("#targets .target").forEach((el) => {
    const id = el.dataset.id;
    const inst = el.dataset.installed === "1";
    const isSel = selected.has(id);
    const byTab = targetFilter === "all" || (targetFilter === "installed" ? inst : isSel);
    const byQuery = !q || (el.dataset.search || "").includes(q);
    el.hidden = !(byTab && byQuery);
  });
  $$("#targetFilter button").forEach((b) => b.classList.toggle("on", b.dataset.filter === targetFilter));
}

function renderTargets() {
  const wrap = $("#targets");
  wrap.innerHTML = "";
  for (const t of targets.filter((x) => x.supported)) {
    const el = document.createElement("div");
    el.className = "target" + (selected.has(t.id) ? " on" : "") + (busy ? " disabled" : "");
    el.dataset.id = t.id;
    el.dataset.installed = t.installed ? "1" : "0";
    el.dataset.search = (t.name + " " + t.id).toLowerCase();
    const ovCfg = (settings && settings.target_overrides && settings.target_overrides[t.id]) || null;
    const hasOv = !!(ovCfg && ovCfg.enabled);
    el.title = `${t.description || t.name}\n默认写入：${t.path_hint || "-"}\n点卡片${selected.has(t.id) ? "取消选择" : "选择"}导入；点右上角铅笔按钮自定义写入位置与 JSON`;
    const surfs = (t.surfaces || [])
      .slice(0, 3)
      .map((sf) => `<span class="surf ${sf.installed ? "on" : ""}">${esc(sf.name)}${sf.installed ? " ✓" : ""}</span>`)
      .join("");
    const logo = APP_LOGOS[t.id];
    const mono = `<span class="t-mono"${logo ? ' style="display:none"' : ""}>${esc(monogram(t.name, t.id))}</span>`;
    const avatar = logo
      ? `<div class="t-avatar logo-tile"><img src="assets/logos/${esc(logo)}" alt="" loading="lazy" />${mono}</div>`
      : `<div class="t-avatar">${mono}</div>`;
    el.innerHTML =
      avatar +
      '<div class="t-main">' +
      `<div class="t-row"><span class="t-name"></span>${hasOv ? '<span class="ov-pill" title="已启用自定义写入规则">自定义</span>' : ""}</div>` +
      `<div class="t-status ${t.installed ? "inst" : ""}"><span class="dot"></span>${t.installed ? "已安装" : "未安装 · 可预配置"}</div>` +
      (surfs ? `<div class="t-surfaces">${surfs}</div>` : "") +
      "</div>" +
      `<div class="t-side"><button type="button" class="t-edit${hasOv ? " on" : ""}" title="编辑写入位置与 JSON 内容" aria-label="编辑 ${esc(t.name)} 写入规则">${EDIT_SVG}</button><div class="t-check"></div></div>`;
    $(".t-name", el).textContent = t.name;
    const img = $(".t-avatar img", el);
    if (img) {
      img.addEventListener("error", () => {
        img.style.display = "none";
        const m = $(".t-mono", el);
        if (m) m.style.display = "flex";
      });
    }
    el.addEventListener("click", () => {
      if (busy) return;
      if (selected.has(t.id)) selected.delete(t.id);
      else selected.add(t.id);
      renderTargets();
    });
    $(".t-edit", el).addEventListener("click", (e) => {
      e.stopPropagation();
      if (!busy) openTargetEditor(t.id);
    });
    wrap.appendChild(el);
  }

  const planned = targets.filter((x) => !x.supported);
  const p = $("#planned");
  p.innerHTML = planned.length
    ? "<span>即将支持：</span>" +
      planned
        .map((t) => `<span class="chip ${t.installed ? "inst" : ""}">${esc(t.name)}${t.installed ? " · 已安装" : ""}</span>`)
        .join("")
    : "";

  const supported = targets.filter((x) => x.supported);
  const installed = supported.filter((x) => x.installed).length;
  const tfAll = $("#tfAll"), tfInst = $("#tfInstalled"), tfSel = $("#tfSelected");
  if (tfAll) tfAll.textContent = supported.length;
  if (tfInst) tfInst.textContent = installed;
  if (tfSel) tfSel.textContent = selected.size;
  $("#detectInfo").textContent = installed
    ? `已在本机检测到 ${installed} / ${supported.length} 个客户端（CLI / 桌面版自动识别）`
    : "本机未检测到已安装的应用，仍可预配置";

  applyTargetFilter();
  updateActionState();
}

function updateActionState() {
  const n = selected.size;
  const keyOk = effectiveKey().length > 0;
  const ms = (settings && settings.models) || [];
  const en = enabledModels().length;
  $("#previewBtn").disabled = busy || n === 0 || !keyOk;
  $("#previewBtn").textContent = busy ? "处理中…" : "预览并导入";
  const names = Array.from(selected).map(nameOf).join("、");
  $("#actionText").textContent =
    n === 0
      ? (keyOk ? "Key 已就绪 · 请在「目标应用」中选择要写入的客户端" : "还没有选择应用，且还缺 API Key")
      : `已选 ${n} 个应用：${names}${keyOk ? "" : "（还缺 API Key）"}`;
  $("#actionText").title = names;

  const navKeyDot = $("#navKeyDot");
  if (navKeyDot) navKeyDot.classList.toggle("ok", keyOk);
  const sk = $("#statusKey"), skt = $("#statusKeyText");
  if (sk) sk.classList.toggle("ok", keyOk);
  if (skt) skt.textContent = keyOk ? "Key 已就绪" : "Key 未填写";
  const sm = $("#statusModels");
  if (sm) sm.textContent = ms.length ? `模型 ${en}/${ms.length}` : "模型未拉取";
  const nmc = $("#navModelCount");
  if (nmc) nmc.textContent = ms.length ? `${en}/${ms.length}` : "0";
  const ntc = $("#navTargetCount");
  if (ntc) ntc.textContent = String(n);
  const tfSel = $("#tfSelected");
  if (tfSel) tfSel.textContent = String(n);
}

function setBusy(v) {
  busy = v;
  renderTargets();
  $$("#modeSwitch button").forEach((b) => (b.disabled = v));
  updateActionState();
}

/* ---------------- modal ---------------- */

function openModal({ title, sub, body, buttons }) {
  $("#modal").classList.remove("modal-xl");
  $("#modalFoot").classList.remove("ov-foot");
  $("#modalTitle").textContent = title;
  $("#modalSub").textContent = sub || "";
  $("#modalBody").innerHTML = body || "";
  $("#modalBody").scrollTop = 0;
  const foot = $("#modalFoot");
  foot.innerHTML = "";
  for (const b of buttons) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = b.cls || "btn";
    btn.textContent = b.label;
    if (b.disabled) btn.disabled = true;
    btn.addEventListener("click", b.onClick);
    foot.appendChild(btn);
  }
  $("#overlay").hidden = false;
}

function closeModal() {
  $("#overlay").hidden = true;
  $("#modal").classList.remove("modal-xl");
  $("#modalFoot").classList.remove("ov-foot");
  if (editorState) {
    clearTimeout(editorState.timer);
    editorState = null;
  }
}

let toastTimer = null;
function toast(msg) {
  const t = $("#toast");
  t.textContent = msg;
  t.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (t.hidden = true), 3600);
}

/* ---------------- preview / apply ---------------- */

function planHtml(p) {
  const ovActive = !!(settings && settings.target_overrides && settings.target_overrides[p.id] && settings.target_overrides[p.id].enabled);
  let h = `<div class="plan"><div class="plan-head"><span class="plan-name">${esc(p.name)}</span>`;
  if (ovActive) h += '<span class="ov-pill">自定义写入</span>';
  if (p.ok) {
    const n = p.files.reduce((a, f) => a + f.changes.length, 0);
    h += `<span class="pill ${n ? "act" : ""}">${n ? n + " 处改动" : "无改动"}</span>`;
  }
  h += "</div>";
  if (!p.ok) {
    h += `<div class="plan-err">${esc(p.error || "无法生成配置")}</div></div>`;
    return h;
  }
  for (const f of p.files) {
    h += `<div class="file"><div class="file-path"><span>${esc(f.path)}</span><span class="badge ${esc(f.action)}">${esc(BADGE[f.action] || f.action)}</span></div>`;
    if (f.changes.length) {
      h += '<table class="changes"><thead><tr><th>字段</th><th>原值</th><th>新值</th></tr></thead><tbody>';
      for (const c of f.changes) {
        h += `<tr><td class="f">${esc(c.field)}</td><td class="b">${esc(c.before)}</td><td class="a">${esc(c.after)}</td></tr>`;
      }
      h += "</tbody></table>";
    }
    if (f.note) h += `<div class="note-line">${esc(f.note)}</div>`;
    h += "</div>";
  }
  for (const w of p.warnings) h += `<div class="warn-line">${esc(w)}</div>`;
  if (p.hint) h += `<div class="note-line">生效方式：${esc(p.hint)}</div>`;
  h += "</div>";
  return h;
}

function resHtml(r) {
  let h = `<div class="res"><div class="res-ico ${r.ok ? "ok" : "fail"}">${r.ok ? "✓" : "✕"}</div><div class="res-main"><div class="res-name">${esc(r.name)}</div><div class="res-msg">${esc(r.message)}</div>`;
  (r.details || []).forEach((d, i) => {
    h += `<div class="res-line ${i > 0 ? "warn" : ""}">${esc(d)}</div>`;
  });
  h += "</div></div>";
  return h;
}

function showPreview(plans) {
  const okPlans = plans.filter((p) => p.ok);
  const writeCount = okPlans.reduce((n, p) => n + p.files.filter((f) => f.action !== "unchanged").length, 0);
  openModal({
    title: "确认写入",
    sub: `将修改 ${writeCount} 处配置 · 写入前自动备份，可随时回滚`,
    body: plans.map(planHtml).join(""),
    buttons: [
      { label: "取消", cls: "btn", onClick: closeModal },
      {
        label: okPlans.length ? `确认写入（${okPlans.length} 个应用）` : "没有可写入的内容",
        cls: "primary small",
        disabled: okPlans.length === 0,
        onClick: doApply,
      },
    ],
  });
}

function showResult(res, title = "导入结果") {
  const ok = res.results.filter((r) => r.ok).length;
  const total = res.results.length;
  const sub =
    title === "回滚结果"
      ? "已按导入前的备份恢复"
      : ok === total
        ? `全部成功（${ok}/${total}）`
        : `成功 ${ok} / ${total}`;
  const buttons = [];
  if (res.can_rollback && res.tx_id) {
    buttons.push({ label: "回滚本次导入", cls: "btn danger", onClick: () => rollback(res.tx_id) });
  }
  buttons.push({ label: "完成", cls: "primary small", onClick: closeModal });
  openModal({ title, sub, body: res.results.map(resHtml).join(""), buttons });
}

async function onPreview() {
  const key = effectiveKey();
  if (!key || selected.size === 0 || busy) return;
  setBusy(true);
  try {
    settings = collectSettings();
    await invoke("save_settings", { settings });
    const plans = await invoke("preview_import", { key, settings, targets: Array.from(selected) });
    lastKey = key;
    showPreview(plans);
  } catch (e) {
    toast("生成预览失败：" + e);
  }
  setBusy(false);
}

async function doApply() {
  if (busy) return;
  setBusy(true);
  try {
    const res = await invoke("apply_import", { key: lastKey, settings, targets: Array.from(selected) });
    showResult(res);
    refreshHistory();
  } catch (e) {
    toast("写入失败：" + e);
    closeModal();
  }
  setBusy(false);
}

async function rollback(tx) {
  if (busy) return;
  setBusy(true);
  try {
    const res = await invoke("rollback_transaction", { tx });
    await refreshHistory();
    showResult({ results: res, can_rollback: false, tx_id: "" }, "回滚结果");
  } catch (e) {
    toast("回滚失败：" + e);
  }
  setBusy(false);
}

/* ---------------- 官网跳转（推广 evanone 中转站） ---------------- */

function currentSiteUrl() {
  const v = ($("#siteBase") && $("#siteBase").value.trim()) || "https://evanone.com";
  return v.replace(/\/+$/, "");
}

function refreshSiteLabel() {
  const label = $("#siteJumpLabel");
  if (!label) return;
  try {
    label.textContent = new URL(currentSiteUrl()).host || "evanone.com";
  } catch (e) {
    label.textContent = "evanone.com";
  }
}

async function openExternalSite() {
  const url = currentSiteUrl();
  try {
    await invoke("open_external", { url });
  } catch (e) {
    toast("无法打开默认浏览器：" + String(e).replace(/^Error:\s*/, ""));
  }
}

/* ---------------- 目标应用：自定义写入编辑与预览 ---------------- */

const OV_VARS = [
  ["{{key}}", "Key"],
  ["{{base_anthropic}}", "Anthropic 地址"],
  ["{{base_openai}}", "OpenAI 地址"],
  ["{{model}}", "默认模型"],
  ["{{models_json}}", "模型数组"],
  ["{{provider_name}}", "供应商名"],
  ["{{claude_model}}", "Claude 模型"],
  ["{{codex_model}}", "Codex 模型"],
  ["{{gemini_model}}", "Gemini 模型"],
];
const OV_BADGE = { create: "新建", modify: "修改", unchanged: "无变化", db: "写数据库" };

function basenameOf(p) {
  const parts = String(p || "").split(/[\\/]/).filter(Boolean);
  return parts.length ? parts[parts.length - 1] : "配置";
}

function fmtLabel(fmt) {
  return { json: "JSON", toml: "TOML", yaml: "YAML", text: "纯文本" }[fmt] || "自动识别";
}

function guessFormatFromPath(p) {
  const m = String(p || "").toLowerCase().match(/\.([a-z0-9]+)$/);
  const ext = m ? m[1] : "";
  if (ext === "json" || ext === "jsonc" || ext === "json5") return "json";
  if (ext === "toml") return "toml";
  if (ext === "yaml" || ext === "yml") return "yaml";
  return "text";
}

async function loadDraftIntoEditor() {
  const draft = await invoke("get_target_draft", { id: editorState.id, key: effectiveKey(), settings: collectSettings() });
  editorState.isCcswitch = !!draft.is_ccswitch;
  editorState.dbPath = draft.db_path || (editorState.isCcswitch ? editorState.dbPath : "");
  editorState.files = (draft.files || []).map((f) => ({
    path: f.path || "",
    content: f.content || "",
    format: f.format || guessFormatFromPath(f.path),
    merge: !!f.merge,
  }));
  editorState.draftWarnings = draft.warnings || [];
  editorState.draftNote = draft.note || "";
  editorState.prevFileIdx = 0;
}

function readEditorDom() {
  if (!editorState) return;
  const box = $("#ovFilesList");
  if (box && !editorState.isCcswitch) {
    const cards = $$(".ov-file-card", box);
    editorState.files = cards.map((card, i) => {
      const prev = editorState.files[i] || {};
      return {
        path: $(".ov-path", card).value.trim(),
        content: $(".ov-content", card).value,
        format: $(".ov-format", card).value,
        merge: $(".ov-merge", card).value === "merge",
        _lastFmt: prev._lastFmt,
      };
    });
  }
  const dbInput = $("#ovDbPath");
  if (dbInput) editorState.dbPath = dbInput.value.trim();
}

function scheduleEditorPreview() {
  if (!editorState) return;
  clearTimeout(editorState.timer);
  editorState.timer = setTimeout(() => runEditorPreview(), 650);
}

function fitOvTextarea(ta) {
  if (!ta) return;
  ta.style.height = "auto";
  ta.style.height = Math.min(420, Math.max(180, ta.scrollHeight + 6)) + "px";
}

function renderEditorFiles() {
  const host = $("#ovFilesList");
  if (!host || !editorState) return;
  if (editorState.isCcswitch) {
    host.innerHTML =
      `<div class="ov-cc-note">${esc(editorState.draftNote || "CC Switch 写入 SQLite 数据库，不支持整文件覆盖，可自定义数据库路径。")}</div>` +
      `<label class="ov-db-label">数据库路径（支持 ~ 与 %LOCALAPPDATA%）<input id="ovDbPath" class="ov-path" type="text" spellcheck="false" value="${esc(editorState.dbPath)}" /></label>`;
    $("#ovDbPath").addEventListener("input", scheduleEditorPreview);
    editorState.lastTextarea = null;
    return;
  }

  host.innerHTML = editorState.files
    .map((f, i) => {
      const curFmt = f.format || guessFormatFromPath(f.path);
      const base = basenameOf(f.path);
      return `<div class="ov-file-card" data-idx="${i}">
        <div class="ov-file-head">
          <span class="ov-file-badge">文件 ${i + 1}</span>
          <span class="ov-file-basename" title="${esc(f.path)}">${esc(base)}</span>
          <button type="button" class="mini ov-del-btn" data-del="${i}" ${editorState.files.length <= 1 ? "disabled" : ""} title="${editorState.files.length <= 1 ? "至少保留一个文件" : "移除此条写入"}">移除</button>
        </div>
        <div class="ov-path-row">
          <input class="ov-path" type="text" spellcheck="false" value="${esc(f.path)}" placeholder="写入文件路径，如 ~/.claude/settings.json" title="写入位置（支持 ~ 和 %LOCALAPPDATA%）" />
          <select class="ov-format" title="内容格式（JSON 文件也可选纯文本原样写入）">
            ${[["json", "JSON"], ["toml", "TOML"], ["yaml", "YAML"], ["text", "纯文本"]]
              .map(([v, l]) => `<option value="${v}" ${curFmt === v ? "selected" : ""}>${l}</option>`)
              .join("")}
          </select>
          <select class="ov-merge" title="整文件写入：下方内容直接写入文件（预填已含原有配置）；片段合并：只把下方字段合并进现有文件">
            <option value="replace" ${!f.merge ? "selected" : ""}>整文件写入</option>
            <option value="merge" ${f.merge ? "selected" : ""}>片段合并</option>
          </select>
        </div>
        <textarea class="ov-content" rows="9" spellcheck="false" placeholder="输入要写入或合并的内容（支持上方变量）">${esc(f.content)}</textarea>
      </div>`;
    })
    .join("");

  $$(".ov-file-card", host).forEach((card, idx) => {
    const pathIn = $(".ov-path", card);
    const contentTa = $(".ov-content", card);
    const fmtSel = $(".ov-format", card);
    const mergeSel = $(".ov-merge", card);

    pathIn.addEventListener("input", () => {
      $(".ov-file-basename", card).textContent = basenameOf(pathIn.value);
      scheduleEditorPreview();
    });
    contentTa.addEventListener("focus", () => {
      editorState.lastTextarea = contentTa;
    });
    contentTa.addEventListener("input", () => {
      fitOvTextarea(contentTa);
      scheduleEditorPreview();
    });
    fmtSel.addEventListener("change", scheduleEditorPreview);
    mergeSel.addEventListener("change", scheduleEditorPreview);

    const delBtn = $(".ov-del-btn", card);
    if (delBtn) {
      delBtn.addEventListener("click", (e) => {
        e.stopPropagation();
        readEditorDom();
        editorState.files.splice(idx, 1);
        renderEditorFiles();
        scheduleEditorPreview();
      });
    }
  });
  editorState.lastTextarea = $(".ov-content", host) || null;
  $$(".ov-content", host).forEach(fitOvTextarea);
}

function insertEditorVar(text) {
  if (!editorState) return;
  const ta = editorState.lastTextarea && document.contains(editorState.lastTextarea) ? editorState.lastTextarea : $(".ov-content");
  if (!ta) return;
  const s = typeof ta.selectionStart === "number" ? ta.selectionStart : ta.value.length;
  const e = typeof ta.selectionEnd === "number" ? ta.selectionEnd : ta.value.length;
  ta.value = ta.value.slice(0, s) + text + ta.value.slice(e);
  ta.selectionStart = ta.selectionEnd = s + text.length;
  ta.focus();
  scheduleEditorPreview();
}

async function runEditorPreview() {
  if (!editorState) return;
  readEditorDom();
  const seq = ++editorState.seq;
  const st = editorState;
  const overrideCfg = { enabled: true, files: st.files, db_path: st.dbPath || "" };
  let res;
  try {
    res = await invoke("preview_target_override", {
      id: st.id,
      key: effectiveKey(),
      overrideCfg,
      settings: collectSettings(),
    });
  } catch (e) {
    if (editorState === st && seq === st.seq) {
      renderEditorPreviewResult({ ok: false, error: String(e), files: [], details: [], warnings: [] });
    }
    return;
  }
  if (editorState === st && seq === st.seq) renderEditorPreviewResult(res);
}

function renderEditorPreviewResult(res) {
  if (!editorState) return;
  editorState.preview = res;
  const body = $("#ovPrevBody");
  if (!body) return;
  if (!res.ok) {
    body.innerHTML = `<div class="ov-err-box"><strong>无法生成写入预览</strong><div>${esc(res.error || "请检查内容格式")}</div></div>` +
      `<div class="ov-prev-hint">修正上方路径或 ${editorState.isCcswitch ? "数据库路径" : "JSON / TOML / YAML 语法"} 后会自动重新预览；存在错误时无法保存。</div>`;
    return;
  }

  const details = res.details || [];
  const files = res.files || [];
  if (!details.length) {
    body.innerHTML = '<div class="ov-prev-hint">没有需要预览的文件条目。</div>';
    return;
  }
  if (editorState.prevFileIdx >= details.length) editorState.prevFileIdx = 0;
  const idx = editorState.prevFileIdx;
  const d = details[idx];
  const f = files[idx] || { changes: [] };

  let h = "";
  if (details.length > 1) {
    h += '<div class="ov-prev-chips">' +
      details
        .map((x, i) => `<button type="button" class="ov-prev-chip${i === idx ? " on" : ""}" data-pv-idx="${i}" title="${esc(x.path)}">${esc(basenameOf(x.path))}</button>`)
        .join("") +
      "</div>";
  }

  h += `<div class="ov-prev-file-line"><span class="badge ${esc(d.action)}">${esc(OV_BADGE[d.action] || d.action)}</span><span class="ov-prev-mode">${d.merge ? "合并写入" : d.action === "db" ? "数据库写入" : "整文件写入"}</span><span class="ov-prev-fmt">${fmtLabel(d.format)}</span></div>`;
  h += `<div class="ov-prev-path" title="${esc(d.path)}">${esc(d.path)}</div>`;

  if (!editorState.showBefore && f.changes && f.changes.length) {
    const rows = f.changes.slice(0, 14);
    h += '<table class="changes ov-chg-table"><thead><tr><th>字段</th><th>原值</th><th>新值</th></tr></thead><tbody>' +
      rows.map((c) => `<tr><td class="f" title="${esc(c.field)}">${esc(c.field)}</td><td class="b" title="${esc(c.before)}">${esc(c.before)}</td><td class="a" title="${esc(c.after)}">${esc(c.after)}</td></tr>`).join("") +
      "</tbody></table>";
    if (f.changes.length > rows.length) h += `<div class="ov-prev-hint">另有 ${f.changes.length - rows.length} 处字段变动，完整结果见下方内容。</div>`;
  }

  const shown = editorState.showBefore ? (d.before || "（原文件不存在或为空）") : d.after;
  h += `<div class="ov-pre-wrap"><div class="ov-pre-label">${editorState.showBefore ? "写入前文件原文" : "写入后完整文件内容（Key 已打码）"}</div><pre class="ov-pre">${esc(shown)}</pre></div>`;

  for (const w of (res.warnings || []).slice(0, 4)) {
    h += `<div class="warn-line">${esc(w)}</div>`;
  }
  body.innerHTML = h;

  $$("[data-pv-idx]", body).forEach((b) =>
    b.addEventListener("click", () => {
      editorState.prevFileIdx = Number(b.dataset.pvIdx) || 0;
      renderEditorPreviewResult(editorState.preview);
    })
  );
}

async function saveEditorOverride() {
  if (!editorState || busy) return;
  const st = editorState;
  readEditorDom();
  if (!st.isCcswitch && !st.files.length) {
    toast("请至少保留一个写入文件，或点击「恢复默认适配器」");
    return;
  }
  const saveBtn = $("#ovSaveBtn");
  if (saveBtn) { saveBtn.disabled = true; saveBtn.textContent = "校验中…"; }
  try {
    const ov = { enabled: true, files: st.files, db_path: st.dbPath || "" };
    const check = await invoke("preview_target_override", {
      id: st.id,
      key: effectiveKey(),
      overrideCfg: ov,
      settings: collectSettings(),
    });
    if (!check.ok) {
      renderEditorPreviewResult(check);
      toast("存在写入预览错误，请先修正再保存");
      return;
    }
    if (!settings) settings = { ...FALLBACK_SETTINGS };
    settings.target_overrides = { ...(settings.target_overrides || {}), [st.id]: ov };
    settings = collectSettings();
    await invoke("save_settings", { settings });
    renderTargets();
    closeModal();
    toast(`已保存「${st.name}」的自定义写入规则`);
  } catch (e) {
    toast("保存失败：" + String(e).replace(/^Error:\s*/, ""));
  } finally {
    if (saveBtn && document.contains(saveBtn)) {
      saveBtn.disabled = false;
      saveBtn.textContent = "保存并启用自定义";
    }
  }
}

async function resetEditorDefault() {
  if (!editorState) return;
  const st = editorState;
  try {
    if (!settings) settings = { ...FALLBACK_SETTINGS };
    settings.target_overrides = { ...(settings.target_overrides || {}) };
    delete settings.target_overrides[st.id];
    settings = collectSettings();
    await invoke("save_settings", { settings });
    renderTargets();
    closeModal();
    toast(`已恢复「${st.name}」的内置默认适配器`);
  } catch (e) {
    toast("恢复失败：" + String(e).replace(/^Error:\s*/, ""));
  }
}

async function openTargetEditor(id) {
  const t = targets.find((x) => x.id === id);
  if (!t) return;
  $("#modalTitle").textContent = `编辑写入规则 · ${t.name}`;
  $("#modalSub").textContent = "自定义写入文件位置与内容，右侧实时预览写入结果；不影响其他应用";
  $("#modal").classList.add("modal-xl");
  $("#overlay").hidden = false;

  const foot = $("#modalFoot");
  foot.classList.add("ov-foot");
  foot.innerHTML =
    '<div class="foot-left"><button type="button" class="btn" id="ovResetBtn" title="清除该应用的自定义规则，回到内置适配器">恢复默认适配器</button></div>' +
    '<div class="foot-right">' +
    (id === "ccswitch" ? "" : '<button type="button" class="btn" id="ovTplBtn" title="按当前 Key、地址与模型重新生成默认内容">重新载入模板</button>') +
    '<button type="button" class="btn" id="ovCancelBtn">取消</button>' +
    '<button type="button" class="primary small" id="ovSaveBtn">保存并启用自定义</button>' +
    "</div>";

  editorState = {
    id,
    name: t.name,
    isCcswitch: id === "ccswitch",
    dbPath: "",
    files: [],
    showBefore: false,
    prevFileIdx: 0,
    preview: null,
    seq: 0,
    timer: null,
    lastTextarea: null,
    draftWarnings: [],
    draftNote: "",
  };

  $("#modalBody").innerHTML =
    `<div class="ov-top-bar">
      <div class="ov-logo-box"><img src="assets/logos/${esc(APP_LOGOS[id] || "claude_code.svg")}" alt="" /></div>
      <div class="ov-top-text">
        <div class="ov-top-title">写入规则编辑 <span class="ov-state-pill" id="ovModePill">自定义模式</span></div>
        <div class="ov-top-sub">路径支持 ~ 和 %LOCALAPPDATA%；「整文件写入」直接写入下方完整内容，「片段合并」把下方字段合并进原文件（合并时字段值设为 null 可删除该字段）。</div>
      </div>
    </div>` +
    `<div class="ov-var-bar" id="ovVarBar"><span class="ov-var-label">点击插入变量：</span>` +
    OV_VARS.map(([v, label]) => `<button type="button" class="ov-var-chip" data-var="${esc(v)}" title="${esc(v)}">${esc(label)} <code>${esc(v)}</code></button>`).join("") +
    `</div>` +
    `<div class="ov-editor-grid">
      <div class="ov-editor-col">
        <div id="ovFilesList" class="ov-files-list"><div class="ov-loading">正在读取默认配置模板…</div></div>
        <button type="button" class="ov-add-btn" id="ovAddFileBtn" ${id === "ccswitch" ? "hidden" : ""}>+ 添加另一个写入文件</button>
      </div>
      <div class="ov-prev-col">
        <div class="ov-prev-bar">
          <span class="ov-prev-title">写入预览</span>
          <div class="seg-filter ov-pv-seg" id="ovViewSeg">
            <button type="button" data-pv="after" class="on">写入后</button>
            <button type="button" data-pv="before">原文件</button>
          </div>
          <button type="button" class="mini" id="ovRefreshBtn">刷新预览</button>
        </div>
        <div id="ovPrevBody" class="ov-prev-body"><div class="ov-loading">正在生成预览…</div></div>
      </div>
    </div>`;

  // 隐藏顶栏通用「关闭」以外的默认按钮？保留 modalClose 便于右上角关闭
  $$("#ovVarBar [data-var]").forEach((b) => b.addEventListener("click", () => insertEditorVar(b.dataset.var)));
  $$("#ovViewSeg button").forEach((b) =>
    b.addEventListener("click", () => {
      editorState.showBefore = b.dataset.pv === "before";
      $$("#ovViewSeg button").forEach((x) => x.classList.toggle("on", x === b));
      if (editorState.preview) renderEditorPreviewResult(editorState.preview);
    })
  );
  $("#ovRefreshBtn").addEventListener("click", runEditorPreview);
  $("#ovAddFileBtn").addEventListener("click", () => {
    readEditorDom();
    editorState.files.push({ path: "", content: '{\n  \n}', format: "json", merge: true });
    renderEditorFiles();
    scheduleEditorPreview();
  });
  $("#ovResetBtn").addEventListener("click", resetEditorDefault);
  $("#ovCancelBtn").addEventListener("click", closeModal);
  $("#ovSaveBtn").addEventListener("click", saveEditorOverride);
  const tplBtn = $("#ovTplBtn");
  if (tplBtn) {
    tplBtn.addEventListener("click", async () => {
      tplBtn.disabled = true;
      try {
        await loadDraftIntoEditor();
        renderEditorFiles();
        await runEditorPreview();
        toast("已按当前 Key 与设置重新载入默认模板");
      } catch (e) {
        toast("载入模板失败：" + e);
      } finally {
        tplBtn.disabled = false;
      }
    });
  }

  try {
    const saved = settings && settings.target_overrides ? settings.target_overrides[id] : null;
    if (saved && (saved.enabled || (saved.files && saved.files.length) || saved.db_path)) {
      editorState.dbPath = saved.db_path || "";
      editorState.files = (saved.files || []).map((f) => ({
        path: f.path || "",
        content: f.content || "",
        format: f.format || guessFormatFromPath(f.path),
        merge: !!f.merge,
      }));
      editorState.draftNote = editorState.isCcswitch
        ? "CC Switch 写入的是 SQLite 数据库，可自定义数据库路径；预览区展示将写入的供应商 JSON。已载入之前保存的自定义规则。"
        : "已载入你之前保存的自定义规则；点「重新载入模板」可按当前设置回到默认模板。";
    } else {
      await loadDraftIntoEditor();
    }
    if (!editorState || editorState.id !== id) return;
    renderEditorFiles();
    await runEditorPreview();
  } catch (e) {
    const box = $("#ovFilesList");
    if (box && editorState) box.innerHTML = `<div class="ov-err-box">读取模板失败：${esc(String(e))}</div>`;
  }
}

/* ---------------- history ---------------- */

function fmtTime(ms) {
  const d = new Date(ms);
  const p = (n) => String(n).padStart(2, "0");
  return `${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
}

async function refreshHistory() {
  let list = [];
  try {
    list = await invoke("list_transactions");
  } catch (e) {
    return;
  }
  const box = $("#history");
  const empty = $("#historyEmpty");
  const nhc = $("#navHistoryCount");
  if (nhc) nhc.textContent = String(list.length);
  if (!list.length) {
    box.hidden = true;
    if (empty) empty.hidden = false;
    return;
  }
  box.hidden = false;
  if (empty) empty.hidden = true;
  $("#historyList").innerHTML = list
    .map((t) => {
      const names = t.targets.map((x) => x.name).join(" · ");
      const okCount = t.targets.filter((x) => x.ok).length;
      const badge = t.rolled_back ? "rb" : "done";
      const badgeText = t.rolled_back ? "已回滚" : okCount === t.targets.length ? "已写入" : "部分成功";
      const btn = t.rolled_back ? "" : `<button class="mini" data-rollback="${esc(t.id)}" type="button">回滚</button>`;
      return `<div class="h-row">
        <span class="h-time">${esc(fmtTime(t.created_at))}</span>
        <span class="h-what"><b>${esc(t.provider_name)}</b> · ${esc(names)} · Key ${esc(t.key_masked)}</span>
        <span class="h-badge ${badge}">${badgeText}</span>${btn}
      </div>`;
    })
    .join("");
  $$("#historyList [data-rollback]").forEach((b) =>
    b.addEventListener("click", () => rollback(b.dataset.rollback))
  );
}

/* ---------------- boot ---------------- */

async function init() {
  try {
    settings = await invoke("load_settings");
  } catch (e) {
    settings = null;
  }
  if (!settings) settings = { ...FALLBACK_SETTINGS };
  disabledModels = new Set(settings.disabled_models || []);
  fillSettings(settings);
  setMode(settings.login_mode === "account" ? "account" : "manual", true);
  renderModels();

  try {
    targets = await invoke("detect_targets");
  } catch (e) {
    targets = [];
    toast("检测应用失败：" + e);
  }
  selected = new Set(targets.filter((t) => t.supported && t.installed).map((t) => t.id));
  renderTargets();

  try {
    const info = await invoke("app_info");
    const chip = $("#homeChip");
    if (info && info.home) {
      chip.textContent = "主目录 " + info.home;
      chip.title = "配置主目录：" + info.home + "\n备份与设置：" + info.data_dir;
    }
  } catch (e) {
    /* 仅展示用途 */
  }

  $$("#modeSwitch button").forEach((b) =>
    b.addEventListener("click", () => {
      if (busy) return;
      setMode(b.dataset.mode);
    })
  );
  $("#loginBtn").addEventListener("click", doLogin);
  $("#logoutBtn").addEventListener("click", doLogout);
  $("#accPass").addEventListener("keydown", (e) => {
    if (e.key === "Enter") doLogin();
  });
  $$(".nav-item[data-nav]").forEach((b) =>
    b.addEventListener("click", () => {
      if (busy) return;
      switchView(b.dataset.nav);
    })
  );
  $("#nextStepBtn").addEventListener("click", () => {
    if (busy) return;
    const next = $("#nextStepBtn").dataset.next;
    if (next) switchView(next);
  });
  $("#modelSearch").addEventListener("input", (e) => {
    modelQuery = e.target.value || "";
    applyModelFilter();
  });
  $("#modelOnlyEnabled").addEventListener("click", () => {
    modelOnlyEnabled = !modelOnlyEnabled;
    applyModelFilter();
  });
  $("#enableAllModels").addEventListener("click", () => {
    disabledModels.clear();
    settings.disabled_models = [];
    renderModels();
    scheduleSave();
  });
  $("#disableAllModels").addEventListener("click", () => {
    disabledModels = new Set((settings && settings.models) || []);
    settings.disabled_models = Array.from(disabledModels);
    renderModels();
    scheduleSave();
  });
  $("#targetSearch").addEventListener("input", (e) => {
    targetQuery = e.target.value || "";
    applyTargetFilter();
  });
  $$("#targetFilter button").forEach((b) =>
    b.addEventListener("click", () => {
      targetFilter = b.dataset.filter || "all";
      applyTargetFilter();
    })
  );
  $("#selectInstalled").addEventListener("click", () => {
    for (const t of targets) if (t.supported && t.installed) selected.add(t.id);
    renderTargets();
  });
  $("#clearTargets").addEventListener("click", () => {
    selected.clear();
    renderTargets();
  });
  $("#fetchModelsBtn").addEventListener("click", () => fetchModels(false));
  $("#key").addEventListener("input", () => {
    updateActionState();
    scheduleSave();
  });
  $("#toggleKey").addEventListener("click", () => {
    const el = $("#key");
    const show = el.type === "password";
    el.type = show ? "text" : "password";
    $("#toggleKey").textContent = show ? "隐藏" : "显示";
  });
  $("#rememberKey").addEventListener("change", scheduleSave);
  for (const id of ADV_FIELDS) {
    const el = document.getElementById(id);
    if (el) el.addEventListener("input", scheduleSave);
  }
  refreshSiteLabel();
  $("#siteBase").addEventListener("input", refreshSiteLabel);
  document.addEventListener("click", (e) => {
    const btn = e.target.closest("[data-open-site]");
    if (!btn) return;
    e.stopPropagation();
    openExternalSite();
  });
  $("#previewBtn").addEventListener("click", onPreview);
  $("#modalClose").addEventListener("click", closeModal);
  $("#overlay").addEventListener("click", (e) => {
    if (e.target === $("#overlay") && !busy) closeModal();
  });
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && !busy) closeModal();
  });

  refreshHistory();
  updateActionState();
  try {
    const v = new URLSearchParams(location.search).get("view");
    if (v && VIEW_META[v]) switchView(v);
  } catch (e) { /* 忽略参数解析失败 */ }
}

init();

/* ---------------- 纯主题切换（不涉及业务逻辑） ---------------- */
(function initTheme() {
  const root = document.documentElement;
  const label = document.getElementById("themeLabel");
  const btn = document.getElementById("themeToggle");
  const apply = (t, persist = false) => {
    const theme = t === "light" ? "light" : "dark";
    root.setAttribute("data-theme", theme);
    if (label) label.textContent = theme === "dark" ? "深色" : "浅色";
    if (persist) {
      try { localStorage.setItem("evanone.theme", theme); } catch (e) { /* 忽略存储失败 */ }
    }
  };
  let initial = root.getAttribute("data-theme") || "dark";
  try {
    const saved = localStorage.getItem("evanone.theme");
    if (saved === "light" || saved === "dark") initial = saved;
    const q = new URLSearchParams(location.search).get("theme");
    if (q === "light" || q === "dark") initial = q;
  } catch (e) { /* 忽略读取失败 */ }
  apply(initial, false);
  if (btn) {
    btn.addEventListener("click", () => {
      apply(root.getAttribute("data-theme") === "dark" ? "light" : "dark", true);
    });
  }
})();
