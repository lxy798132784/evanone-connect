use crate::fsutil::mask;
use crate::model::*;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;

/// 注意：ureq 的 native-tls 特性不会自动生效，必须显式把 TlsConnector 交给 Agent，
/// 否则所有 https 请求都会报 "no TLS backend is configured"。
pub(crate) fn agent() -> ureq::Agent {
    crate::toolmgr::json_http_agent().unwrap_or_else(|_| {
        let tls = native_tls::TlsConnector::new().expect("初始化系统 TLS 失败");
        ureq::AgentBuilder::new()
            .tls_connector(Arc::new(tls))
            .timeout_connect(Duration::from_secs(8))
            .timeout(Duration::from_secs(20))
            .build()
    })
}

fn snippet(s: &str) -> String {
    let one: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut: String = one.chars().take(140).collect();
    if one.chars().count() > 140 {
        format!("{cut}…")
    } else {
        cut
    }
}

fn call_json(req: ureq::Request) -> Result<Value, String> {
    match req.call() {
        Ok(r) => {
            let s = r.into_string().map_err(|e| format!("读取返回失败：{e}"))?;
            serde_json::from_str(&s).map_err(|_| format!("返回的不是 JSON：{}", snippet(&s)))
        }
        Err(ureq::Error::Status(code, r)) => {
            let body = r.into_string().unwrap_or_default();
            Err(format!("HTTP {code}：{}", snippet(&body)))
        }
        Err(e) => Err(format!("连接失败：{e}")),
    }
}

fn get_json(url: &str, headers: &[(&str, &str)]) -> Result<Value, String> {
    let mut req = agent().get(url);
    for (k, v) in headers {
        req = req.set(k, v);
    }
    call_json(req)
}

fn collect_ids(v: &Value, out: &mut Vec<String>) {
    let arr = v
        .get("data")
        .and_then(|d| d.as_array())
        .or_else(|| v.get("models").and_then(|d| d.as_array()))
        .or_else(|| v.as_array());
    if let Some(arr) = arr {
        for it in arr {
            let id = match it {
                Value::String(s) => Some(s.as_str()),
                _ => it.get("id").and_then(|x| x.as_str()).or_else(|| it.get("name").and_then(|x| x.as_str())),
            };
            if let Some(id) = id {
                let id = id.trim();
                // Gemini /v1beta/models 返回的 name 形如 "models/gemini-2.5-pro"，去掉 models/ 前缀
                let id = id.strip_prefix("models/").unwrap_or(id);
                if !id.is_empty() {
                    out.push(id.to_string());
                }
            }
        }
    }
}

fn clean_base(s: &str) -> String {
    let mut t = s.trim().trim_end_matches('/').to_string();
    for suffix in ["/chat/completions", "/responses", "/messages"] {
        if t.to_ascii_lowercase().ends_with(suffix) {
            t.truncate(t.len() - suffix.len());
            t = t.trim_end_matches('/').to_string();
            break;
        }
    }
    t
}

fn openai_model_urls(base_openai: &str) -> Vec<String> {
    let b = clean_base(base_openai);
    if b.is_empty() {
        return Vec::new();
    }
    if b.ends_with("/models") {
        return vec![b];
    }
    let mut v = if b.ends_with("/v1") || b.ends_with("/v1beta/openai") || b.ends_with("/compatible-mode/v1") {
        vec![format!("{b}/models")]
    } else {
        vec![format!("{b}/v1/models"), format!("{b}/models")]
    };
    v.dedup();
    v
}

fn anthropic_model_urls(base_anthropic: &str) -> Vec<String> {
    let b = clean_base(base_anthropic);
    if b.is_empty() {
        return Vec::new();
    }
    if b.ends_with("/models") {
        return vec![b];
    }
    let primary = if b.ends_with("/v1") { format!("{b}/models") } else { format!("{b}/v1/models") };
    let mut v = vec![primary];
    // 例如 https://api.deepseek.com/anthropic -> 也尝试根域名的 /v1/models 与 /models
    for tail in ["/anthropic", "/api/anthropic"] {
        if let Some(root) = b.strip_suffix(tail) {
            v.push(format!("{root}/v1/models"));
            v.push(format!("{root}/models"));
        }
    }
    v.dedup();
    v
}

