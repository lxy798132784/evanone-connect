const { invoke } = window.__TAURI__.core;
const $ = (s, root = document) => root.querySelector(s);
const $$ = (s, root = document) => Array.from(root.querySelectorAll(s));
const esc = (s) =>
  String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));

const BADGE = { create: "新建", modify: "修改", unchanged: "无变化", db: "写入数据库" };
const ADV_FIELDS = [
  "providerName", "codexModel", "baseAnthropic", "baseOpenai", "siteBase", "accUser",
  "claudeModel", "claudeOpus", "claudeSonnet", "claudeHaiku", "geminiModel",
  "codexWireApi", "modelsUrl",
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
  codex_wire_api: "responses", models_url: "", api_format: "openai", thirdparty_preset: "", thirdparty_key: "",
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
let targetFilter = "all";
let targetGroupFilter = "all";
let providerPresets = [];
let tpCategory = "all";
let tpSelectedPreset = "";
let fetchingModels = false;
let keyAutoFetchTimer = null;
let editorState = null;
let installModalState = null;
let installPollTimer = null;
let toolTasks = [];
let appCurVer = "";
let appLatestInfo = null;
let appUpdateChecking = false;
let appUpdating = false;
let appUpdatePollTimer = null;
let appUpdateModalOpen = false;
const appPromptedVersions = new Set();
const launchBusy = new Set();
const targetVersions = new Map();
let verProbeLoading = false;
let verProbeLastAt = 0;
let verProbePending = false;
// 卡片最近一次安装/更新/卸载完成的时间戳：阻止更早发起的全量探测用旧快照覆盖刚更新的版本号
const cardVerTouchedAt = new Map();
// 任务刚完成时记录的期望本机版本：15 秒内本机探测若仍返回更旧的值（注册表/AppX 延迟写入），不回退显示
const cardVerExpect = new Map();
const notifiedToolTasks = new Set();
const knownToolTaskStatus = new Map();

const VIEW_META = {
  connect: { title: "连接与 Key", sub: "账号登录本站、手动粘贴 Key（可接其他中转站）或选择第三方官方模板", next: "models", nextLabel: "下一步：模型列表" },
  models: { title: "模型列表", sub: "点选要导入的模型，未启用的模型不会写入目标客户端", next: "targets", nextLabel: "下一步：目标应用" },
  targets: { title: "目标应用", sub: "按厂商与开源分组展示 44 个独立版本：安装、更新、卸载、启动重启与打开本地路径各自独立", next: null, nextLabel: "" },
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
  if (name === "connect") setMode(mode, true);
  if (name === "targets" && Date.now() - verProbeLastAt > 5 * 60 * 1000) refreshTargetVersions(false);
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
  if (mode === "thirdparty") {
    const tp = $("#tpKey");
    return tp ? tp.value.trim() : "";
  }
  return $("#key").value.trim();
}

/* ---------------- settings ---------------- */

function setVals(ids, val) {
  for (const id of ids) {
    const el = document.getElementById(id);
    if (el && el.value !== val) el.value = val;
  }
}

function fillSettings(s) {
  setVals(["providerName", "tpProviderName"], s.provider_name || "");
  setVals(["baseAnthropic", "mBaseAnthropic", "tpBaseAnthropic"], s.base_anthropic || "");
  setVals(["baseOpenai", "mBaseOpenai", "tpBaseOpenai"], s.base_openai || "");
  setVals(["modelsUrl", "tpModelsUrl"], s.models_url || "");
  const wire = s.codex_wire_api === "chat" ? "chat" : "responses";
  setVals(["codexWireApi", "tpWireApi"], wire);
  $("#siteBase").value = s.site_base || "";
  $("#accUser").value = s.username || "";
  $("#claudeModel").value = s.claude_model || "";
  $("#claudeOpus").value = s.claude_opus || "";
  $("#claudeSonnet").value = s.claude_sonnet || "";
  $("#claudeHaiku").value = s.claude_haiku || "";
  $("#codexModel").value = s.codex_model || "";
  $("#geminiModel").value = s.gemini_model || "";
  $("#rememberKey").checked = !!s.remember_key;
  if ($("#tpRememberKey")) $("#tpRememberKey").checked = !!s.remember_key;
  if (s.remember_key && s.saved_key) $("#key").value = s.saved_key;
  if (s.remember_key && s.thirdparty_key && $("#tpKey")) $("#tpKey").value = s.thirdparty_key;
}

function collectSettings() {
  const keyVal = $("#key").value.trim();
  const remember = $("#rememberKey").checked;
  if (settings) {
    if ($("#rememberKey")) $("#tpRememberKey").checked = remember;
  }
  return {
    provider_name: $("#providerName").value.trim() || (settings && settings.provider_name) || "Evanone",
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
    codex_wire_api: $("#codexWireApi").value === "chat" ? "chat" : "responses",
    models_url: $("#modelsUrl").value.trim(),
    api_format: (settings && settings.api_format) || "openai",
    thirdparty_preset: (settings && settings.thirdparty_preset) || "",
    thirdparty_key: $("#tpKey").value.trim(),
  };
}

let saveWarned = false;
function scheduleSave() {
  clearTimeout(saveTimer);
  saveTimer = setTimeout(async () => {
    try {
      settings = collectSettings();
      await invoke("save_settings", { settings });
      saveWarned = false;
    } catch (e) {
      if (!saveWarned) {
        saveWarned = true;
        const msg = cleanErrText(e).split("\n")[0];
        toast("设置保存失败（本次修改只在本次运行生效）：" + msg);
        showErrorModal({
          title: "自动保存设置失败",
          sub: "界面上的修改仅在本次运行内有效，重启后可能丢失",
          message: e,
          hint: "请检查 %APPDATA%\\com.evanone.connect\\settings.json 是否可写、磁盘空间是否充足或被安全软件锁定。本提示在设置成功保存前不会重复弹出。",
        });
      }
    }
  }, 250);
}

/* ---------------- 模式切换 ---------------- */

function setMode(m, silent = false) {
  if (!["account", "manual", "thirdparty"].includes(m)) m = "manual";
  mode = m;
  $$("#modeSwitch button").forEach((b) => b.classList.toggle("on", b.dataset.mode === m));
  $("#accountPane").hidden = m !== "account";
  $("#manualPane").hidden = m !== "manual";
  if ($("#thirdPane")) $("#thirdPane").hidden = m !== "thirdparty";
  const subText = m === "account"
    ? "登录本站账号自动选择 Key，密码不会保存"
    : m === "thirdparty"
      ? "常见官方供应商模板一键接入，也可直接填写第三方站点地址与 Key"
      : "手动粘贴 Key：默认本站 evanone，也可改为其他中转站或 OpenAI 兼容服务商接口地址";
  if (currentView === "connect") {
    if ($("#viewSub")) $("#viewSub").textContent = subText;
    if ($("#viewTitle")) $("#viewTitle").textContent = m === "account" ? "账号登录本站" : m === "thirdparty" ? "第三方站点接入" : "手动粘贴 Key";
  }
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
    note.textContent = cleanErrText(e);
    showErrorModal({
      title: "账号登录失败",
      context: site,
      message: e,
      hint: "请确认账号与密码正确、站点地址可正常访问；若本站暂时不可用，也可切换到「手动粘贴 Key」或「第三方站点」直接填 Key 使用。",
    });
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
    if (!auto) toast(mode === "thirdparty" ? "请先填入第三方站点 API Key" : "请先填入 Key，或登录账号并选择 Key");
    return;
  }
  if (fetchingModels) return;
  fetchingModels = true;
  const btn = $("#fetchModelsBtn");
  const tpBtn = $("#tpFetchModelsBtn");
  btn.disabled = true;
  btn.textContent = "获取中…";
  if (tpBtn) { tpBtn.disabled = true; tpBtn.textContent = "拉取中…"; }
  try {
    settings = collectSettings();
    const res = await invoke("fetch_models", { key, settings });
    settings.models = res.models;
    disabledModels = new Set(Array.from(disabledModels).filter((m) => res.models.includes(m)));
    settings.disabled_models = Array.from(disabledModels);
    const pick = (re) => res.models.find((m) => re.test(m)) || res.models[0] || "";
    if (!$("#claudeModel").value.trim()) $("#claudeModel").value = pick(/claude|deepseek|kimi/i);
    if (!$("#codexModel").value.trim()) $("#codexModel").value = pick(/gpt|codex|sol|deepseek/i);
    if (!$("#geminiModel").value.trim()) $("#geminiModel").value = pick(/gemini/i);
    renderModels({ source: res.source });
    settings = collectSettings();
    await invoke("save_settings", { settings });
    toast(`已获取 ${res.models.length} 个模型`);
  } catch (e) {
    const msg = cleanErrText(e);
    toast("获取模型失败：" + msg.split("\n")[0]);
    renderModels();
    if (!auto) {
      showErrorModal({
        title: "获取模型列表失败",
        context: settings && settings.base_openai ? settings.base_openai : "",
        message: e,
        hint: "请检查 API Key 是否有效且额度充足、接口地址是否正确、网络或代理是否可用。若上游不提供 /models 接口，可在「高级设置 → 模型列表接口地址」单独指定，或直接在「默认模型」中手动填写模型名后继续导入。",
      });
    }
  }
  fetchingModels = false;
  btn.disabled = false;
  btn.textContent = "获取模型列表";
  if (tpBtn) { tpBtn.disabled = false; tpBtn.textContent = "拉取模型列表"; }
  updateActionState();
}

function scheduleAutoFetchModels() {
  clearTimeout(keyAutoFetchTimer);
  keyAutoFetchTimer = setTimeout(() => {
    const k = effectiveKey();
    if (k && k.length >= 12 && !fetchingModels && !busy) fetchModels(true);
  }, 1500);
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
    const byGroup = targetGroupFilter === "all" || el.dataset.group === targetGroupFilter;
    const byQuery = !q || (el.dataset.search || "").includes(q);
    el.hidden = !(byTab && byGroup && byQuery);
  });
  $$("#targets .t-group").forEach((g) => {
    const vis = $$(".target", g).some((c) => !c.hidden);
    g.hidden = !vis;
  });
  $$("#targetFilter button").forEach((b) => b.classList.toggle("on", b.dataset.filter === targetFilter));
}

