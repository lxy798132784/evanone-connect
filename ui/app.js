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
  opencode_auth: "apiKey", remember_key: false, saved_key: "",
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
    `<span class="acc-meta">余额 $${Number(u.balance || 0).toFixed(2)} · 已用 $${(Number(u.used_quota || 0) / 500000).toFixed(2)} · 分组 ${esc(u.group || "default")}</span></div>` +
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
    el.title = `${t.description || t.name}\n写入位置：${t.path_hint || "-"}\n点击可${selected.has(t.id) ? "取消选择" : "选择"}导入`;
    const surfs = (t.surfaces || [])
      .slice(0, 3)
      .map((sf) => `<span class="surf ${sf.installed ? "on" : ""}">${esc(sf.name)}${sf.installed ? " ✓" : ""}</span>`)
      .join("");
    el.innerHTML =
      `<div class="t-avatar">${esc(monogram(t.name, t.id))}</div>` +
      '<div class="t-main">' +
      `<div class="t-row"><span class="t-name"></span></div>` +
      `<div class="t-status ${t.installed ? "inst" : ""}"><span class="dot"></span>${t.installed ? "已安装" : "未安装 · 可预配置"}</div>` +
      (surfs ? `<div class="t-surfaces">${surfs}</div>` : "") +
      "</div>" +
      '<div class="t-check"></div>';
    $(".t-name", el).textContent = t.name;
    el.addEventListener("click", () => {
      if (busy) return;
      if (selected.has(t.id)) selected.delete(t.id);
      else selected.add(t.id);
      renderTargets();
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
  let h = `<div class="plan"><div class="plan-head"><span class="plan-name">${esc(p.name)}</span>`;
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