/// 拉取 Key 可用的模型列表：支持 OpenAI 兼容（自动补试 /v1/models）、Anthropic Messages 与 Gemini 原生接口。
pub fn fetch_models(base_openai: &str, base_anthropic: &str, key: &str, models_url: &str, api_format: &str) -> Result<ModelsResult, String> {
    let key = key.trim();
    if key.is_empty() {
        return Err("请先填入 API Key（或登录账号选择 Key）".into());
    }
    let mut tried: Vec<String> = Vec::new();
    let mut models: Vec<String> = Vec::new();
    let mut source = String::new();
    let explicit = models_url.trim();

    let try_gemini = |u: &str, tried: &mut Vec<String>| -> Vec<String> {
        // 只用 x-goog-api-key 头传密钥，避免密钥出现在 URL 与界面日志里
        match get_json(u, &[("x-goog-api-key", key)]) {
            Ok(v) => {
                let mut got = Vec::new();
                collect_ids(&v, &mut got);
                if got.is_empty() {
                    tried.push(format!("{u}：返回里没有模型"));
                }
                got
            }
            Err(e) => {
                tried.push(format!("{u}：{e}"));
                Vec::new()
            }
        }
    };
    let try_openai = |u: &str, tried: &mut Vec<String>| -> Vec<String> {
        let auth = format!("Bearer {key}");
        match get_json(u, &[("Authorization", auth.as_str())]) {
            Ok(v) => {
                let mut got = Vec::new();
                collect_ids(&v, &mut got);
                if got.is_empty() {
                    tried.push(format!("{u}：返回里没有模型"));
                }
                got
            }
            Err(e) => {
                tried.push(format!("{u}：{e}"));
                Vec::new()
            }
        }
    };
    let try_anthropic = |u: &str, tried: &mut Vec<String>| -> Vec<String> {
        let auth = format!("Bearer {key}");
        match get_json(u, &[("x-api-key", key), ("anthropic-version", "2023-06-01"), ("Authorization", auth.as_str())]) {
            Ok(v) => {
                let mut got = Vec::new();
                collect_ids(&v, &mut got);
                if got.is_empty() {
                    tried.push(format!("{u}：返回里没有模型"));
                }
                got
            }
            Err(e) => {
                tried.push(format!("{u}：{e}"));
                Vec::new()
            }
        }
    };

    if api_format == "gemini" {
        if !explicit.is_empty() {
            let got = try_gemini(explicit, &mut tried);
            if !got.is_empty() { models = got; source = explicit.to_string(); }
        } else {
            let b = clean_base(if base_anthropic.contains("generativelanguage") { base_anthropic } else { base_openai })
                .replace("/v1beta/openai", "")
                .replace("/v1/openai", "");
            let b = b.trim_end_matches('/').to_string();
            let gem_url = if b.ends_with("/v1beta") { format!("{b}/models") } else { format!("{b}/v1beta/models") };
            if !b.is_empty() {
                let got = try_gemini(&gem_url, &mut tried);
                if !got.is_empty() { models = got; source = gem_url; }
            }
        }
    }

    if models.is_empty() && !explicit.is_empty() && api_format != "gemini" {
        let got = try_openai(explicit, &mut tried);
        if got.is_empty() {
            let got2 = try_anthropic(explicit, &mut tried);
            if !got2.is_empty() { models = got2; source = explicit.to_string(); }
        } else {
            models = got;
            source = explicit.to_string();
        }
    }

    if models.is_empty() {
        for u in openai_model_urls(base_openai) {
            let got = try_openai(&u, &mut tried);
            if !got.is_empty() {
                models = got;
                source = u;
                break;
            }
        }
    }
    if models.is_empty() {
        for u in anthropic_model_urls(base_anthropic) {
            let got = try_anthropic(&u, &mut tried);
            if !got.is_empty() {
                models = got;
                source = u;
                break;
            }
        }
    }
    // Gemini 模式下 OpenAI 兼容地址兜底也试一下（例如 /v1beta/openai/models）
    if models.is_empty() && api_format == "gemini" {
        for u in openai_model_urls(base_openai) {
            let got = try_openai(&u, &mut tried);
            if !got.is_empty() {
                models = got;
                source = u;
                break;
            }
        }
    }

    if models.is_empty() {
        return Err(format!("没能获取到模型列表。已尝试：\n{}", tried.join("\n")));
    }
    models.sort();
    models.dedup();
    Ok(ModelsResult { models, source, tried })
}

fn collect_cookies(r: &ureq::Response) -> String {
    r.all("set-cookie")
        .iter()
        .filter_map(|c| c.split(';').next().map(|s| s.trim().to_string()))
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("; ")
}

fn parse_token_items(v: &Value) -> Vec<SiteKey> {
    let arr = v
        .pointer("/data/items")
        .and_then(|x| x.as_array())
        .or_else(|| v.pointer("/data").and_then(|x| x.as_array()))
        .or_else(|| v.get("items").and_then(|x| x.as_array()));
    let mut out = Vec::new();
    if let Some(arr) = arr {
        for it in arr {
            let raw = it.get("key").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
            if raw.is_empty() {
                continue;
            }
            let full = if raw.starts_with("sk-") { raw.clone() } else { format!("sk-{raw}") };
            out.push(SiteKey {
                id: it.get("id").and_then(|x| x.as_i64()).unwrap_or(0),
                name: it.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                masked: mask(&full),
                key: full,
                status: it.get("status").and_then(|x| x.as_i64()).unwrap_or(1),
                unlimited_quota: it.get("unlimited_quota").and_then(|x| x.as_bool()).unwrap_or(false),
                remain_quota: it.get("remain_quota").and_then(|x| x.as_f64()).unwrap_or(0.0),
            });
        }
    }
    out
}