function renderTargets() {
  const wrap = $("#targets");
  wrap.innerHTML = "";
  const supported = targets.filter((x) => x.supported);

  const groups = [];
  const groupMap = new Map();
  for (const t of supported) {
    const key = t.group || "other";
    if (!groupMap.has(key)) {
      const g = { key, name: t.group_name || key, order: Number(t.group_order ?? 50), items: [] };
      groupMap.set(key, g);
      groups.push(g);
    }
    groupMap.get(key).items.push(t);
  }
  groups.sort((a, b) => a.order - b.order);

  // 分组筛选下拉框：分组集合变化时才重建 options，避免下拉展开时被刷新打断
  const selGroup = $("#targetGroupFilter");
  if (selGroup) {
    const sig = groups.map((g) => g.key + ":" + g.name).join("|");
    if (wrap.dataset.gsig !== sig) {
      wrap.dataset.gsig = sig;
      selGroup.innerHTML = '<option value="all">全部厂商分组</option>' +
        groups.map((g) => `<option value="${esc(g.key)}">${esc(g.name)}（${g.items.length}）</option>`).join("");
    }
    selGroup.value = targetGroupFilter;
    if (selGroup.value !== targetGroupFilter) {
      targetGroupFilter = "all";
      selGroup.value = "all";
    }
  }

  for (const g of groups) {
    const gEl = document.createElement("div");
    gEl.className = "t-group";
    gEl.dataset.group = g.key;
    const instInGroup = g.items.filter((x) => x.installed).length;
    const head = document.createElement("div");
    head.className = "t-group-head";
    head.innerHTML =
      `<div class="t-group-title"><span class="t-group-bar"></span><span>${esc(g.name)}</span><span class="t-group-count">已装 ${instInGroup} / 共 ${g.items.length}</span></div>` +
      '<div class="t-group-ops"><button type="button" class="mini g-sel-all">全选本组</button><button type="button" class="mini g-sel-none">取消本组</button></div>';
    const grid = document.createElement("div");
    grid.className = "t-grid";
    gEl.appendChild(head);
    gEl.appendChild(grid);

    $(".g-sel-all", head).addEventListener("click", (e) => {
      e.stopPropagation();
      const skipped = g.items.filter((x) => isKeylessTarget(x)).length;
      for (const item of g.items) {
        if (!isKeylessTarget(item)) selected.add(item.id);
      }
      renderTargets();
      if (skipped > 0) toast(`已勾选本组支持写 Key 的版本（${skipped} 个仅支持官方账号登录的版本已跳过）`);
    });
    $(".g-sel-none", head).addEventListener("click", (e) => {
      e.stopPropagation();
      for (const item of g.items) selected.delete(item.id);
      renderTargets();
    });

    for (const t of g.items) {
      const el = document.createElement("div");
      el.className = "target" + (selected.has(t.id) ? " on" : "") + (busy ? " disabled" : "");
      el.dataset.id = t.id;
      el.dataset.group = g.key;
      el.dataset.installed = t.installed ? "1" : "0";
      el.dataset.search = (t.name + " " + t.id + " " + (t.badge || "") + " " + (g.name || "")).toLowerCase();
      const ovCfg = (settings && settings.target_overrides && settings.target_overrides[t.id]) || null;
      const hasOv = !!(ovCfg && ovCfg.enabled);
      el.title = `${t.description || t.name}\n默认写入：${t.path_hint || "-"}\n点卡片${selected.has(t.id) ? "取消选择" : "选择"}导入；点右上角铅笔按钮自定义写入位置与 JSON`;
      const badge = t.badge || (t.kind === "desktop" ? "桌面版" : "CLI");
      const surfs = `<span class="surf ${t.installed ? "on" : ""}">${esc(badge)}</span>`;
      const logo = t.logo || APP_LOGOS[t.id] || APP_LOGOS[t.app_id];
      const mono = `<span class="t-mono"${logo ? ' style="display:none"' : ""}>${esc(monogram(t.name, t.id))}</span>`;
      const avatar = logo
        ? `<div class="t-avatar logo-tile"><img src="assets/logos/${esc(logo)}" alt="" loading="lazy" />${mono}</div>`
        : `<div class="t-avatar">${mono}</div>`;
      el.innerHTML =
        avatar +
        '<div class="t-main">' +
        `<div class="t-row"><span class="t-name"></span>${hasOv ? '<span class="ov-pill" title="已启用自定义写入规则">自定义</span>' : ""}</div>` +
        `<div class="t-status ${t.installed ? "inst" : ""}"><span class="dot"></span>${isKeylessTarget(t) ? (t.installed ? "已安装 · 登录账号使用" : "未安装 · 仅官方账号") : (t.installed ? "已安装" : "未安装 · 可预配置")}</div>` +
        `<div class="t-surfaces">${surfs}</div>` +
        `<div class="t-ver-row">${cardVersionInnerHtml(t)}</div>` +
        runCardActionsHtml(t) +
        `<div class="t-actions">${toolCardActionsHtml(t)}</div>` +
        cardRunningProgressHtml(t) +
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
      el.addEventListener("click", (e) => {
        if (busy) return;
        if (e.target.closest("button, a, input, select")) return;
        if (selected.has(t.id)) selected.delete(t.id);
        else {
          selected.add(t.id);
          if (isKeylessTarget(t)) toast(`提示：${t.name}仅支持官方账号登录，导入时不会写入 Key 文件`);
        }
        renderTargets();
      });
      $(".t-edit", el).addEventListener("click", (e) => {
        e.stopPropagation();
        if (busy) return;
        if (isKeylessTarget(t)) {
          toast(`${t.name}仅支持官方账号登录，无需也不支持自定义写入 Key 规则`);
          return;
        }
        openTargetEditor(t.id);
      });
      $(".t-install", el).addEventListener("click", (e) => { e.stopPropagation(); openInstallModal(t.id, "install"); });
      $(".t-update", el).addEventListener("click", (e) => { e.stopPropagation(); openInstallModal(t.id, "update"); });
      $(".t-uninstall", el).addEventListener("click", (e) => { e.stopPropagation(); openUninstallModal(t.id); });
      $(".t-open-path", el).addEventListener("click", (e) => { e.stopPropagation(); openLocalPath(t.id); });
      const launchBtn = $(".t-launch", el);
      if (launchBtn) launchBtn.addEventListener("click", (e) => { e.stopPropagation(); runCardLaunch(t, false); });
      const restartBtn = $(".t-restart", el);
      if (restartBtn) restartBtn.addEventListener("click", (e) => { e.stopPropagation(); openRestartConfirm(t); });
      const viewTaskBtn = $(".t-view-task", el);
      if (viewTaskBtn) viewTaskBtn.addEventListener("click", (e) => { e.stopPropagation(); openRunningTaskModal(t.id); });
      const failStrip = $(".t-fail-strip", el);
      if (failStrip) failStrip.addEventListener("click", (e) => { e.stopPropagation(); openLastFailedTaskForCard(t.id); });
      grid.appendChild(el);
    }
    wrap.appendChild(gEl);
  }

  const planned = targets.filter((x) => !x.supported);
  const p = $("#planned");
  p.innerHTML = planned.length
    ? "<span>即将支持：</span>" +
      planned
        .map((t) => `<span class="chip ${t.installed ? "inst" : ""}">${esc(t.name)}${t.installed ? " · 已安装" : ""}</span>`)
        .join("")
    : "";

  const installed = supported.filter((x) => x.installed).length;
  const tfAll = $("#tfAll"), tfInst = $("#tfInstalled"), tfSel = $("#tfSelected");
  if (tfAll) tfAll.textContent = supported.length;
  if (tfInst) tfInst.textContent = installed;
  if (tfSel) tfSel.textContent = selected.size;
  updateDetectInfoText();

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
  if (!appUpdating) {
    appUpdateModalOpen = false;
    clearInterval(appUpdatePollTimer);
    appUpdatePollTimer = null;
  }
  installModalState = null;
  clearInterval(installPollTimer);
  installPollTimer = null;
  $("#modal").classList.remove("modal-xl");
  $("#modal").classList.remove("modal-install");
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
  if (appUpdating) {
    toast("正在安装软件更新，请稍候…");
    return;
  }
  if (appUpdateModalOpen) {
    appUpdateModalOpen = false;
    clearInterval(appUpdatePollTimer);
    appUpdatePollTimer = null;
  }
  installModalState = null;
  clearInterval(installPollTimer);
  installPollTimer = null;
  $("#overlay").hidden = true;
  $("#modal").classList.remove("modal-xl");
  $("#modal").classList.remove("modal-install");
  $("#modalFoot").classList.remove("ov-foot");
  if (editorState) {
    clearTimeout(editorState.timer);
    editorState = null;
  }
  errorQueue = [];
  closeErrorModal(false);
}

let toastTimer = null;
function toast(msg) {
  const t = $("#toast");
  t.textContent = msg;
  t.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (t.hidden = true), 3600);
}

/* ---------------- 软件自身版本号与新版本提示更新 ---------------- */

function applyAppVersionBadge(info) {
  if (info) {
    appLatestInfo = info;
    if (info.current_version) appCurVer = String(info.current_version);
  }
  const btn = $("#appVersionBtn");
  if (!btn) return;
  $("#appVerText").textContent = appCurVer ? `v${appCurVer}` : "v—";
  if (info && info.update_available) {
    btn.classList.add("has-update");
    $("#appVerStatus").textContent = `新版本 v${info.latest_version}`;
    btn.title = `发现新版本 v${info.latest_version}（当前 v${info.current_version}），点击查看更新内容`;
  } else {
    btn.classList.remove("has-update");
    $("#appVerStatus").textContent = "检查更新";
    btn.title = appCurVer ? `当前版本 v${appCurVer} · 点击检查更新` : "点击检查更新";
  }
}

async function checkAppUpdateNow(manual = false) {
  if (appUpdateChecking || appUpdating) return;
  appUpdateChecking = true;
  const btn = $("#appVersionBtn");
  if (btn) btn.classList.add("checking");
  if (!appLatestInfo || !appLatestInfo.update_available) $("#appVerStatus").textContent = "检查中…";
  try {
    const info = await invoke("check_app_update");
    applyAppVersionBadge(info);
    if (info && info.update_available) {
      if (manual || !appPromptedVersions.has(info.latest_version)) {
        appPromptedVersions.add(info.latest_version);
        openAppUpdateModal(info);
      }
    } else if (manual) {
      toast(`当前已是最新版本 v${(info && info.current_version) || appCurVer}`);
    }
  } catch (e) {
    if (!appLatestInfo || !appLatestInfo.update_available) $("#appVerStatus").textContent = "检查失败";
    if (manual) {
      showErrorModal({
        title: "检查软件更新失败",
        sub: "Evanone Connect 版本更新检查未完成",
        context: appCurVer ? `当前版本 v${appCurVer}` : "",
        message: e,
        hint: "请检查网络连接与系统代理后重试；也可前往 GitHub Releases 页面手动下载最新安装包覆盖安装。",
        actions: [{
          label: "去 GitHub 手动下载",
          cls: "btn",
          onClick: () => openExternalUrl("https://github.com/lxy798132784/evanone-connect/releases/latest"),
        }],
      });
    }
  } finally {
    appUpdateChecking = false;
    if (btn) btn.classList.remove("checking");
  }
}

