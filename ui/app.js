const { invoke } = window.__TAURI__.core;
const $ = (s, root = document) => root.querySelector(s);
const $$ = (s, root = document) => Array.from(root.querySelectorAll(s));
const esc = (s) =>
  String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));

const BADGE = { create: "新建", modify: "修改", unchanged: "无变化", db: "写入数据库" };
const ADV_FIELDS = [
  "providerName", "codexModel", "baseAnthropic", "baseOpenai",
  "claudeModel", "claudeOpus", "claudeSonnet", "claudeHaiku", "opencodeModels",
];

let settings = null;
let targets = [];
let selected = new Set();
let busy = false;
let lastKey = "";
let saveTimer = null;

/* ---------------- settings ---------------- */

function fillSettings(s) {
  $("#providerName").value = s.provider_name || "";
  $("#baseAnthropic").value = s.base_anthropic || "";
  $("#baseOpenai").value = s.base_openai || "";
  $("#claudeModel").value = s.claude_model || "";
  $("#claudeOpus").value = s.claude_opus || "";
  $("#claudeSonnet").value = s.claude_sonnet || "";
  $("#claudeHaiku").value = s.claude_haiku || "";
  $("#codexModel").value = s.codex_model || "";
  $("#opencodeModels").value = (s.opencode_models || []).join(", ");
  $("#rememberKey").checked = !!s.remember_key;
  if (s.remember_key && s.saved_key) $("#key").value = s.saved_key;
}

function collectSettings() {
  const list = (v) => v.split(/[,，\n]/).map((x) => x.trim()).filter(Boolean);
  const keyVal = $("#key").value.trim();
  const remember = $("#rememberKey").checked;
  return {
    provider_name: $("#providerName").value.trim() || "Evanone",
    base_anthropic: $("#baseAnthropic").value.trim() || "https://api.evanone.com",
    base_openai: $("#baseOpenai").value.trim() || "https://api.evanone.com/v1",
    claude_model: $("#claudeModel").value.trim(),
    claude_opus: $("#claudeOpus").value.trim(),
    claude_sonnet: $("#claudeSonnet").value.trim(),
    claude_haiku: $("#claudeHaiku").value.trim(),
    codex_model: $("#codexModel").value.trim(),
    opencode_models: list($("#opencodeModels").value),
    opencode_auth: "apiKey",
    remember_key: remember,
    saved_key: remember ? keyVal : "",
  };
}

function scheduleSave() {
  clearTimeout(saveTimer);
  saveTimer = setTimeout(async () => {
    try {
      settings = collectSettings();
      await invoke("save_settings", { settings });
    } catch (e) {
      /* 设置保存失败不打扰用户 */
    }
  }, 250);
}

/* ---------------- targets ---------------- */

function nameOf(id) {
  const t = targets.find((x) => x.id === id);
  return t ? t.name : id;
}

function renderTargets() {
  const wrap = $("#targets");
  wrap.innerHTML = "";
  for (const t of targets.filter((x) => x.supported)) {
    const el = document.createElement("div");
    el.className = "target" + (selected.has(t.id) ? " on" : "") + (busy ? " disabled" : "");
    el.dataset.id = t.id;
    el.innerHTML =
      '<div class="t-check"></div>' +
      '<div class="t-main">' +
      '<div class="t-row"><span class="t-name"></span>' +
      `<span class="pill ${t.installed ? "ok" : "no"}">${t.installed ? "已检测到" : "未检测到 · 可预配置"}</span></div>` +
      '<div class="t-desc"></div><div class="t-path"></div></div>';
    $(".t-name", el).textContent = t.name;
    $(".t-desc", el).textContent = t.description;
    $(".t-path", el).textContent = t.path_hint;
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
  p.innerHTML =
    "<span>即将支持：</span>" +
    planned.map((t) => `<span class="chip ${t.installed ? "inst" : ""}">${esc(t.name)}${t.installed ? " · 已安装" : ""}</span>`).join("");

  const installed = targets.filter((x) => x.supported && x.installed).length;
  $("#detectInfo").textContent = installed
    ? `已在本机检测到 ${installed} 个客户端`
    : "本机未检测到已安装的客户端，仍可直接预配置";

  updateActionState();
}

function updateActionState() {
  const n = selected.size;
  const keyOk = $("#key").value.trim().length > 0;
  $("#previewBtn").disabled = busy || n === 0 || !keyOk;
  $("#previewBtn").textContent = busy ? "处理中…" : "预览改动";
  $("#actionText").textContent = n === 0
    ? "还没有选择客户端"
    : `已选 ${n} 个客户端：${Array.from(selected).map(nameOf).join("、")}`;
}

function setBusy(v) {
  busy = v;
  renderTargets();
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
  toastTimer = setTimeout(() => (t.hidden = true), 3200);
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
        label: okPlans.length ? `确认写入（${okPlans.length} 个客户端）` : "没有可写入的内容",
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
  const key = $("#key").value.trim();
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
  if (!list.length) {
    box.hidden = true;
    return;
  }
  box.hidden = false;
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
  if (settings) fillSettings(settings);

  try {
    targets = await invoke("detect_targets");
  } catch (e) {
    targets = [];
    toast("检测客户端失败：" + e);
  }

  selected = new Set(targets.filter((t) => t.supported && t.installed).map((t) => t.id));
  renderTargets();

  try {
    const info = await invoke("app_info");
    const chip = $("#homeChip");
    if (info && info.home) {
      chip.textContent = "主目录 " + info.home;
      chip.title = "配置文件所在主目录：" + info.home + "\n备份与设置：" + info.data_dir;
    }
  } catch (e) {
    /* 仅用于展示，失败可忽略 */
  }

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
}

init();