fn parse_user(primary: &Value, fallback: &Value) -> SiteUser {
    let pick = |k: &str| primary.get(k).or_else(|| fallback.get(k));
    let id = pick("id").and_then(|x| x.as_i64()).unwrap_or(0);
    let username = pick("username").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let display_name = pick("display_name")
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(&username)
        .to_string();
    let quota = pick("quota").and_then(|x| x.as_f64()).unwrap_or(0.0);
    let used = pick("used_quota").and_then(|x| x.as_f64()).unwrap_or(0.0);
    let group = pick("group").and_then(|x| x.as_str()).unwrap_or("default").to_string();
    SiteUser {
        id,
        username,
        display_name,
        quota,
        used_quota: used,
        balance: quota / 500000.0,
        group,
    }
}

/// 登录本站账号（兼容 New API / One API 体系：POST /api/user/login → /api/user/self → /api/token/）
pub fn site_login(site: &str, user: &str, pass: &str) -> Result<SiteLogin, String> {
    let base = site.trim().trim_end_matches('/').to_string();
    if !(base.starts_with("http://") || base.starts_with("https://")) {
        return Err("站点地址需要以 http:// 或 https:// 开头".into());
    }
    let user = user.trim();
    if user.is_empty() || pass.is_empty() {
        return Err("请输入账号和密码".into());
    }

    let url = format!("{base}/api/user/login");
    let resp = agent().post(&url).send_json(json!({ "username": user, "password": pass }));
    let (status, text, cookie) = match resp {
        Ok(r) => {
            let status = r.status();
            let c = collect_cookies(&r);
            let t = r.into_string().map_err(|e| format!("读取登录返回失败：{e}"))?;
            (status, t, c)
        }
        Err(ureq::Error::Status(code, r)) => (code, r.into_string().unwrap_or_default(), String::new()),
        Err(e) => return Err(format!("无法连接 {base}：{e}")),
    };
    let v: Value = serde_json::from_str(&text)
        .map_err(|_| format!("站点返回的不是 JSON（HTTP {status}）：{}", snippet(&text)))?;
    if !v.get("success").and_then(|b| b.as_bool()).unwrap_or(false) {
        let msg = v.get("message").and_then(|m| m.as_str()).unwrap_or("账号或密码不正确");
        return Err(format!("登录失败：{msg}"));
    }
    let data = v.get("data").cloned().unwrap_or(Value::Null);
    let access_token = data
        .get("access_token")
        .and_then(|s| s.as_str())
        .or_else(|| v.get("access_token").and_then(|s| s.as_str()))
        .unwrap_or("")
        .to_string();

    // 用户详情：登录返回里没有 quota 时补一次 /api/user/self
    let mut detail = data.clone();
    if detail.get("quota").is_none() && (!access_token.is_empty() || !cookie.is_empty()) {
        let self_url = format!("{base}/api/user/self");
        let mut req = agent().get(&self_url);
        if !access_token.is_empty() {
            req = req.set("Authorization", &format!("Bearer {access_token}"));
        }
        if !cookie.is_empty() {
            req = req.set("Cookie", &cookie);
        }
        if let Ok(sv) = call_json(req) {
            if let Some(d) = sv.get("data") {
                if d.is_object() {
                    detail = d.clone();
                }
            }
        }
    }
    let user_info = parse_user(&detail, &data);

    // Key 列表
    let mut notice: Option<String> = None;
    let mut keys: Vec<SiteKey> = Vec::new();
    if access_token.is_empty() && cookie.is_empty() {
        notice = Some("登录成功，但站点没有返回会话凭证；请改为手动粘贴 Key。".into());
    } else {
        let uid = if user_info.id > 0 { user_info.id } else { detail.get("id").and_then(|x| x.as_i64()).unwrap_or(0) };
        let tok_url = format!("{base}/api/token/?p=0&size=100");
        let mut req = agent().get(&tok_url);
        if !access_token.is_empty() {
            req = req.set("Authorization", &format!("Bearer {access_token}"));
        }
        if uid > 0 {
            req = req.set("New-Api-User", &uid.to_string());
        }
        if !cookie.is_empty() {
            req = req.set("Cookie", &cookie);
        }
        match call_json(req) {
            Ok(tv) => {
                if tv.get("success").and_then(|b| b.as_bool()).unwrap_or(true) {
                    keys = parse_token_items(&tv);
                    if keys.is_empty() {
                        notice = Some("账号下还没有 API Key，请先在控制台创建一个，或改用手动粘贴 Key。".into());
                    }
                } else {
                    let m = tv.get("message").and_then(|x| x.as_str()).unwrap_or("读取失败");
                    notice = Some(format!("读取 Key 列表失败（{m}），请改为手动粘贴 Key。"));
                }
            }
            Err(e) => notice = Some(format!("读取 Key 列表失败（{e}），请改为手动粘贴 Key。")),
        }
    }

    Ok(SiteLogin {
        ok: true,
        user: user_info,
        keys,
        access_token,
        notice,
    })
}