function fmtUpdInline(text) {
  let s = esc(String(text || ""));
  s = s.replace(/\[([^\]]+)\]\([^)]+\)/g, "$1");
  s = s.replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>");
  s = s.replace(/`([^`]+)`/g, '<code class="upd-code">$1</code>');
  return s;
}

function renderReleaseNotesHtml(notes) {
  const lines = String(notes || "").split(/\r?\n/);
  let html = "";
  let inUl = false;
  const closeUl = () => {
    if (inUl) {
      html += "</ul>";
      inUl = false;
    }
  };
  for (const raw of lines) {
    const t = raw.trim();
    if (!t) continue;
    if (t.startsWith("### ")) {
      closeUl();
      html += `<div class="upd-sub-h">${fmtUpdInline(t.slice(4))}</div>`;
    } else if (/^[-*•]\s+/.test(t)) {
      if (!inUl) {
        html += "<ul>";
        inUl = true;
      }
      html += `<li>${fmtUpdInline(t.replace(/^[-*•]\s+/, ""))}</li>`;
    } else if (t.startsWith("## ")) {
      continue;
    } else {
      closeUl();
      html += `<p>${fmtUpdInline(t)}</p>`;
    }
  }
  closeUl();
  return html || "<p>暂无文字版更新说明，可点击下方链接前往 GitHub 查看。</p>";
}

function openAppUpdateModal(info) {
  if (!info || appUpdating) return;
  appLatestInfo = info;
  applyAppVersionBadge(info);
  const notesHtml = renderReleaseNotesHtml(info.release_notes || "");
  const body = `
    <div class="upd-ver-row">
      <div class="upd-ver-card"><span>当前版本</span><strong>v${esc(info.current_version)}</strong></div>
      <div class="upd-arrow">→</div>
      <div class="upd-ver-card on"><span>最新版本</span><strong>v${esc(info.latest_version)}</strong></div>
    </div>
    <div class="upd-notes-label"><span>本次更新内容</span><span style="font-weight:400;color:var(--text-muted);font-size:11.5px">v${esc(info.latest_version)}</span></div>
    <div class="upd-notes-box" id="appUpdNotesBox">${notesHtml}</div>
    <div class="upd-safe">确认后将自动下载官方安装包（附带完整性校验），静默覆盖安装并在完成后自动重启软件。你的 API 配置、账号状态与导入记录都会保留。</div>
    <div class="upd-links">想手动安装？<button type="button" class="link-btn" id="appUpdGhLink">前往 GitHub Release 页面</button></div>
    <div class="upd-prog-wrap" id="appUpdProgWrap" hidden>
      <div class="upd-prog-head"><span id="appUpdStage">正在准备下载…</span><span id="appUpdPct">0%</span></div>
      <div class="upd-prog-track"><div class="upd-prog-bar" id="appUpdBar"></div></div>
    </div>
    <div class="upd-err" id="appUpdErr" hidden></div>
  `;
  openModal({
    title: `发现新版本 v${info.latest_version}`,
    sub: `Evanone Connect 软件更新 · 当前 v${info.current_version}`,
    body,
    buttons: [
      { label: "暂不更新", cls: "btn", onClick: () => { if (!appUpdating) closeModal(); } },
      { label: "立即更新", cls: "btn grad", onClick: () => beginSelfUpdate(info) },
    ],
  });
  appUpdateModalOpen = true;
  $("#appUpdGhLink").addEventListener("click", () => openExternalUrl(info.release_page_url));
}

async function beginSelfUpdate(info) {
  if (appUpdating) return;
  appUpdating = true;
  appUpdateModalOpen = true;
  const footBtns = $$("#modalFoot button");
  const primaryBtn = footBtns[footBtns.length - 1];
  footBtns.forEach((b) => { b.disabled = true; });
  if (primaryBtn) primaryBtn.textContent = "正在更新…";
  $("#appUpdProgWrap").hidden = false;
  $("#appUpdErr").hidden = true;
  $("#appUpdStage").textContent = "正在启动更新任务…";
  $("#appUpdPct").textContent = "0%";
  $("#appUpdBar").style.width = "0%";

  const fail = (msg) => {
    appUpdating = false;
    clearInterval(appUpdatePollTimer);
    appUpdatePollTimer = null;
    $("#appUpdStage").textContent = "自动更新未完成（可重试或手动下载）";
    const errBox = $("#appUpdErr");
    if (errBox) {
      errBox.hidden = false;
      errBox.textContent = cleanErrText(msg);
    }
    const fbtns = $$("#modalFoot button");
    fbtns.forEach((b) => { b.disabled = false; });
    if (fbtns.length) fbtns[fbtns.length - 1].textContent = "重试更新";
  };

  try {
    await invoke("start_app_update");
  } catch (e) {
    fail(e);
    return;
  }

  clearInterval(appUpdatePollTimer);
  appUpdatePollTimer = setInterval(async () => {
    try {
      const p = await invoke("get_app_update_progress");
      if (!p || !document.getElementById("appUpdProgWrap")) return;
      const pct = Math.max(0, Math.min(100, Number(p.percent || 0)));
      $("#appUpdStage").textContent = p.stage || "正在处理…";
      $("#appUpdPct").textContent = `${Math.round(pct)}%`;
      $("#appUpdBar").style.width = `${pct}%`;
      if (p.status === "error") fail(p.message || "未知错误");
    } catch (e) {
      /* 应用退出重启瞬间轮询失败属正常，忽略即可 */
    }
  }, 400);
}

function initAppVersion() {
  const btn = $("#appVersionBtn");
  if (!btn) return;
  btn.addEventListener("click", () => {
    if (appUpdating) return;
    if (appLatestInfo && appLatestInfo.update_available) openAppUpdateModal(appLatestInfo);
    else checkAppUpdateNow(true);
  });
  // 启动后延迟后台静默检查，避免与首屏加载争抢；发现新版本自动弹窗
  setTimeout(() => { checkAppUpdateNow(false); }, 1500);
}

/* ---------------- 统一运行错误弹窗（独立于 #overlay，可叠加显示） ---------------- */

let errorQueue = [];
let errorModalOpen = false;
let currentErrorItem = null;
let lastErrorFingerprint = "";
let lastErrorAt = 0;
let errorModalBound = false;
const reportedTaskErrors = new Set();

function cleanErrText(v) {
  let s = String(v ?? "").replace(/^Error:\s*/, "").replace(/^Uncaught\s+(?:Error:\s*)?/, "").trim();
  // 防止错误堆栈或 URL 中意外带出完整 Key
  s = s.replace(/\bsk-[A-Za-z0-9_-]{20,}\b/g, (m) => m.slice(0, 5) + "••••••" + m.slice(-4));
  return s || "未知错误（未返回具体原因）";
}

function defaultErrorHint(raw) {
  const s = String(raw || "").toLowerCase();
  if (/timeout|timed out|超时|econn|enotfound|network|dns|ssl|tls/.test(s)) {
    return "网络请求未成功：请检查网络连接与系统代理设置；安装任务可返回弹窗勾选「国内镜像加速」后重试。";
  }
  if (/devenv|正在运行|占用|锁定|in use|locked|another process/.test(s)) {
    return "目标程序或宿主编辑器正在运行导致文件被占用：请先完全关闭对应软件（Visual Studio 插件需关闭所有 devenv.exe 窗口）后重试。";
  }
  if (/拒绝访问|denied|os error 5|权限|administrator|elevat/.test(s)) {
    return "权限不足：请关闭安全软件拦截提示后重试，或在系统弹出的 UAC 确认框中点击「是」允许授权。";
  }
  if (/json|toml|yaml/.test(s)) {
    return "配置文件或自定义规则内容格式不合法：请根据报错位置检查括号、引号与逗号；已有原配置不会被破坏，可在「导入记录」中回滚。";
  }
  if (/路径|目录|path|directory|not found|找不到/.test(s)) {
    return "路径或目录不可用：请确认填写的安装目录/写入路径为有效绝对路径，且磁盘空间充足、目录未被占用。";
  }
  return "可先点击「复制错误详情」保存完整报错，稍后重试一次；若反复出现，可将复制的详情用于反馈排查。";
}

function formatHms(ts) {
  const d = new Date(ts || Date.now());
  const p = (n) => String(n).padStart(2, "0");
  return `${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`;
}

function showErrorModal(opts) {
  try {
    const o = typeof opts === "string" ? { message: opts } : (opts || {});
    const message = cleanErrText(o.message || o.error || "");
    const title = String(o.title || "运行出错");
    const context = o.context ? String(o.context) : "";
    const fp = `${title}|${context}|${message}`;
    const now = Date.now();
    if (fp === lastErrorFingerprint && now - lastErrorAt < 5000) return;
    lastErrorFingerprint = fp;
    lastErrorAt = now;

    const logs = Array.isArray(o.logs)
      ? o.logs.map(cleanErrText).filter(Boolean).slice(-30)
      : (o.logs ? cleanErrText(o.logs).split("\n").filter(Boolean).slice(-30) : []);
    const item = {
      title,
      context,
      sub: o.sub || (context ? `${context} · 操作未完成` : "操作未完成，请查看下方错误原因与处理建议"),
      message,
      hint: o.hint !== undefined ? String(o.hint || "") : defaultErrorHint(message),
      logs,
      time: now,
      actions: Array.isArray(o.actions) ? o.actions : [],
    };
    item.fullText = [
      `【${item.title}】`,
      context ? `对象：${context}` : "",
      `时间：${formatHms(item.time)}`,
      `错误详情：\n${item.message}`,
      item.hint ? `处理建议：\n${item.hint}` : "",
      item.logs.length ? `相关日志：\n${item.logs.join("\n")}` : "",
    ].filter(Boolean).join("\n");

    if (errorModalOpen && currentErrorItem) {
      if (currentErrorItem.message === message && currentErrorItem.title === title) return;
      if (errorQueue.some((q) => q.message === message && q.title === title)) return;
      if (errorQueue.length < 5) errorQueue.push(item);
      return;
    }
    renderErrorModalItem(item);
  } catch (err) {
    console.error("showErrorModal failed:", err);
  }
}

async function copyErrorDetails(text) {
  const legacyCopy = () => {
    try {
      const ta = document.createElement("textarea");
      ta.value = text;
      ta.style.cssText = "position:fixed;left:-9999px;top:0;opacity:0;";
      document.body.appendChild(ta);
      ta.focus();
      ta.select();
      const ok = document.execCommand("copy");
      document.body.removeChild(ta);
      return !!ok;
    } catch (e) { return false; }
  };
  try {
    if (navigator.clipboard && navigator.clipboard.writeText) {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch (e) { /* 退回传统复制方式 */ }
  return legacyCopy();
}

function renderErrorModalItem(item) {
  currentErrorItem = item;
  errorModalOpen = true;
  $("#errModalTitle").textContent = item.title;
  $("#errModalSub").textContent = item.sub;
  let h = '<div class="err-tag-row">';
  if (item.context) h += `<span class="err-tag">${esc(item.context)}</span>`;
  h += `<span class="err-tag">发生时间 ${esc(formatHms(item.time))}</span></div>`;
  h += '<div class="err-msg-label">错误详情（可复制用于排查）</div>';
  h += `<pre class="err-msg-box" id="errModalMsg">${esc(item.message)}</pre>`;
  if (item.hint) h += `<div class="err-hint-box"><strong>处理建议：</strong>\n${esc(item.hint)}</div>`;
  if (item.logs.length) {
    h += `<details class="err-logs-details"><summary>查看相关日志（最近 ${item.logs.length} 行）</summary><pre class="err-logs-pre">${esc(item.logs.join("\n"))}</pre></details>`;
  }
  $("#errModalBody").innerHTML = h;
  $("#errModalBody").scrollTop = 0;

  const foot = $("#errModalFoot");
  foot.innerHTML = '<div class="foot-left"><button type="button" class="btn" id="errCopyBtn">复制错误详情</button></div><div class="foot-right" id="errFootActions"></div>';
  $("#errCopyBtn").addEventListener("click", async () => {
    const ok = await copyErrorDetails(item.fullText);
    const btn = $("#errCopyBtn");
    if (ok) {
      if (btn) { btn.textContent = "已复制到剪贴板"; setTimeout(() => { if (document.contains(btn)) btn.textContent = "复制错误详情"; }, 1800); }
      toast("错误详情已复制到剪贴板");
    } else {
      toast("自动复制失败，请手动选中错误详情文本复制");
    }
  });
  const right = $("#errFootActions");
  for (const a of item.actions) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = a.cls || "btn";
    b.textContent = a.label;
    b.addEventListener("click", () => {
      errorQueue = [];
      closeErrorModal(false);
      try { if (typeof a.onClick === "function") a.onClick(); } catch (e) { console.error(e); }
    });
    right.appendChild(b);
  }
  const okBtn = document.createElement("button");
  okBtn.type = "button";
  okBtn.className = "btn grad";
  okBtn.id = "errOkBtn";
  okBtn.textContent = "我知道了";
  okBtn.addEventListener("click", () => closeErrorModal(true));
  right.appendChild(okBtn);

  $("#errorOverlay").hidden = false;
  setTimeout(() => { try { okBtn.focus(); } catch (e) {} }, 0);
}

function closeErrorModal(advance = true) {
  if (advance && errorQueue.length) {
    renderErrorModalItem(errorQueue.shift());
    return;
  }
  errorModalOpen = false;
  currentErrorItem = null;
  const ov = $("#errorOverlay");
  if (ov) ov.hidden = true;
}

function initErrorModal() {
  if (errorModalBound || !$("#errorOverlay")) return;
  errorModalBound = true;
  $("#errModalClose").addEventListener("click", () => closeErrorModal(true));
  $("#errorOverlay").addEventListener("click", (e) => {
    if (e.target === $("#errorOverlay")) closeErrorModal(true);
  });
  // 捕获阶段拦截 Escape：错误弹窗打开时绝不连带关闭底层的安装/导入弹窗（即使 busy=true）
  window.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && errorModalOpen) {
      e.preventDefault();
      e.stopImmediatePropagation();
      closeErrorModal(true);
    }
  }, true);
  window.addEventListener("error", (ev) => {
    const msg = ev && ev.message ? ev.message : "";
    if (!msg || /ResizeObserver loop/i.test(msg)) return;
    const loc = ev && ev.filename ? `\n位置：${ev.filename}:${ev.lineno || 0}:${ev.colno || 0}` : "";
    showErrorModal({ title: "运行异常", sub: "程序遇到未预期的脚本错误，已尝试隔离本次异常", message: msg + loc });
  });
  window.addEventListener("unhandledrejection", (ev) => {
    const r = ev && ev.reason;
    showErrorModal({ title: "后台运行异常", sub: "一项异步操作发生未捕获错误，其余功能可继续使用", message: r && r.stack ? r.stack : r });
    if (ev && ev.preventDefault) ev.preventDefault();
  });
}
initErrorModal();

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
  const badPlans = plans.filter((p) => !p.ok);
  if (badPlans.length) {
    showErrorModal({
      title: badPlans.length === plans.length ? "无法生成写入预览" : "部分应用无法生成预览",
      context: `成功 ${okPlans.length} / 共 ${plans.length} 个`,
      message: badPlans.map((p) => `${p.name}：${cleanErrText(p.error || "无法生成配置")}`).join("\n"),
      hint: "常见原因：目标文件已损坏（不是合法 JSON/TOML/YAML）、自定义写入规则语法错误。损坏文件不会被强行覆盖；可取消自定义规则或修正配置文件后重试。",
    });
  }
}

function showResult(res, title = "导入结果") {
  const results = Array.isArray(res.results) ? res.results : [];
  const ok = results.filter((r) => r.ok).length;
  const total = results.length;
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
  openModal({ title, sub, body: results.map(resHtml).join(""), buttons });
  const fails = results.filter((r) => !r.ok);
  if (fails.length) {
    const isRb = title === "回滚结果";
    showErrorModal({
      title: isRb ? "部分回滚失败" : "部分应用写入失败",
      context: `成功 ${ok} / 共 ${total} 个`,
      message: fails.map((r) => `${r.name}：${cleanErrText(r.message || "写入失败")}` + ((r.details || []).length ? "\n" + r.details.map(cleanErrText).join("\n") : "")).join("\n\n"),
      hint: isRb
        ? "部分文件未能自动恢复，可在「导入记录」中稍后重试回滚；原始备份仍保存在本机 backups 目录中。"
        : "已成功的应用配置已写入并完成自动备份；失败的应用未覆盖残缺内容。可关闭本提示后在「导入结果」弹窗中点击「回滚本次导入」撤销本次事务，修正报错原因后重新导入。",
      actions: !isRb && res.can_rollback && res.tx_id
        ? [{ label: "回滚本次导入", cls: "btn danger", onClick: () => rollback(res.tx_id) }]
        : [],
    });
  }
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
    showErrorModal({
      title: "生成配置预览失败",
      context: `已选 ${selected.size} 个应用`,
      message: e,
      hint: "预览阶段尚未写入或修改任何文件。请检查接口地址、模型映射与自定义写入规则配置是否正确后重试。",
    });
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
    closeModal();
    showErrorModal({
      title: "写入配置失败",
      context: `目标：${Array.from(selected).join(", ")}`,
      message: e,
      hint: "本次导入异常已中止。请检查目标文件是否被占用、格式是否损坏或磁盘权限是否受限；如部分文件已写入，可在左侧「导入记录」中点击最新一条记录的「回滚」恢复原状。",
    });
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
    showErrorModal({
      title: "回滚失败",
      context: `导入事务 ${tx}`,
      message: e,
      hint: "备份文件仍保留在本机备份目录中，可稍后重试回滚，或检查目标文件是否正被其他程序锁定。",
    });
  }
  setBusy(false);
}

/* ---------------- 官网跳转（EvanOne 聚合接入点） ---------------- */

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
    showErrorModal({ title: "无法打开默认浏览器", context: currentSiteUrl(), message: e });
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
  ["{{codex_wire_api}}", "Codex 协议"],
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
      showErrorModal({
        title: "自定义规则校验未通过",
        context: st.name,
        message: check.error || "写入预览存在错误，请先修正再保存",
        hint: "保存前已自动拦截：本次非法内容未写入任何文件，也未覆盖已保存的规则。请检查路径是否填写、JSON/TOML/YAML 语法是否正确。",
      });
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
    showErrorModal({ title: "保存自定义写入规则失败", context: st.name, message: e });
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
    showErrorModal({ title: "恢复默认适配器失败", context: st.name, message: e });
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
      <div class="ov-logo-box"><img src="assets/logos/${esc(t.logo || APP_LOGOS[id] || "claude_code.svg")}" alt="" /></div>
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
        showErrorModal({ title: "重新载入模板失败", context: t.name, message: e });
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
    showErrorModal({ title: "读取默认配置模板失败", context: t.name, message: e });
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
    showErrorModal({ title: "读取导入记录失败", context: "导入记录面板", message: e });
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
  initErrorModal();
  try {
    settings = await invoke("load_settings");
  } catch (e) {
    settings = null;
    showErrorModal({
      title: "读取本机设置失败",
      sub: "已临时使用默认设置启动，原有配置文件未被删除",
      message: e,
      hint: "若 settings.json 内容损坏，可前往 %APPDATA%\\com.evanone.connect\\ 检查或备份后删除该文件再重启本工具。",
    });
  }
  if (!settings) settings = { ...FALLBACK_SETTINGS };
  disabledModels = new Set(settings.disabled_models || []);
  fillSettings(settings);
  setMode(["account", "manual", "thirdparty"].includes(settings.login_mode) ? settings.login_mode : "manual", true);
  renderModels();

  try {
    const list = await invoke("list_provider_presets");
    if (Array.isArray(list)) providerPresets = list;
  } catch (e) {
    providerPresets = [];
    toast("载入第三方模板列表失败：" + cleanErrText(e).split("\n")[0]);
  }
  tpSelectedPreset = settings.thirdparty_preset || "";
  renderPresetLibrary();
  if (tpSelectedPreset) renderPresetMeta(providerPresets.find((p) => p.id === tpSelectedPreset));

  try {
    targets = await invoke("detect_targets");
  } catch (e) {
    targets = [];
    showErrorModal({ title: "本机应用检测失败", message: e, hint: "目标应用列表暂时为空。可稍后切换到「目标应用」页重试检测，或重启本工具。" });
  }
  selected = new Set(targets.filter((t) => t.supported && t.installed).map((t) => t.id));
  renderTargets();
  refreshTargetVersions(false);

  try {
    const info = await invoke("app_info");
    const chip = $("#homeChip");
    if (info && info.home) {
      chip.textContent = "主目录 " + info.home;
      chip.title = "配置主目录：" + info.home + "\n备份与设置：" + info.data_dir;
    }
    if (info && info.version) {
      appCurVer = String(info.version);
      applyAppVersionBadge(appLatestInfo);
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
  const groupSel = $("#targetGroupFilter");
  if (groupSel) groupSel.addEventListener("change", () => {
    targetGroupFilter = groupSel.value || "all";
    applyTargetFilter();
  });
  $("#refreshVersions").addEventListener("click", () => { refreshTargetVersions(true); });
  $("#selectInstalled").addEventListener("click", () => {
    let skipped = 0;
    for (const t of targets) {
      if (t.supported && t.installed) {
        if (isKeylessTarget(t)) skipped++;
        else selected.add(t.id);
      }
    }
    renderTargets();
    if (skipped > 0) toast(`已勾选已安装的支持写 Key 版本（跳过 ${skipped} 个仅官方账号登录的版本）`);
  });
  $("#clearTargets").addEventListener("click", () => {
    selected.clear();
    renderTargets();
  });
  $("#fetchModelsBtn").addEventListener("click", () => fetchModels(false));
  $("#key").addEventListener("input", () => {
    updateActionState();
    scheduleSave();
    scheduleAutoFetchModels();
  });
  $("#toggleKey").addEventListener("click", () => {
    const el = $("#key");
    const show = el.type === "password";
    el.type = show ? "text" : "password";
    $("#toggleKey").textContent = show ? "隐藏" : "显示";
  });
  $("#rememberKey").addEventListener("change", () => {
    if ($("#tpRememberKey")) $("#tpRememberKey").checked = $("#rememberKey").checked;
    scheduleSave();
  });
  bindConnectionInputs();
  for (const id of ADV_FIELDS) {
    const el = document.getElementById(id);
    if (el) el.addEventListener("input", scheduleSave);
  }
  refreshSiteLabel();
  $("#siteBase").addEventListener("input", refreshSiteLabel);
  document.addEventListener("click", (e) => {
    const ext = e.target.closest("[data-open-external]");
    if (ext) {
      e.stopPropagation();
      openExternalUrl(ext.getAttribute("data-open-external") || "");
      return;
    }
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
  startGlobalToolTaskWatch();
  initAppVersion();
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


/* ---------------- 第三方站点模板库与接口地址同步 ---------------- */

function deriveAnthropicBase(openaiUrl) {
  let b = String(openaiUrl || "").trim().replace(/\/+$/, "");
  if (!b) return "";
  for (const suf of ["/chat/completions", "/responses", "/messages"]) {
    if (b.toLowerCase().endsWith(suf)) b = b.slice(0, b.length - suf.length).replace(/\/+$/, "");
  }
  if (b.endsWith("/v1")) b = b.slice(0, -3);
  return b;
}

function clearPresetHighlightForManualUrl() {
  tpSelectedPreset = "";
  if (settings) settings.thirdparty_preset = "";
  $$("#tpPresetGrid .tp-card").forEach((c) => c.classList.toggle("on", false));
}

function bindConnectionInputs() {
  const groups = [
    { ids: ["baseOpenai", "mBaseOpenai", "tpBaseOpenai"], key: "base_openai", url: true },
    { ids: ["baseAnthropic", "mBaseAnthropic", "tpBaseAnthropic"], key: "base_anthropic", url: true },
    { ids: ["providerName", "tpProviderName"], key: "provider_name", url: false },
    { ids: ["modelsUrl", "tpModelsUrl"], key: "models_url", url: false },
  ];
  for (const g of groups) {
    for (const id of g.ids) {
      const el = document.getElementById(id);
      if (!el) continue;
      el.addEventListener("input", () => {
        setVals(g.ids, el.value);
        if (settings) settings[g.key] = el.value.trim();
        if (g.url) clearPresetHighlightForManualUrl();
        scheduleSave();
        updateActionState();
      });
    }
  }
  const wireIds = ["codexWireApi", "tpWireApi"];
  const onWire = (src) => {
    const v = src.value === "chat" ? "chat" : "responses";
    setVals(wireIds, v);
    if (settings) settings.codex_wire_api = v;
    scheduleSave();
  };
  wireIds.forEach((id) => {
    const el = document.getElementById(id);
    if (!el) return;
    el.addEventListener("change", (e) => onWire(e.target));
    el.addEventListener("input", (e) => onWire(e.target));
  });

  const doDerive = () => {
    const d = deriveAnthropicBase($("#baseOpenai").value);
    if (!d) { toast("请先填写 OpenAI 接口地址"); return; }
    setVals(["baseAnthropic", "mBaseAnthropic", "tpBaseAnthropic"], d);
    if (settings) settings.base_anthropic = d;
    scheduleSave();
    toast("已推导 Anthropic 接口地址：" + d);
  };
  $("#mDeriveAnthropic").addEventListener("click", doDerive);
  $("#tpDeriveAnthropic").addEventListener("click", doDerive);

  $("#mResetEvanone").addEventListener("click", () => {
    if (!settings) settings = { ...FALLBACK_SETTINGS };
    settings.base_anthropic = "https://api.evanone.com";
    settings.base_openai = "https://api.evanone.com/v1";
    settings.provider_name = "Evanone";
    settings.models_url = "";
    settings.api_format = "openai";
    settings.codex_wire_api = "responses";
    settings.thirdparty_preset = "";
    tpSelectedPreset = "";
    setVals(["baseAnthropic", "mBaseAnthropic", "tpBaseAnthropic"], settings.base_anthropic);
    setVals(["baseOpenai", "mBaseOpenai", "tpBaseOpenai"], settings.base_openai);
    setVals(["providerName", "tpProviderName"], settings.provider_name);
    setVals(["modelsUrl", "tpModelsUrl"], "");
    setVals(["codexWireApi", "tpWireApi"], "responses");
    renderPresetLibrary();
    renderPresetMeta(null);
    scheduleSave();
    toast("已恢复 evanone 本站默认接口地址");
  });

  $("#tpKey").addEventListener("input", () => {
    updateActionState();
    scheduleSave();
    scheduleAutoFetchModels();
  });
  $("#toggleTpKey").addEventListener("click", () => {
    const el = $("#tpKey");
    const show = el.type === "password";
    el.type = show ? "text" : "password";
    $("#toggleTpKey").textContent = show ? "隐藏" : "显示";
  });
  $("#tpRememberKey").addEventListener("change", () => {
    $("#rememberKey").checked = $("#tpRememberKey").checked;
    scheduleSave();
  });
  $("#tpFetchModelsBtn").addEventListener("click", () => fetchModels(false));
  $("#tpOpenSiteBtn").addEventListener("click", () => {
    const u = $("#tpOpenSiteBtn").dataset.url || "";
    openExternalUrl(u);
  });
}

async function openExternalUrl(url) {
  const u = String(url || "").trim();
  if (!/^https?:\/\//i.test(u)) {
    toast("链接不合法（只允许 http / https）");
    return;
  }
  try {
    await invoke("open_external", { url: u });
  } catch (e) {
    showErrorModal({ title: "打开外部链接失败", context: url, message: e });
  }
}

function renderPresetLibrary() {
  const catBar = $("#tpCatBar");
  const grid = $("#tpPresetGrid");
  if (!catBar || !grid) return;
  const cats = [{ key: "all", label: "全部" }];
  const seen = new Set(["all"]);
  for (const p of providerPresets) {
    if (!seen.has(p.category)) {
      seen.add(p.category);
      cats.push({ key: p.category, label: p.category_label || p.category });
    }
  }
  catBar.innerHTML = cats
    .map((c) => `<button type="button" class="chip-btn tp-cat-btn${tpCategory === c.key ? " on" : ""}" data-tpcat="${esc(c.key)}">${esc(c.label)}</button>`)
    .join("");
  $$(".tp-cat-btn", catBar).forEach((b) =>
    b.addEventListener("click", () => {
      tpCategory = b.dataset.tpcat || "all";
      renderPresetLibrary();
    })
  );

  const list = providerPresets.filter((p) => tpCategory === "all" || p.category === tpCategory);
  grid.innerHTML = list.length
    ? list
        .map((p) => {
          const m0 = (p.model_list && p.model_list[0]) || p.codex_model || p.claude_model || "自定义模型";
          return `<button type="button" class="tp-card${tpSelectedPreset === p.id ? " on" : ""}" data-pid="${esc(p.id)}" title="${esc(p.note || p.name)}">
            <div class="tp-card-top"><span class="tp-card-name">${esc(p.name)}</span><span class="tp-card-tag">${esc(p.region_tag || p.category_label || "")}</span></div>
            <div class="tp-card-meta">${esc(p.protocol_label || "OpenAI 兼容")}</div>
            <div class="tp-card-models">${esc(m0)}</div>
          </button>`;
        })
        .join("")
    : '<div class="models-empty">未加载到预设模板（后端 list_provider_presets 未返回数据），仍可在下方直接填写地址与 Key。</div>';
  $$(".tp-card", grid).forEach((b) => b.addEventListener("click", () => applyProviderPreset(b.dataset.pid)));
  const cnt = $("#tpPresetCount");
  if (cnt) cnt.textContent = `${providerPresets.length} 个模板`;
}

function renderPresetMeta(p) {
  const openBtn = $("#tpOpenSiteBtn");
  if (!p) {
    $("#tpSelectedTitle").textContent = "自定义第三方接入参数";
    $("#tpSelectedSub").textContent = "直接填写接口地址、Codex 协议与 API Key；点击上方模板卡片可一键填入推荐配置。";
    $("#tpPresetNote").textContent = "提示：Codex 26.901+ 官方已移除 wire_api = chat 支持；纯 Chat 上游模板若选 chat 仅建议在支持 chat 的旧版 Codex CLI 中使用。";
    openBtn.hidden = true;
    openBtn.dataset.url = "";
    return;
  }
  $("#tpSelectedTitle").textContent = p.name;
  const modelsTxt = (p.model_list || []).slice(0, 4).join("、");
  $("#tpSelectedSub").textContent = `${p.category_label} · ${p.protocol_label} · Codex 协议 ${p.wire_api}${modelsTxt ? " · 预置模型：" + modelsTxt : ""}`;
  const wireNote = p.wire_api === "chat"
    ? "\n注意：该模板 Codex 使用 wire_api = chat。新版 Codex（26.901+）已移除 chat 支持，请确认目标 Codex 版本兼容，或在下拉框改为 responses。"
    : "";
  $("#tpPresetNote").textContent = (p.note || "") + wireNote + "\nKey 输入提示：" + (p.key_placeholder || "sk-...") + (modelsTxt ? "；推荐模型：" + modelsTxt : "");
  const url = p.api_key_url || p.website_url || "";
  openBtn.hidden = !url;
  openBtn.dataset.url = url;
}

function applyProviderPreset(id, silent = false) {
  const p = providerPresets.find((x) => x.id === id);
  if (!p) {
    if (!silent) toast("模板尚未加载完成，请稍候再试");
    return;
  }
  if (!settings) settings = { ...FALLBACK_SETTINGS };
  tpSelectedPreset = p.id;
  const openAiBase = p.base_openai || "";
  const anthBase = p.base_anthropic || deriveAnthropicBase(openAiBase);
  const modelsUrl = p.models_url || "";
  const wire = p.wire_api === "chat" ? "chat" : "responses";

  settings.provider_name = p.name || p.id;
  settings.base_openai = openAiBase || "https://api.evanone.com/v1";
  settings.base_anthropic = anthBase || "https://api.evanone.com";
  settings.models_url = modelsUrl;
  settings.api_format = p.api_format || "openai";
  settings.codex_wire_api = wire;
  settings.thirdparty_preset = p.id;

  setVals(["providerName", "tpProviderName"], settings.provider_name);
  setVals(["baseOpenai", "mBaseOpenai", "tpBaseOpenai"], settings.base_openai);
  setVals(["baseAnthropic", "mBaseAnthropic", "tpBaseAnthropic"], settings.base_anthropic);
  setVals(["modelsUrl", "tpModelsUrl"], settings.models_url);
  setVals(["codexWireApi", "tpWireApi"], wire);
  $("#claudeModel").value = p.claude_model || "";
  $("#claudeSonnet").value = p.claude_sonnet || p.claude_model || "";
  $("#claudeOpus").value = p.claude_opus || "";
  $("#claudeHaiku").value = p.claude_haiku || "";
  $("#codexModel").value = p.codex_model || "";
  $("#geminiModel").value = p.gemini_model || "";
  if (p.key_placeholder && !$("#tpKey").value.trim()) $("#tpKey").placeholder = "粘贴 Key（如 " + p.key_placeholder + "）";

  // 预置常用模型作为兜底；填入 Key 后拉取真实列表会覆盖它
  settings.models = Array.isArray(p.model_list) ? Array.from(new Set(p.model_list)) : [];
  disabledModels = new Set();
  settings.disabled_models = [];
  renderModels(settings.models.length ? { source: "模板预置常用模型" } : undefined);

  renderPresetLibrary();
  renderPresetMeta(p);
  scheduleSave();
  updateActionState();
  if (!silent) toast(`已应用「${p.name}」模板` + (effectiveKey() ? "，正在拉取最新模型…" : "，请粘贴 API Key"));
  if (effectiveKey()) fetchModels(true);
}

/* ---------------- 四按钮独立版本卡片：安装 / 更新 / 卸载 / 打开本地路径 ---------------- */

function isKeylessTarget(t) {
  return !!(t && (t.id === "codebuddy_vs" || t.id === "grok_bot" || t.edition_id === "vs_ext"));
}

function taskMatchesCard(task, t) {
  if (!task || !t) return false;
  if (t.app_id && t.edition_id) return task.app_id === t.app_id && task.edition_id === t.edition_id;
  return task.app_id === t.id;
}

function runningTaskForCard(t) {
  return toolTasks.find((x) => x.status === "running" && taskMatchesCard(x, t)) || null;
}

function cardIdForTask(snap) {
  if (!snap) return "";
  const t = targets.find((x) => (snap.app_id && snap.edition_id && x.app_id === snap.app_id && x.edition_id === snap.edition_id) || (!x.app_id && x.id === snap.app_id));
  return t ? t.id : "";
}

function fmtVerLabel(v) {
  const t = String(v || "").trim();
  if (!t) return "";
  return /^\d/.test(t) ? "v" + t : t;
}

function cardVersionInnerHtml(t) {
  if (!t || !t.installed) return "";
  const v = targetVersions.get(t.id);
  const parts = [];
  if (v && v.local_version) {
    parts.push(`<span class="t-ver-cur" title="当前已安装版本">${esc(fmtVerLabel(v.local_version))}</span>`);
  }
  if (v && v.update_available && v.latest_version) {
    parts.push(`<span class="t-ver-new" title="发现官方新版本，点击「更新」升级">有新版本 ${esc(fmtVerLabel(v.latest_version))}</span>`);
  } else if (v && v.local_version && v.latest_checked) {
    return `<span class="t-ver-cur" title="当前已安装版本（官方最新 ${esc(fmtVerLabel(v.latest_version) || v.local_version)}）">${esc(fmtVerLabel(v.local_version))}</span>`;
  }
  if (parts.length) return parts.join("");
  if (verProbeLoading) return '<span class="t-ver-dim">版本查询中…</span>';
  return '<span class="t-ver-dim">版本号暂未获取</span>';
}

function updateDetectInfoText() {
  const el = $("#detectInfo");
  if (!el) return;
  const supported = targets.filter((x) => x.supported);
  const installed = supported.filter((x) => x.installed).length;
  const updCount = supported.filter((x) => x.installed && (targetVersions.get(x.id) || {}).update_available).length;
  const base = installed
    ? `共 ${supported.length} 个独立版本 · 本机已安装 ${installed} 个版本`
    : `共 ${supported.length} 个独立版本 · 本机未检测到已安装应用`;
  const updTxt = updCount > 0 ? ` · ${updCount} 个有新版本可更新` : "";
  el.textContent = base + updTxt + (installed ? "（点「刷新版本」可重查官方最新版）" : "");
}

function refreshCardVersionDom(cid) {
  const item = targetVersions.get(cid);
  const t = targets.find((x) => x.id === cid);
  const card = document.querySelector(`#targets .target[data-id="${cid}"]`);
  if (!card || !t) return;
  const vr = card.querySelector(".t-ver-row");
  if (vr) vr.innerHTML = cardVersionInnerHtml(t);
  const ub = card.querySelector(".t-update");
  if (ub && t.installed && !ub.disabled && item) {
    const hasNew = !!(item.update_available && item.latest_version);
    ub.classList.toggle("has-new", hasNew);
    ub.title = hasNew
      ? `有新版本 ${fmtVerLabel(item.latest_version)}（当前 ${item.local_version ? fmtVerLabel(item.local_version) : "版本未知"}），点击无感更新`
      : "无感更新此独立版本到官方最新版";
  }
}

function applyTargetVersions(list, reqAt) {
  if (!Array.isArray(list)) return;
  for (const item of list) {
    if (!item || !item.id) continue;
    // 该卡片在本次探测发起后又完成了安装/更新/卸载：旧快照不能覆盖新结果
    if (reqAt && (cardVerTouchedAt.get(item.id) || 0) > reqAt) continue;
    const exp = cardVerExpect.get(item.id);
    if (exp) {
      if (Date.now() - exp.at > 15000) {
        cardVerExpect.delete(item.id);
      } else if (exp.uninstall) {
        if (item.installed) continue;
        cardVerExpect.delete(item.id);
      } else if (exp.ver) {
        const lv = normLocalVer(item.local_version || "");
        if (!lv || (lv !== exp.ver && compareLocalVer(lv, exp.ver) < 0)) {
          const cur = targetVersions.get(item.id);
          if (cur) cur.update_available = false;
          refreshCardVersionDom(item.id);
          continue;
        }
        cardVerExpect.delete(item.id);
      }
    }
    targetVersions.set(item.id, item);
    const t = targets.find((x) => x.id === item.id);
    if (t) t.installed = !!item.installed;
    refreshCardVersionDom(item.id);
  }
  updateDetectInfoText();
}

function normLocalVer(v) {
  const t = String(v || "").trim();
  return /^[vV]\d/.test(t) ? t.slice(1).trim() : t;
}

function compareLocalVer(a, b) {
  const pa = String(a || "").split("-")[0].split(".").map((x) => parseInt(x, 10) || 0);
  const pb = String(b || "").split("-")[0].split(".").map((x) => parseInt(x, 10) || 0);
  const n = Math.max(pa.length, pb.length);
  for (let i = 0; i < n; i++) {
    const d = (pa[i] || 0) - (pb[i] || 0);
    if (d !== 0) return d < 0 ? -1 : 1;
  }
  return 0;
}

// 任务一完成就用后端 version_after 立即刷新卡片版本号，零等待；随后再由定向探测精确校准 update_available
function applyTaskVersionImmediately(snap) {
  if (!snap || snap.status !== "done") return;
  const cid = cardIdForTask(snap);
  if (!cid) return;
  cardVerTouchedAt.set(cid, Date.now());
  const tCard = targets.find((x) => x.id === cid);
  const prev = targetVersions.get(cid) || {};
  if (snap.mode === "uninstall") {
    cardVerExpect.set(cid, { uninstall: true, at: Date.now() });
    if (tCard) tCard.installed = false;
    targetVersions.set(cid, {
      id: cid, installed: false, local_version: "",
      latest_version: prev.latest_version || "", update_available: false, latest_checked: !!prev.latest_checked,
    });
    return;
  }
  const nv = normLocalVer(snap.version_after || "");
  if (!nv) return;
  cardVerExpect.set(cid, { ver: nv, at: Date.now() });
  const latest = prev.latest_version || "";
  const sameScheme = latest && String(latest).split(".").length === String(nv).split(".").length;
  const upd = !!(latest && sameScheme && compareLocalVer(latest, nv) > 0);
  if (tCard) tCard.installed = true;
  targetVersions.set(cid, {
    id: cid, installed: true, local_version: nv,
    latest_version: latest, update_available: upd, latest_checked: !!latest || !!prev.latest_checked,
  });
}

// 只探测刚变更的那张卡（复用最新版本缓存、不抢全量刷新锁），毫秒~亚秒级返回
async function probeTargetCardsOnce(cardIds) {
  if (!Array.isArray(cardIds) || !cardIds.length) return;
  const reqAt = Date.now();
  try {
    const list = await invoke("probe_target_versions", { forceLatest: false, cardIds });
    applyTargetVersions(list || [], reqAt);
  } catch (e) { /* 定向复核失败时保留刚更新的 version_after */ }
}

async function refreshTargetVersions(manual) {
  if (verProbeLoading) {
    verProbePending = true;
    return;
  }
  verProbeLoading = true;
  const btn = $("#refreshVersions");
  if (btn) {
    btn.disabled = true;
    btn.classList.add("loading");
    btn.textContent = "查询中…";
  }
  // 让尚未有版本号的已安装卡进入「查询中」提示，已有版本保持显示不闪烁
  for (const t of targets.filter((x) => x.installed && !targetVersions.has(x.id))) {
    const vr = document.querySelector(`#targets .target[data-id="${t.id}"] .t-ver-row`);
    if (vr) vr.innerHTML = cardVersionInnerHtml(t);
  }
  try {
    const reqAt = Date.now();
    const list = await invoke("probe_target_versions", { forceLatest: !!manual });
    verProbeLastAt = Date.now();
    applyTargetVersions(list || [], reqAt);
    if (manual) {
      const ups = (list || []).filter((x) => x && x.installed && x.update_available).length;
      toast(ups > 0 ? `版本检查完成：${ups} 个已安装应用有新版本可更新` : "版本检查完成：已安装应用均为最新版本");
    }
  } catch (e) {
    for (const t of targets.filter((x) => x.installed && !targetVersions.has(x.id))) {
      const vr = document.querySelector(`#targets .target[data-id="${t.id}"] .t-ver-row`);
      if (vr) vr.innerHTML = '<span class="t-ver-dim">版本号暂未获取</span>';
    }
    if (manual) {
      showErrorModal({
        title: "检查新版本失败",
        context: "刷新应用版本",
        message: e,
        hint: "查询官方最新版本需要访问网络（GitHub / npm / 扩展市场等）。请检查网络连接与系统代理后点击「重试」；已探测到的本机版本不受影响。",
        actions: [{ label: "重试检查", cls: "btn grad", onClick: () => refreshTargetVersions(true) }],
      });
    }
  } finally {
    verProbeLoading = false;
    if (btn) {
      btn.disabled = false;
      btn.classList.remove("loading");
      btn.textContent = "刷新版本";
    }
    if (verProbePending) {
      verProbePending = false;
      refreshTargetVersions(false);
    }
  }
}

function toolModeVerb(m) {
  return m === "uninstall" ? "卸载" : m === "update" ? "更新" : "安装";
}

function actBtnHtml(cls, label, show, disabled, title) {
  return `<button type="button" class="t-act ${cls}"${show ? "" : " hidden"}${disabled ? " disabled" : ""} title="${esc(title)}">${esc(label)}</button>`;
}

function toolCardActionsHtml(t) {
  const running = runningTaskForCard(t);
  let h = "";
  if (running) {
    // 运行中：已安装时「安装」隐藏、「更新」禁用；未安装时「安装」显示但禁用；「卸载」与「打开本地路径」均禁用；额外给「查看进度」
    h += actBtnHtml("t-install", "安装", !t.installed, true, "正在执行任务，暂不能重复安装");
    h += actBtnHtml("t-update", "更新", !!t.installed, true, "正在执行任务，请稍候");
    h += actBtnHtml("t-uninstall", "卸载", true, true, "正在执行任务，暂不能卸载");
    h += actBtnHtml("t-open-path", "打开本地路径", true, true, "正在执行任务，请稍候");
    const pct = Math.max(1, Math.round(Number(running.percent || 0)));
    h += `<button type="button" class="t-act t-view-task" title="${esc(toolModeVerb(running.mode))}中（${pct}%）：点击查看实时进度">查看进度</button>`;
    return h;
  }
  if (!t.installed) {
    h += actBtnHtml("t-install", "安装", true, false, "打开安装弹窗，安装此独立版本的最新版");
    h += actBtnHtml("t-update", "更新", false, false, "未安装时无需更新");
    h += actBtnHtml("t-uninstall", "卸载", true, true, "当前未安装此版本");
    h += actBtnHtml("t-open-path", "打开本地路径", true, true, "安装后可打开本地目录");
  } else {
    h += actBtnHtml("t-install", "安装", false, false, "已安装");
    const tv = targetVersions.get(t.id);
    const hasNew = !!(tv && tv.update_available && tv.latest_version);
    const upTip = hasNew
      ? `有新版本 ${fmtVerLabel(tv.latest_version)}（当前 ${tv.local_version ? fmtVerLabel(tv.local_version) : "版本未知"}），点击无感更新`
      : "无感更新此独立版本到官方最新版";
    h += actBtnHtml(hasNew ? "t-update has-new" : "t-update", "更新", true, false, upTip);
    h += actBtnHtml("t-uninstall", "卸载", true, false, "卸载程序本体（保留个人配置与历史）");
    h += actBtnHtml("t-open-path", "打开本地路径", true, false, "在资源管理器中打开安装目录或配置目录");
  }
  return h;
}

function cardRunningProgressHtml(t) {
  const r = runningTaskForCard(t);
  if (!r) {
    const mine = toolTasks.filter((x) => taskMatchesCard(x, t) && (x.status === "error" || x.status === "done"));
    mine.sort((a, b) => Number(b.started_at || 0) - Number(a.started_at || 0));
    const last = mine[0];
    if (last && last.status === "error") {
      return `<button type="button" class="t-fail-strip" title="查看本次${toolModeVerb(last.mode)}失败原因与日志">上次${toolModeVerb(last.mode)}失败 · 点击查看原因</button>`;
    }
    return "";
  }
  const pct = Math.max(1, Math.min(100, Number(r.percent || 0)));
  return `<div class="t-card-progress" data-task="${esc(r.task_id)}"><span class="t-cp-pct">${Math.round(pct)}%</span><div class="t-card-bar"><div class="t-card-bar-fill" style="width:${pct}%"></div></div><span class="t-cp-stage">${esc(r.stage || toolModeVerb(r.mode))}</span></div>`;
}

function openLastFailedTaskForCard(cardId) {
  const t = targets.find((x) => x.id === cardId);
  if (!t) return;
  const mine = toolTasks.filter((x) => taskMatchesCard(x, t) && x.status === "error");
  mine.sort((a, b) => Number(b.started_at || 0) - Number(a.started_at || 0));
  if (mine[0]) openToolTaskModal(mine[0]);
}

function updateInlineCardProgress(snap) {
  if (!snap) return;
  const card = $(`#targets .target[data-id="${CSS.escape(cardIdForTask(snap))}"]`);
  const bar = card && $(".t-card-bar-fill", card);
  if (card && bar) {
    bar.style.width = Math.max(1, Number(snap.percent || 0)) + "%";
    const pct = $(".t-cp-pct", card);
    if (pct) pct.textContent = Math.round(Number(snap.percent || 0)) + "%";
    const st = $(".t-cp-stage", card);
    if (st) st.textContent = snap.stage || "";
  }
}

function launchHostLabel(t) {
  if (t.id === "codebuddy_vs") return "Visual Studio 2022";
  if (t.kind === "plugin") return "Visual Studio Code";
  return t.name;
}

function runCardActionsHtml(t) {
  if (!t.installed) return "";
  const running = runningTaskForCard(t);
  const lBusy = launchBusy.has(t.id);
  const dis = !!(running || lBusy || busy);
  const runTip = running ? `正在${toolModeVerb(running.mode)}，任务完成后可用` : "操作进行中，请稍候";
  const host = launchHostLabel(t);
  const lTip = dis && !lBusy
    ? runTip
    : t.kind === "cli"
      ? `在新终端窗口中启动 ${t.name}`
      : t.kind === "plugin"
        ? `打开宿主编辑器（${host}）`
        : `启动 ${t.name}`;
  const rTip = dis && !lBusy
    ? runTip
    : t.kind === "cli"
      ? `打开一个全新的 ${t.name} 会话（不会强制关闭已有终端窗口）`
      : t.kind === "plugin"
        ? `关闭并重新打开 ${host}，完整重载插件（需确认）`
        : `关闭正在运行的进程并重新启动 ${t.name}（让新配置生效）`;
  return `<div class="t-actions t-run-actions">` +
    actBtnHtml("t-launch", lBusy ? "处理中…" : "启动", true, dis, lTip) +
    actBtnHtml("t-restart", lBusy ? "处理中…" : "重启", true, dis, rTip) +
    "</div>";
}

async function runCardLaunch(t, restart) {
  if (launchBusy.has(t.id) || busy) return;
  launchBusy.add(t.id);
  renderTargets();
  try {
    const res = await invoke(restart ? "restart_target_app" : "launch_target_app", { targetId: t.id });
    toast((res && res.message) || `${restart ? "已重启" : "已启动"} ${t.name}`);
  } catch (e) {
    const kindLabel = restart ? "重启失败" : "启动失败";
    const hint = t.kind === "plugin"
      ? "若宿主编辑器未能退出，请手动保存并关闭所有编辑器窗口后重试。"
      : t.kind === "desktop"
        ? "可先在任务管理器确认相关进程是否已退出；若刚安装完成，也可稍后重试启动。"
        : "请确认该命令行版本已安装且可执行文件未被删除或移动。";
    showErrorModal({
      title: kindLabel,
      context: t.name,
      message: e,
      hint,
    });
  } finally {
    launchBusy.delete(t.id);
    renderTargets();
  }
}

function openRestartConfirm(t) {
  if (!t.installed || launchBusy.has(t.id) || busy) return;
  if (runningTaskForCard(t)) {
    toast("当前有安装/更新/卸载任务正在运行，完成后才能重启");
    return;
  }
  let title = `重启应用 · ${t.name}`;
  let sub = "先正常退出并重新启动程序，让新写入的配置与模型目录生效";
  let items = [
    "将先请求正常关闭正在运行的窗口（约 6 秒未退出再强制结束相关进程），随后重新启动。",
    "<strong>未保存的会话或输入内容可能丢失</strong>，重启前请确认重要内容已保存。",
  ];
  let okLabel = "确认重启";
  if (t.kind === "cli") {
    title = `重启会话 · ${t.name}`;
    sub = "以全新进程开启一个新会话，加载最新写入的配置";
    items = [
      "将在<strong>新的终端窗口</strong>中启动一个全新的命令行会话（自动带上最新配置）。",
      "<strong>不会强制关闭你现有的终端窗口或标签页</strong>，避免误关其他正在运行的工作。",
      "原窗口中的旧会话仍使用旧配置，确认不再需要时可手动关闭。",
    ];
    okLabel = "新开会话";
  } else if (t.id === "codebuddy_vs") {
    title = "重启 Visual Studio 2022";
    sub = `关闭并重新打开宿主编辑器，使「${t.name}」完整重载`;
    items = [
      "将关闭<strong>所有 Visual Studio（devenv.exe）窗口</strong>，再重新打开 Visual Studio 2022。",
      "<strong>请务必先保存解决方案与代码</strong>，未保存的更改可能丢失。",
    ];
  } else if (t.kind === "plugin") {
    title = "重启 Visual Studio Code";
    sub = `关闭并重新打开宿主编辑器，使「${t.name}」完整重载`;
    items = [
      "将关闭<strong>所有 Visual Studio Code 窗口</strong>（包括其他项目的窗口），再重新启动 VS Code。",
      "<strong>请务必先保存代码与未提交更改</strong>。",
    ];
  }
  openModal({
    title,
    sub,
    body:
      '<div class="un-box t-restart-box"><div class="un-title">确认重启？</div>' +
      '<ul class="un-list">' + items.map((li) => `<li>${li}</li>`).join("") + "</ul></div>",
    buttons: [
      { label: "取消", cls: "btn", onClick: closeModal },
      { label: okLabel, cls: "primary", onClick: () => { closeModal(); runCardLaunch(t, true); } },
    ],
  });
}

async function openLocalPath(targetId) {
  try {
    const dir = await invoke("open_target_location", { targetId });
    toast("已打开本地目录：" + dir);
  } catch (e) {
    const t = targets.find((x) => x.id === targetId);
    showErrorModal({ title: "打开本地路径失败", context: t ? t.name : targetId, message: e });
  }
}

function openUninstallModal(targetId) {
  const t = targets.find((x) => x.id === targetId);
  if (!t) return;
  if (!t.installed) {
    toast(`${t.name} 当前未安装，无需卸载`);
    return;
  }
  const isPlug = t.kind === "plugin";
  let extraLi = "";
  if (t.id === "codebuddy_vs") {
    extraLi = "<li><strong>请先完全关闭所有 Visual Studio 窗口</strong>（检测到 devenv.exe 运行会拒绝执行卸载）。</li><li>仅移除 CodeBuddy 插件扩展，不影响 Visual Studio 本体与其他扩展。</li>";
  } else if (t.id === "grok_bot") {
    extraLi = "<li>仅移除本机 Grok Bot 桌面客户端，不影响云端 Bot、账号数据与云端 Vault。</li>";
  } else if (isPlug) {
    extraLi = "<li>若编辑器正在运行导致目录锁定，请先关闭对应编辑器窗口后重试。</li>";
  }
  const bullets = isPlug
    ? "<li>将通过编辑器官方 CLI / VSIX 卸载器移除该扩展插件。</li>" +
      "<li><strong>不会删除个人配置文件</strong>（如 " + esc(t.path_hint || "用户配置目录") + "）与历史记录。</li>" + extraLi
    : "<li>将运行该版本的官方/包管理卸载流程，只移除程序文件与启动器。</li>" +
      "<li><strong>不会删除配置文件</strong>（如 " + esc(t.path_hint || "用户配置目录") + "）与你的 API 配置；如需彻底清理可自行删除。</li>" +
      "<li>卸载前请先关闭正在运行的该应用；若弹出系统 UAC 权限确认框，请点击「是」。</li>" + extraLi;
  openModal({
    title: `${isPlug ? "卸载插件" : "卸载应用"} · ${t.name}`,
    sub: "只卸载程序本体，保留你的个人配置、模型与历史数据",
    body:
      `<div class="un-box"><div class="un-title">确认卸载「${esc(t.name)}」（${esc(t.badge || "")}）？</div>` +
      '<ul class="un-list">' + bullets + "</ul></div>" +
      `<div class="un-kv"><span>${isKeylessTarget(t) ? "配置说明" : "当前写入配置"}</span><b>${esc(isKeylessTarget(t) ? "仅支持官方账号登录，无第三方 Key 配置文件" : (t.path_hint || "-"))}</b><span>程序位置</span><b>${esc(t.install_dir || (isPlug ? "宿主编辑器扩展目录" : "Windows 系统应用目录"))}</b></div>` +
      '<div id="unStartErr" class="im-err-box" style="margin-top:12px" hidden></div>',
    buttons: [
      { label: "取消", cls: "btn", onClick: closeModal },
      {
        label: "确认卸载（保留配置）",
        cls: "btn danger",
        onClick: () => startUninstallFlow(t),
      },
    ],
  });
}

async function startUninstallFlow(t) {
  const okBtn = $$("#modalFoot button").find((b) => b.textContent.includes("确认卸载"));
  if (okBtn) { okBtn.disabled = true; okBtn.textContent = "正在启动卸载…"; }
  try {
    const snap = await invoke("uninstall_tool_app", { targetId: t.id });
    knownToolTaskStatus.set(snap.task_id, "running");
    installModalState = {
      targetId: t.id, appId: t.app_id || t.id, editionId: t.edition_id || "",
      name: t.name, logo: t.logo, mode: "uninstall",
      phase: "progress", taskId: null, lastTask: null, startError: "",
    };
    attachModalToTask(snap);
  } catch (e) {
    const msg = cleanErrText(e);
    const box = $("#unStartErr");
    if (box) { box.hidden = false; box.textContent = "无法开始卸载：" + msg; }
    if (okBtn) { okBtn.disabled = false; okBtn.textContent = "确认卸载（保留配置）"; }
    showErrorModal({
      title: "无法启动卸载",
      context: t.name,
      message: e,
      hint: "卸载任务未能创建，目标软件当前未被卸载、个人配置也未改动。若提示 Visual Studio 正在运行，请先完全关闭 VS 窗口后点击「确认卸载」重试。",
    });
  }
}

async function retryUninstallFlow(targetId) {
  try {
    const snap = await invoke("uninstall_tool_app", { targetId });
    knownToolTaskStatus.set(snap.task_id, "running");
    installModalState = {
      targetId: snap && targetId, appId: snap.app_id, editionId: snap.edition_id,
      name: (targets.find((x) => x.id === targetId) || {}).name || snap.edition_label,
      mode: "uninstall", phase: "progress", taskId: null, lastTask: null,
    };
    attachModalToTask(snap);
  } catch (e) {
    showErrorModal({
      title: "重试卸载失败",
      context: (targets.find((x) => x.id === targetId) || {}).name || targetId,
      message: e,
      actions: [{ label: "再试一次", cls: "btn grad", onClick: () => retryUninstallFlow(targetId) }],
    });
  }
}

/* ---------------- 安装 / 更新弹窗（单独立版本 + 后台进度） ---------------- */

function openToolTaskModal(snap) {
  if (!snap) return;
  const cid = cardIdForTask(snap) || snap.app_id || "";
  const t = targets.find((x) => x.id === cid);
  const name = (t && t.name) || snap.edition_label || snap.app_id || "任务";
  const appId = snap.app_id || (t && t.app_id) || cid;
  const editionId = snap.edition_id || (t && t.edition_id) || "";
  openModal({
    title: `${name} · ${toolModeVerb(snap.mode)}任务详情`,
    sub: `${snap.edition_label || ""} · 结果与完整日志`,
    body: "",
    buttons: [{ label: "关闭", cls: "btn", onClick: closeModal }],
  });
  $("#modal").classList.add("modal-install");
  const stObj = {
    targetId: cid, appId, editionId, name, logo: (t && t.logo) || "", badge: (t && t.badge) || "",
    mode: snap.mode || "install", mirror: false, editions: [], selectedId: editionId, dir: "", edDirs: {},
    vsInstanceId: "", loading: false, phase: "progress", taskId: snap.task_id, lastTask: snap, startError: "",
  };
  installModalState = stObj;
  renderInstallModalProgress(snap);
  // 预取该版本表单信息，确保详情页直接点「重试 / 返回修改」可用
  invoke("inspect_tool_install", { appId, editionId: editionId || null, mirror: false }).then((res) => {
    if (installModalState === stObj && res && Array.isArray(res.editions)) {
      stObj.editions = res.editions;
      for (const ed of res.editions) if (!(ed.id in stObj.edDirs)) stObj.edDirs[ed.id] = ed.default_dir || "";
    }
  }).catch(() => {});
}

function notifyToolTaskError(t) {
  if (!t || t.status !== "error" || reportedTaskErrors.has(t.task_id)) return;
  reportedTaskErrors.add(t.task_id);
  notifiedToolTasks.add(t.task_id);
  if (reportedTaskErrors.size > 500) {
    const first = reportedTaskErrors.values().next().value;
    reportedTaskErrors.delete(first);
  }
  const verb = toolModeVerb(t.mode);
  const isUn = t.mode === "uninstall";
  const nm = (targets.find((x) => x.id === cardIdForTask(t)) || {}).name || t.edition_label || t.app_id;
  showErrorModal({
    title: `${verb}失败 · ${nm}`,
    context: t.edition_label && t.edition_label !== nm ? `${nm}（${t.edition_label}）` : nm,
    sub: `${verb}任务未成功完成 · 个人配置未受影响`,
    message: t.error || `${verb}失败，未返回具体错误信息`,
    hint: isUn
      ? "卸载未完成，个人配置文件与 API 配置均已保留。请先完全关闭正在运行的目标软件（Visual Studio 插件需关闭所有 VS 窗口；VS Code 插件若目录锁定请关闭 VS Code），并在 UAC 权限确认框点击「是」后重试。"
      : "安装未完成，对应卡片不会被自动勾选。常见处理：网络/下载超时请在安装弹窗勾选「国内镜像加速」后重试；文件被占用请先关闭目标软件；权限不足请在系统 UAC 弹窗中允许。",
    logs: Array.isArray(t.logs) ? t.logs.slice(-25) : [],
    actions: [{ label: "查看日志详情", cls: "btn grad", onClick: () => openToolTaskModal(t) }],
  });
}

function openRunningTaskModal(targetId) {
  const t = targets.find((x) => x.id === targetId);
  const run = t && runningTaskForCard(t);
  if (!t || !run) return;
  openModal({
    title: `${t.name} · ${toolModeVerb(run.mode)}进行中`,
    sub: `${run.edition_label} · 后台任务实时进度`,
    body: "",
    buttons: [{ label: "关闭", cls: "btn", onClick: closeModal }],
  });
  $("#modal").classList.add("modal-install");
  installModalState = {
    targetId: t.id, appId: t.app_id || t.id, editionId: t.edition_id || "",
    name: t.name, logo: t.logo, mode: run.mode, phase: "progress", taskId: null, lastTask: null,
  };
  attachModalToTask(run);
}

function formatBytes(n) {
  if (!n || n <= 0) return "";
  if (n >= 1024 * 1024) return (n / 1024 / 1024).toFixed(1) + " MB";
  if (n >= 1024) return (n / 1024).toFixed(0) + " KB";
  return n + " B";
}

async function refreshToolTargetsAfterTask(snap) {
  if (!snap) return;
  const cid = cardIdForTask(snap);
  // 先同步应用任务回写的版本号并立刻重绘，不等待 detect_targets / 全量版本探测
  if (snap.status === "done") applyTaskVersionImmediately(snap);
  renderTargets();
  updateDetectInfoText();

  try {
    const next = await invoke("detect_targets");
    if (Array.isArray(next)) {
      targets = next;
      const t = targets.find((x) => (snap && snap.app_id && snap.edition_id && x.app_id === snap.app_id && x.edition_id === snap.edition_id) || (!x.app_id && snap && x.id === snap.app_id));
      if (t && snap && snap.status === "done") {
        if (snap.mode === "uninstall") selected.delete(t.id);
        else if (!isKeylessTarget(t)) selected.add(t.id);
      }
      renderTargets();
    }
  } catch (e) { /* 忽略重新探测失败 */ }

  // 只对刚操作的卡片做定向复查（立即一次 + 2.5s 后兜底一次，防安装器极晚落盘）
  if (cid && snap.status === "done") {
    probeTargetCardsOnce([cid]);
    setTimeout(() => probeTargetCardsOnce([cid]), 2500);
  }
}

function handleToolTasksList(list) {
  if (!Array.isArray(list)) return;
  const prevRunningKey = toolTasks.filter((x) => x.status === "running").map((x) => x.task_id).sort().join(",");
  toolTasks = list;
  const nextRunningKey = toolTasks.filter((x) => x.status === "running").map((x) => x.task_id).sort().join(",");
  let statusChanged = false;
  for (const t of toolTasks) {
    const prev = knownToolTaskStatus.get(t.task_id);
    knownToolTaskStatus.set(t.task_id, t.status);
    if (prev === "running" && (t.status === "done" || t.status === "error")) statusChanged = true;
    if (t.status === "running") updateInlineCardProgress(t);
    const isRecentStart = Date.now() - Number(t.started_at || 0) < 60_000;
    if ((t.status === "done" || t.status === "error") && !notifiedToolTasks.has(t.task_id) && (prev === "running" || (!prev && isRecentStart))) {
      notifiedToolTasks.add(t.task_id);
      const verb = toolModeVerb(t.mode);
      const nm = (targets.find((x) => x.id === cardIdForTask(t)) || {}).name || t.edition_label || t.app_id;
      if (t.status === "done") {
        if (t.mode === "uninstall") {
          toast(`${nm} 卸载完成（已保留个人配置）`);
        } else {
          const vTxt = t.version_after ? `（v${t.version_after}）` : "";
          toast(`${nm} ${verb}完成${vTxt}`);
        }
        refreshToolTargetsAfterTask(t);
      } else {
        toast(`${nm} ${verb}失败`);
        renderTargets();
        notifyToolTaskError(t);
      }
    }
  }
  if (prevRunningKey !== nextRunningKey || statusChanged) {
    renderTargets();
    if (installModalState && installModalState.phase === "form" && !installModalState.loading) {
      refreshInstallInspect(true);
    }
  }
}

function startGlobalToolTaskWatch() {
  invoke("list_tool_tasks").then((list) => {
    handleToolTasksList(list);
  }).catch(() => {});
  setInterval(() => {
    if (document.hidden) return;
    invoke("list_tool_tasks").then((list) => handleToolTasksList(list)).catch(() => {});
  }, 2500);
}

async function openInstallModal(targetId, mode) {
  const t = targets.find((x) => x.id === targetId);
  if (!t) return;
  // 若该独立版本已有运行中任务，直接打开进度
  const run = runningTaskForCard(t);
  if (run) {
    openRunningTaskModal(targetId);
    return;
  }
  const m = mode === "update" ? "update" : "install";
  openModal({
    title: `${t.name} · ${m === "update" ? "无感更新" : "安装应用"}`,
    sub: `仅操作当前卡片对应版本（${t.badge || ""}）· 与其他版本互不影响`,
    body: '<div class="im-loading">正在查询此版本的本机版本、安装位置与官方最新版本…</div>',
    buttons: [{ label: "关闭", cls: "btn", onClick: closeModal }],
  });
  $("#modal").classList.add("modal-install");
  installModalState = {
    targetId: t.id, appId: t.app_id || t.id, editionId: t.edition_id || "",
    name: t.name, logo: t.logo || APP_LOGOS[t.id] || "", badge: t.badge || "",
    mode: m, mirror: false, editions: [], selectedId: t.edition_id || null, dir: "", edDirs: {},
    vsInstanceId: "", loading: true, phase: "form", taskId: null, lastTask: null, reqSeq: 0, startError: "",
  };
  await refreshInstallInspect(false);
}

async function refreshInstallInspect(silent) {
  const st = installModalState;
  if (!st || st.phase !== "form") return;
  const seq = ++st.reqSeq;
  st.loading = true;
  if (!silent && st.editions.length === 0) {
    $("#modalBody").innerHTML = '<div class="im-loading">正在查询当前版本的本机状态与最新版本…</div>';
  }
  try {
    const res = await invoke("inspect_tool_install", { appId: st.appId, editionId: st.editionId || null, mirror: st.mirror });
    if (installModalState !== st || seq !== st.reqSeq || st.phase !== "form") return;
    st.editions = (res && res.editions) || [];
    st.loading = false;
    let ed = st.editions.find((e) => e.id === st.editionId) || st.editions[0] || null;
    if (ed) {
      st.selectedId = ed.id;
      st.editionId = ed.id;
      if (!(ed.id in st.edDirs)) st.edDirs[ed.id] = ed.default_dir || "";
    }
    if (ed && ed.running) {
      const r = toolTasks.find((t) => t.app_id === st.appId && t.edition_id === ed.id && t.status === "running");
      if (r) { attachModalToTask(r); return; }
    }
    renderInstallModalForm();
  } catch (e) {
    if (installModalState !== st || seq !== st.reqSeq) return;
    st.loading = false;
    $("#modalBody").innerHTML = `<div class="im-err-box">读取安装信息失败：${esc(String(e))}</div>`;
    $("#modalFoot").innerHTML = '<button type="button" class="btn" id="imRetryInspect">重试</button><button type="button" class="btn" id="imCloseErr">关闭</button>';
    $("#imRetryInspect").addEventListener("click", () => refreshInstallInspect(false));
    $("#imCloseErr").addEventListener("click", closeModal);
    showErrorModal({
      title: "查询版本信息失败",
      context: st.name,
      message: e,
      hint: "查询官方最新版本或本机安装信息时出错，请检查网络连接、系统代理或稍后重试。可点击下方「重试查询」重新获取。",
      actions: [{ label: "重试查询", cls: "btn grad", onClick: () => refreshInstallInspect(false) }],
    });
  }
}

function renderInstallModalForm() {
  const st = installModalState;
  if (!st || st.phase !== "form") return;
  const ed = st.editions.find((e) => e.id === st.selectedId) || st.editions[0];
  const curDir = ed ? (st.edDirs[ed.id] !== undefined ? st.edDirs[ed.id] : ed.default_dir || "") : "";
  if (ed && !(ed.id in st.edDirs)) st.edDirs[ed.id] = curDir;
  const logo = st.logo ? `<img src="assets/logos/${esc(st.logo)}" alt="" />` : "";

  let h = '<div class="im-top-bar">' +
    `<div class="ov-logo-box">${logo}</div>` +
    `<div class="im-top-txt"><div class="im-top-title">${esc(st.name)} <span class="surf ${ed && ed.installed ? "on" : ""}" style="margin-left:4px">${esc(st.badge || (ed && ed.kind === "desktop" ? "桌面版" : "CLI"))}</span></div>` +
    '<div class="im-top-sub">此弹窗只针对当前卡片这一个版本；不会修改或覆盖其他版本（如国际版/国内版、CLI/桌面版）的安装。</div></div>' +
    "</div>";

  const isPlugTop = !!(ed && ed.kind === "plugin");
  if (!isPlugTop) {
    h += '<div class="im-toolbar">' +
      '<label class="im-mirror-lbl"><input type="checkbox" id="imMirror" ' + (st.mirror ? "checked" : "") + ' /> 国内镜像加速（npm 走 npmmirror，失败自动回退官方源）</label>' +
      '<span class="im-refresh-hint" id="imRefreshHint">' + (st.loading ? "刷新版本中…" : "") + "</span>" +
      "</div>";
  }

  if (ed) {
    const isDesk = ed.kind === "desktop";
    const isPlug = ed.kind === "plugin";
    const kindText = isPlug ? "编辑器插件" : isDesk ? "桌面版" : "CLI";
    let verLine = ed.installed
      ? `<span class="im-ver inst">已安装${ed.local_version ? " v" + esc(ed.local_version) : ""}</span>`
      : '<span class="im-ver">未安装</span>';
    if (ed.latest_version) verLine += `<span class="im-ver-lat">最新 ${esc(ed.latest_version)}</span>`;
    else verLine += '<span class="im-ver-lat muted">最新版由官方源实时确定</span>';
    if (ed.update_available) verLine += '<span class="im-new-pill">有新版本</span>';

    h += '<div class="im-ed-list"><div class="im-ed-row on" data-eid="' + esc(ed.id) + '">' +
      '<span class="im-radio"></span>' +
      '<div class="im-ed-main">' +
      `<div class="im-ed-titlerow"><span class="im-kind ${isPlug ? "plug" : isDesk ? "desk" : "cli"}">${kindText}</span><span class="im-ed-label">${esc(ed.label)}</span></div>` +
      `<div class="im-ed-verline">${verLine}</div>` +
      "</div>" +
      `<div class="im-ed-method">${esc(ed.method_label)}</div>` +
      "</div></div>";

    h += '<div class="im-detail">';
    h += `<div class="im-detail-head"><span>将执行：${ed.installed ? "无感更新 / 覆盖安装到最新版" : isPlug ? "静默安装最新插件" : "静默安装最新版本"}（${esc(ed.method_label)}）</span></div>`;
    if (ed.supports_custom_dir) {
      h += '<label class="im-lbl" for="imDirInput">安装目录（可修改，支持中文与空格）</label>';
      h += `<div class="im-dir-row"><input type="text" id="imDirInput" class="im-input" value="${esc(curDir)}" spellcheck="false" autocomplete="off" />` +
        '<button type="button" class="btn" id="imBrowseBtn">浏览…</button></div>';
      h += `<div class="im-hint">${ed.kind === "cli" ? "可执行文件/启动器将放在此目录；若该目录原为空，卸载完成后会自动清理对应 PATH 项。" : "安装程序会直接安装到此目录（原地覆盖更新也会使用该目录）。"}</div>`;
    } else {
      h += '<label class="im-lbl">安装位置</label>';
      h += `<div class="im-sys-dir">${isPlug ? "宿主编辑器扩展目录（由编辑器统一管理，不支持自定义安装路径）" : "Windows 系统应用目录（MSIX 由系统统一托管，不支持自定义目录）"}</div>`;
    }

    const vsList = Array.isArray(ed.vs_instances) ? ed.vs_instances : [];
    if (vsList.length > 0) {
      let chosen = vsList.find((o) => o.instance_id === st.vsInstanceId && o.compatible) ||
        vsList.find((o) => o.instance_id === st.vsInstanceId) ||
        vsList.find((o) => o.compatible) || vsList[0];
      st.vsInstanceId = chosen.instance_id;
      h += '<label class="im-lbl" for="imVsInstance" style="margin-top:12px">安装到哪个 Visual Studio 实例（仅显示支持情况，不兼容项已禁用）</label>';
      h += '<select id="imVsInstance" class="im-input im-vs-select">';
      for (const o of vsList) {
        const lbl = `${o.display_name} · v${o.version}${o.compatible ? "（兼容 VS 2022）" : "（不兼容，仅支持 VS 2022 17.x）"}`;
        h += `<option value="${esc(o.instance_id)}" ${o.instance_id === chosen.instance_id ? "selected" : ""} ${o.compatible ? "" : "disabled"}>${esc(lbl)}</option>`;
      }
      h += "</select>";
      h += `<div class="im-vs-note ${chosen.compatible ? "ok" : "bad"}" id="imVsNote">${esc(chosen.note || "")}</div>`;
    }

    if (ed.host_info) {
      h += `<div class="im-host-info ${ed.host_ready === false ? "bad" : ""}">${esc(ed.host_info)}</div>`;
    }
    if (ed.host_ready === false) {
      h += `<div class="im-err-box" id="imHostNotReady">宿主环境未就绪，暂不能开始安装。${ed.vs_instances && ed.vs_instances.length ? "若本机装有 VS 2022 但实例未显示，请确认其安装完整（含 VSIXInstaller）。" : "请先安装所需宿主软件后重试。"}</div>`;
    }

    if (ed.large_download) {
      h += '<div class="im-warn-note">安装包体积较大（可能超过数百 MB），下载和安装耗时较长；关闭窗口不影响后台安装。</div>';
    }
    if (ed.note) h += `<div class="im-note ${st.editionId === "vs_ext" ? "im-warn-note" : ""}">${esc(ed.note)}</div>`;
    if (isPlug) {
      h += `<div class="im-silent-bar"><span>✓ 官方 Marketplace 来源</span><span>✓ 不动其他版本</span><span>✓ 卸载保留个人配置</span></div>`;
    } else {
      h += '<div class="im-silent-bar"><span>✓ 静默参数安装</span><span>✓ 校验文件完整性</span><span>✓ 关闭窗口后台继续</span></div>';
    }
    h += "</div>";
  } else {
    h += '<div class="im-err-box">未找到该版本的安装配置（app_id 或 edition_id 不匹配）。</div>';
  }

  if (st.startError) h += `<div class="im-err-box">${esc(st.startError)}</div>`;
  $("#modalBody").innerHTML = h;

  const footHint = isKeylessTarget({ id: st.targetId, edition_id: st.editionId })
    ? "仅支持官方账号登录：本体可正常安装/卸载，导入 Key 时自动跳过"
    : isPlugTop ? "完成后可在 VS Code 中重载窗口加载插件" : "完成后自动勾选该版本卡片，可直接导入配置";
  $("#modalFoot").dataset.state = "form";
  $("#modalFoot").innerHTML =
    `<div class="foot-left"><span class="im-foot-hint">${esc(footHint)}</span></div>` +
    '<div class="foot-right"><button type="button" class="btn" id="imCancelBtn">取消</button>' +
    `<button type="button" class="btn grad" id="imStartBtn" ${(!ed || st.loading || ed.running || ed.host_ready === false) ? "disabled" : ""}>${!ed ? "开始安装" : ed.installed ? "更新到最新版" : "安装最新版"}</button></div>`;

  const inp = $("#imDirInput");
  if (inp) inp.addEventListener("input", (e) => { if (st.selectedId) st.edDirs[st.selectedId] = e.target.value; st.dir = e.target.value; });
  const browse = $("#imBrowseBtn");
  if (browse) browse.addEventListener("click", async () => {
    browse.disabled = true;
    try {
      const picked = await invoke("pick_install_dir", { defaultDir: st.edDirs[st.selectedId] || "" });
      if (installModalState === st && picked) {
        st.edDirs[st.selectedId] = picked;
        renderInstallModalForm();
        return;
      }
    } catch (e) {
      showErrorModal({ title: "选择安装目录失败", context: st.name, message: e });
    }
    if (installModalState === st) browse.disabled = false;
  });
  const mir = $("#imMirror");
  if (mir) mir.addEventListener("change", (e) => {
    st.mirror = e.target.checked;
    const curInp = $("#imDirInput");
    if (curInp && st.selectedId) st.edDirs[st.selectedId] = curInp.value;
    refreshInstallInspect(true);
  });
  const vsSel = $("#imVsInstance");
  if (vsSel) vsSel.addEventListener("change", (e) => {
    st.vsInstanceId = e.target.value;
    renderInstallModalForm();
  });
  $("#imCancelBtn").addEventListener("click", closeModal);
  const startBtn = $("#imStartBtn");
  if (startBtn) startBtn.addEventListener("click", startInstallTask);
}

async function startInstallTask() {
  const st = installModalState;
  if (!st || st.phase !== "form") return;
  const ed = st.editions.find((e) => e.id === st.selectedId);
  if (!ed) return;
  if (ed.host_ready === false) {
    st.startError = ed.host_info || "宿主环境未就绪，无法安装该版本。";
    renderInstallModalForm();
    return;
  }
  const dirVal = ed.supports_custom_dir ? (st.edDirs[st.selectedId] || "").trim() : "";
  if (ed.supports_custom_dir && !dirVal) {
    st.startError = "请先填写或选择一个有效的安装目录。";
    renderInstallModalForm();
    return;
  }
  const vsList = Array.isArray(ed.vs_instances) ? ed.vs_instances : [];
  const instanceId = vsList.length ? (st.vsInstanceId || (vsList.find((o) => o.compatible) || vsList[0]).instance_id) : null;
  if (instanceId) {
    const selOpt = vsList.find((o) => o.instance_id === instanceId);
    if (selOpt && !selOpt.compatible) {
      st.startError = selOpt.note || "所选 Visual Studio 实例不兼容本插件";
      renderInstallModalForm();
      return;
    }
  }
  st.startError = "";
  st.loading = true;
  const btn = $("#imStartBtn");
  if (btn) { btn.disabled = true; btn.textContent = "正在启动…"; }
  try {
    const snap = await invoke("start_tool_install", {
      appId: st.appId, editionId: ed.id, dir: dirVal,
      mode: ed.installed ? "update" : st.mode, mirror: st.mirror,
      instanceId: instanceId || null,
    });
    if (installModalState !== st) return;
    st.loading = false;
    attachModalToTask(snap);
  } catch (e) {
    if (installModalState !== st) return;
    st.loading = false;
    st.startError = cleanErrText(e);
    renderInstallModalForm();
    showErrorModal({
      title: `无法启动${toolModeVerb(st.mode)}任务`,
      context: st.name,
      message: e,
      hint: "任务未进入执行阶段。若提示 Visual Studio 正在运行或实例不兼容，请关闭 VS 或改选 VS 2022 17.x 后重试；其他原因可调整目录或镜像后，在安装弹窗再次点击开始。",
    });
  }
}

function attachModalToTask(snap) {
  const st = installModalState;
  if (!st) return;
  st.phase = "progress";
  st.taskId = snap.task_id;
  st.lastTask = snap;
  knownToolTaskStatus.set(snap.task_id, "running");
  toolTasks = [snap].concat(toolTasks.filter((x) => x.task_id !== snap.task_id));
  renderTargets();
  renderInstallModalProgress(snap);
  clearInterval(installPollTimer);
  installPollTimer = setInterval(async () => {
    if (installModalState !== st || st.phase !== "progress") { clearInterval(installPollTimer); installPollTimer = null; return; }
    try {
      const t = await invoke("get_tool_task", { taskId: st.taskId });
      if (t && installModalState === st) {
        updateInlineCardProgress(t);
        updateInstallProgressDom(t);
      }
      if (!t || t.status !== "running") {
        clearInterval(installPollTimer);
        installPollTimer = null;
        if (t) {
          toolTasks = toolTasks.map((x) => (x.task_id === t.task_id ? t : x));
          knownToolTaskStatus.set(t.task_id, t.status);
          if (t.status === "done" && !notifiedToolTasks.has(t.task_id)) {
            notifiedToolTasks.add(t.task_id);
            const cid = cardIdForTask(t);
            const nm = (targets.find((x) => x.id === cid) || {}).name || t.edition_label;
            toast(t.mode === "uninstall" ? `${nm} 卸载完成（配置已保留）` : `${nm} ${toolModeVerb(t.mode)}完成`);
          } else if (t.status === "error") {
            notifyToolTaskError(t);
          }
          refreshToolTargetsAfterTask(t);
        }
      }
    } catch (e) { /* 单次轮询失败忽略 */ }
  }, 800);
}

function renderInstallModalProgress(t) {
  $("#modalTitle").textContent = `${t.mode === "uninstall" ? "卸载" : t.mode === "update" ? "更新" : "安装"} · ${t.edition_label}`;
  $("#modalSub").textContent = t.mode === "uninstall"
    ? "正在移除程序本体 · 自动保留个人配置与历史数据"
    : `${t.edition_label} · ${t.mode === "update" ? "无感更新最新版本" : "静默安装最新版本"}`;
  $("#modalFoot").dataset.state = "";
  renderInstallProgressShell(t);
  updateInstallProgressDom(t);
}

function renderInstallProgressShell(t) {
  const logTitle = t.mode === "uninstall" ? "卸载日志（实时输出）" : "安装日志（实时输出）";
  let h = '<div id="imProgress">' +
    '<div class="im-prog-head"><div class="im-prog-status" id="imProgStatus"></div><div class="im-prog-pct" id="imProgPct"></div></div>' +
    '<div class="im-bar"><div class="im-bar-fill" id="imBarFill"></div></div>' +
    '<div class="im-stage-line" id="imStageText"></div>' +
    '<div id="imSummaryBox"></div>' +
    `<div class="im-log-lbl">${logTitle}</div>` +
    '<pre class="im-logs" id="imLogs"></pre>' +
    "</div>";
  $("#modalBody").innerHTML = h;
}

function updateInstallProgressDom(t) {
  if (!$("#imProgress")) renderInstallProgressShell(t);
  const statusEl = $("#imProgStatus");
  const pctEl = $("#imProgPct");
  const bar = $("#imBarFill");
  const stage = $("#imStageText");
  const logs = $("#imLogs");
  const summary = $("#imSummaryBox");
  const isUn = t.mode === "uninstall";
  const verb = toolModeVerb(t.mode);

  if (t.status === "running") {
    statusEl.innerHTML = `<span class="im-spin"></span>正在${verb} ${esc(t.edition_label)}…`;
  } else if (t.status === "done") {
    statusEl.innerHTML = `<span class="im-ok-ico">✓</span>${isUn ? "卸载完成，已保留个人配置" : "安装成功，已是最新版本"}`;
  } else {
    statusEl.innerHTML = `<span class="im-fail-ico">✕</span>${verb}未完成`;
  }
  const pct = t.status === "done" ? 100 : Math.max(0, Math.min(99.5, Number(t.percent || 0)));
  bar.style.width = pct + "%";
  bar.className = "im-bar-fill" + (t.status === "error" ? " err" : t.status === "done" ? " ok" : "");
  pctEl.textContent = t.total_bytes && t.status === "running"
    ? `${formatBytes(t.downloaded_bytes)} / ${formatBytes(t.total_bytes)}` : `${Math.round(pct)}%`;
  stage.textContent = t.stage || "";

  if (t.status === "done") {
    if (isUn) {
      summary.innerHTML = '<div class="im-sum-box">' +
        (t.version_before ? `<div class="im-sum-row"><span>卸载前版本</span><b>${esc(t.version_before)}</b></div>` : "") +
        `<div class="im-sum-row"><span>原程序位置</span><b class="mono">${esc(t.install_dir)}</b></div>` +
        '<div class="im-hint">已移除程序本体并清理本工具安装记录；配置文件与历史备份未删除。卡片上的「安装」按钮可重新安装。</div></div>';
    } else {
      const verChange = t.version_before && t.version_after && t.version_before !== t.version_after
        ? `<div class="im-sum-row"><span>版本变化</span><b>${esc(t.version_before)} → ${esc(t.version_after)}</b></div>`
        : t.version_after ? `<div class="im-sum-row"><span>当前版本</span><b>${esc(t.version_after)}</b></div>` : "";
      const cidDone = cardIdForTask(t);
      const doneTarget = targets.find((x) => x.id === cidDone);
      const isPlugDone = !!(doneTarget && doneTarget.kind === "plugin");
      const keylessDone = isKeylessTarget(doneTarget) || (t.app_id === "codebuddy" && t.edition_id === "vs_ext");
      const doneHint = doneTarget && doneTarget.id === "grok_bot"
        ? "Grok Bot 客户端已安装完成。请点击「启动」打开应用并登录官方账号使用（Bot 在云端电脑运行，无需导入 Key）。"
        : keylessDone
          ? "插件本体已安装完成。请启动 Visual Studio 2022，在菜单「工具 → CodeBuddy」内登录官方账号使用（无需导入 Key）。"
        : isPlugDone
          ? "插件已安装完成。若 VS Code 当前正在运行，请在编辑器内执行 Developer: Reload Window（重载窗口）或重启 VS Code 以加载插件。"
          : "已自动重新检测并勾选该版本；新开终端即可使用命令行（若本机终端已打开，建议重开终端让 PATH 生效）。";
      summary.innerHTML = '<div class="im-sum-box">' + verChange +
        `<div class="im-sum-row"><span>安装位置</span><b class="mono">${esc(t.install_dir)}</b></div>` +
        `<div class="im-hint">${esc(doneHint)}</div></div>`;
    }
  } else if (t.status === "error") {
    summary.innerHTML = `<div class="im-err-box">${esc(t.error || (verb + "失败，请查看下方日志"))}</div>` +
      '<div class="im-hint">提示：若提示文件被占用或卸载项仍存在，请先关闭正在运行的该应用；若弹过权限确认被取消，请重试并允许权限。' + (isUn ? "" : "网络超时可勾选「国内镜像加速」后重试。") + "</div>";
  } else {
    summary.innerHTML = "";
  }

  const lines = (t.logs || []).slice(-250);
  const nearBottom = logs.scrollTop + logs.clientHeight >= logs.scrollHeight - 60;
  const newText = lines.join("\n");
  if (logs.dataset.len !== String(lines.length) || logs.dataset.tail !== newText.slice(-80)) {
    logs.textContent = newText;
    logs.dataset.len = String(lines.length);
    logs.dataset.tail = newText.slice(-80);
    if (nearBottom || logs.scrollTop === 0) logs.scrollTop = logs.scrollHeight;
  }

  const foot = $("#modalFoot");
  if (t.status === "running") {
    if (foot.dataset.state !== "running") {
      foot.dataset.state = "running";
      foot.innerHTML = '<div class="foot-left"><span class="im-foot-hint">任务正在后台运行，关闭窗口不会中断</span></div>' +
        '<div class="foot-right"><button type="button" class="btn" id="imBgBtn">后台运行 / 关闭窗口</button></div>';
      $("#imBgBtn").addEventListener("click", closeModal);
    }
  } else if (t.status === "done") {
    if (foot.dataset.state !== "done") {
      foot.dataset.state = "done";
      if (isUn) {
        foot.innerHTML = '<div class="foot-left"><span class="im-foot-hint">配置数据已保留，本工具不会删除它们</span></div>' +
          '<div class="foot-right"><button type="button" class="btn grad" id="imDoneBtn">完成</button></div>';
      } else if (t.app_id === "codebuddy" && t.edition_id === "vs_ext") {
        foot.innerHTML = '<div class="foot-left"><span class="im-foot-hint">该插件仅支持官方账号登录，无需导入 Key</span></div>' +
          '<div class="foot-right"><button type="button" class="btn grad" id="imDoneBtn">完成</button></div>';
      } else {
        foot.innerHTML = '<div class="foot-left"><span class="im-foot-hint">安装结果已保存到本机记录</span></div>' +
          '<div class="foot-right"><button type="button" class="btn" id="imDoneBtn">完成</button>' +
          '<button type="button" class="btn grad" id="imImportNowBtn">立即去导入配置</button></div>';
        $("#imImportNowBtn").addEventListener("click", () => {
          const cid = cardIdForTask(t);
          if (cid) selected.add(cid);
          closeModal();
          switchView("targets");
          renderTargets();
          toast("已勾选对应版本卡片，点击底部「预览并导入」即可写入配置");
        });
      }
      $("#imDoneBtn").addEventListener("click", closeModal);
    }
  } else {
    if (foot.dataset.state !== "error") {
      foot.dataset.state = "error";
      if (isUn) {
        foot.innerHTML = '<div class="foot-left"><span class="im-foot-hint">可关闭正在运行的软件后重试卸载</span></div>' +
          '<div class="foot-right"><button type="button" class="btn" id="imDoneBtn">关闭</button>' +
          '<button type="button" class="btn grad" id="imRetryUnBtn">重试卸载</button></div>';
        $("#imDoneBtn").addEventListener("click", closeModal);
        $("#imRetryUnBtn").addEventListener("click", () => {
          const st = installModalState;
          const tid = st && st.targetId;
          closeModal();
          if (tid) retryUninstallFlow(tid);
        });
      } else {
        foot.innerHTML = '<div class="foot-left"><span class="im-foot-hint">可切换目录或镜像后重试</span></div>' +
          '<div class="foot-right"><button type="button" class="btn" id="imBackFormBtn">返回修改</button>' +
          '<button type="button" class="btn grad" id="imRetryBtn">重试</button></div>';
        $("#imBackFormBtn").addEventListener("click", async () => {
          const st = installModalState;
          if (!st) return;
          st.phase = "form";
          st.taskId = null;
          st.lastTask = null;
          $("#modalFoot").dataset.state = "";
          await refreshInstallInspect(false);
        });
        $("#imRetryBtn").addEventListener("click", async () => {
          const st = installModalState;
          if (!st) return;
          st.phase = "form";
          st.taskId = null;
          st.lastTask = null;
          $("#modalFoot").dataset.state = "";
          renderInstallModalForm();
          await startInstallTask();
        });
      }
    }
  }
}
