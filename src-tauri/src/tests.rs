use crate::adapters::{self, agy, ccswitch, claude, claude_desktop, codebuddy, codex, copilot_cli, dsh, gemini_cli, grok_build, hermes, kimi, mcode, models_json, omp, openclaw, opencode, pi, qoder, workbuddy, zcode, Ctx, WriteJob, SLUG};
use crate::fsutil::{mask, strip_jsonc};
use crate::model::Settings;
use rusqlite::Connection;
use std::path::PathBuf;

fn tmp_home(tag: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("evanone-connect-test-{tag}-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn ctx() -> Ctx {
    let mut s = Settings::default();
    s.provider_name = "Evanone".into();
    s.base_anthropic = "https://api.evanone.com".into();
    s.base_openai = "https://api.evanone.com/v1".into();
    s.opencode_models = vec!["claude-sonnet-4-6".into(), "claude-opus-4-6".into()];
    Ctx::from("sk-test-1234567890abcdef", &s)
}

fn writes_of(out: &adapters::AdapterOutput, path: &std::path::Path) -> Option<String> {
    out.writes.iter().find_map(|w| match w {
        WriteJob::File { path: p, content } if p == path => Some(content.clone()),
        _ => None,
    })
}

#[test]
fn mask_hides_middle() {
    assert_eq!(mask("sk-1234567890abcdef"), "sk-1••••cdef");
    assert_eq!(mask(""), "（未设置）");
    assert_eq!(mask("short"), "••••");
}

#[test]
fn strip_jsonc_removes_comments_and_trailing_commas() {
    let src = r#"{
  // line comment
  "a": "http://not-a-comment", /* block */
  "b": [1, 2, ],
  "c": "x, }",
}"#;
    let out = strip_jsonc(src);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["a"], "http://not-a-comment");
    assert_eq!(v["b"][1], 2);
    assert_eq!(v["c"], "x, }");
}

#[test]
fn claude_modifies_existing_and_keeps_other_keys() {
    let home = tmp_home("claude");
    let dir = home.join(".claude");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("settings.json");
    std::fs::write(
        &p,
        r#"{"permissions":{"allow":["Bash(ls)"]},"env":{"ANTHROPIC_API_KEY":"sk-old-key-000000","FOO":"bar"}}"#,
    )
    .unwrap();

    let out = claude::build(&home, &ctx());
    assert!(out.plan.ok, "plan err: {:?}", out.plan.error);
    let content = writes_of(&out, &p).expect("should write");
    let v: serde_json::Value = serde_json::from_str(&content).unwrap();
    assert_eq!(v["env"]["ANTHROPIC_BASE_URL"], "https://api.evanone.com");
    assert_eq!(v["env"]["ANTHROPIC_AUTH_TOKEN"], "sk-test-1234567890abcdef");
    assert!(v["env"].get("ANTHROPIC_API_KEY").is_none(), "old API_KEY should be removed");
    assert_eq!(v["env"]["FOO"], "bar");
    assert_eq!(v["permissions"]["allow"][0], "Bash(ls)");
    assert_eq!(out.plan.files[0].action, "modify");
    // 修改明细里不应出现完整 Key
    let dump = serde_json::to_string(&out.plan).unwrap();
    assert!(!dump.contains("sk-test-1234567890abcdef"));
    assert!(!dump.contains("sk-old-key-000000"));
}

#[test]
fn claude_is_idempotent_and_creates_from_scratch() {
    let home = tmp_home("claude2");
    let p = home.join(".claude").join("settings.json");
    let out = claude::build(&home, &ctx());
    assert_eq!(out.plan.files[0].action, "create");
    let content = writes_of(&out, &p).unwrap();
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, &content).unwrap();

    let out2 = claude::build(&home, &ctx());
    assert_eq!(out2.plan.files[0].action, "unchanged");
    assert!(out2.writes.is_empty());
}

#[test]
fn claude_refuses_broken_json() {
    let home = tmp_home("claude3");
    let dir = home.join(".claude");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("settings.json"), "{ not json").unwrap();
    let out = claude::build(&home, &ctx());
    assert!(!out.plan.ok);
    assert!(out.writes.is_empty());
}

#[test]
fn codex_preserves_comments_and_other_sections() {
    let home = tmp_home("codex");
    let dir = home.join(".codex");
    std::fs::create_dir_all(&dir).unwrap();
    let cfg = dir.join("config.toml");
    std::fs::write(
        &cfg,
        "# my comment\nmodel = \"gpt-5.5\"\nmodel_provider = \"custom\"\n\n[model_providers.custom]\nname = \"Pixel\"\nbase_url = \"https://ai-pixel.online\"\nwire_api = \"responses\"\n\n[mcp_servers.foo]\ncommand = \"npx\"\n",
    )
    .unwrap();
    let auth = dir.join("auth.json");
    std::fs::write(&auth, r#"{"OPENAI_API_KEY":"sk-old-0000000000","tokens":{"id":"keepme"}}"#).unwrap();

    let out = codex::build(&home, &ctx());
    assert!(out.plan.ok, "plan err: {:?}", out.plan.error);
    let new_cfg = writes_of(&out, &cfg).expect("cfg should change");
    assert!(new_cfg.contains("# my comment"), "comment must be preserved:\n{new_cfg}");
    assert!(new_cfg.contains("model_provider = \"evanone\""));
    assert!(new_cfg.contains("[model_providers.custom]"), "old provider table kept");
    assert!(new_cfg.contains("[mcp_servers.foo]"), "mcp kept");
    let doc: toml_edit::DocumentMut = new_cfg.parse().unwrap();
    let ev = &doc["model_providers"]["evanone"];
    assert_eq!(ev["base_url"].as_str().unwrap(), "https://api.evanone.com/v1");
    assert_eq!(ev["wire_api"].as_str().unwrap(), "responses");
    assert_eq!(ev["requires_openai_auth"].as_bool().unwrap(), true);

    let new_auth = writes_of(&out, &auth).expect("auth should change");
    let av: serde_json::Value = serde_json::from_str(&new_auth).unwrap();
    assert_eq!(av["OPENAI_API_KEY"], "sk-test-1234567890abcdef");
    assert_eq!(av["tokens"]["id"], "keepme");

    let cat = dir.join("evanone-model-catalog.json");
    let new_cat = writes_of(&out, &cat).expect("catalog should be written");
    let catv: serde_json::Value = serde_json::from_str(&new_cat).unwrap();
    assert_eq!(catv["models"].as_array().unwrap().len(), 2);
    assert_eq!(catv["models"][0]["slug"], "claude-sonnet-4-6");
    assert!(catv["models"][0]["base_instructions"].is_string(), "base_instructions is required by Codex");
    assert_eq!(catv["models"][0]["shell_type"], "shell_command");
    assert_eq!(catv["models"][0]["visibility"], "list");
    assert_eq!(doc["model_catalog_json"].as_str().unwrap(), "evanone-model-catalog.json");
    assert_eq!(doc["model"].as_str().unwrap(), "claude-sonnet-4-6");

    // 回写后应幂等
    std::fs::write(&cfg, &new_cfg).unwrap();
    std::fs::write(&auth, &new_auth).unwrap();
    std::fs::write(&cat, &new_cat).unwrap();
    let out2 = codex::build(&home, &ctx());
    assert!(out2.writes.is_empty(), "second run should be a no-op");
}

#[test]
fn codex_respects_custom_model_catalog_pointer() {
    let home = tmp_home("codex-catalog-guard");
    let dir = home.join(".codex");
    std::fs::create_dir_all(&dir).unwrap();
    let cfg = dir.join("config.toml");
    std::fs::write(
        &cfg,
        "model_catalog_json = \"my-own-catalog.json\"\nmodel_provider = \"custom\"\n",
    )
    .unwrap();
    let out = codex::build(&home, &ctx());
    assert!(out.plan.ok);
    assert!(out.plan.warnings.iter().any(|w| w.contains("自定义目录")));
    let new_cfg = writes_of(&out, &cfg).unwrap();
    assert!(new_cfg.contains("model_catalog_json = \"my-own-catalog.json\""), "pointer untouched");
    assert!(writes_of(&out, &dir.join("evanone-model-catalog.json")).is_none(), "no catalog generated");
}

#[test]
fn codex_refuses_broken_toml() {
    let home = tmp_home("codex2");
    let dir = home.join(".codex");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("config.toml"), "model_provider = [unclosed").unwrap();
    let out = codex::build(&home, &ctx());
    assert!(!out.plan.ok);
    assert!(out.writes.is_empty());
}

#[test]
fn opencode_creates_v2_config() {
    let home = tmp_home("opencode");
    let p = home.join(".config").join("opencode").join("opencode.json");
    let out = opencode::build(&home, &ctx());
    assert!(out.plan.ok, "plan err: {:?}", out.plan.error);
    assert_eq!(out.plan.files[0].action, "create");
    let content = writes_of(&out, &p).unwrap();
    let v: serde_json::Value = serde_json::from_str(&content).unwrap();
    let prov = &v["providers"][SLUG];
    assert_eq!(prov["package"], "@opencode/ai/providers/anthropic-compatible");
    assert_eq!(prov["settings"]["baseURL"], "https://api.evanone.com/v1");
    assert_eq!(prov["settings"]["apiKey"], "sk-test-1234567890abcdef");
    assert!(prov["models"]["claude-sonnet-4-6"].is_object());
    assert_eq!(v["model"], "evanone/claude-sonnet-4-6");
}

#[test]
fn opencode_merges_with_existing_providers() {
    let home = tmp_home("opencode2");
    let dir = home.join(".config").join("opencode");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("opencode.json");
    std::fs::write(&p, r#"{"providers":{"other":{"name":"Other","package":"x"}}}"#).unwrap();
    let out = opencode::build(&home, &ctx());
    let content = writes_of(&out, &p).unwrap();
    let v: serde_json::Value = serde_json::from_str(&content).unwrap();
    assert!(v["providers"]["other"].is_object(), "existing provider kept");
    assert!(v["providers"][SLUG].is_object());
}

#[test]
fn opencode_jsonc_is_parsed_and_warned() {
    let home = tmp_home("opencode3");
    let dir = home.join(".config").join("opencode");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("opencode.jsonc");
    std::fs::write(&p, "{\n  // comment\n  \"theme\": \"dark\",\n  \"providers\": {}\n}\n").unwrap();
    let out = opencode::build(&home, &ctx());
    assert!(out.plan.ok, "plan err: {:?}", out.plan.error);
    assert!(!out.plan.warnings.is_empty());
    let content = writes_of(&out, &p).unwrap();
    let v: serde_json::Value = serde_json::from_str(&content).unwrap();
    assert_eq!(v["theme"], "dark");
    assert!(v["providers"][SLUG].is_object());
}

fn fake_ccswitch_db(home: &std::path::Path) -> PathBuf {
    let dir = home.join(".cc-switch");
    std::fs::create_dir_all(&dir).unwrap();
    let db = dir.join("cc-switch.db");
    let conn = Connection::open(&db).unwrap();
    conn.execute_batch(
        "CREATE TABLE providers (
            id TEXT NOT NULL, app_type TEXT NOT NULL, name TEXT NOT NULL, settings_config TEXT NOT NULL,
            website_url TEXT, category TEXT, created_at INTEGER, sort_index INTEGER, notes TEXT, icon TEXT,
            icon_color TEXT, meta TEXT NOT NULL, is_current BOOLEAN NOT NULL, in_failover_queue BOOLEAN NOT NULL,
            cost_multiplier TEXT NOT NULL, limit_daily_usd TEXT, limit_monthly_usd TEXT, provider_type TEXT,
            PRIMARY KEY (id, app_type)
        );
        INSERT INTO providers (id, app_type, name, settings_config, website_url, category, created_at, sort_index, meta, is_current, in_failover_queue, cost_multiplier)
        VALUES ('codex-official','codex','OpenAI Official','{\"auth\":{},\"config\":\"\"}','https://chatgpt.com/codex','official',1,0,'{}',1,0,'1.0');",
    )
    .unwrap();
    drop(conn);
    db
}

#[test]
fn ccswitch_insert_then_undo() {
    let home = tmp_home("ccs");
    let db = fake_ccswitch_db(&home);
    let out = ccswitch::build(&home, &ctx());
    assert!(out.plan.ok, "plan err: {:?}", out.plan.error);
    assert_eq!(out.plan.files[0].action, "db");
    assert_eq!(out.plan.files[0].changes.len(), 2);

    let mut rows = None;
    for w in &out.writes {
        if let WriteJob::CcRows { db: d, rows: r } = w {
            assert_eq!(d, &db);
            rows = Some(r);
        }
    }
    let rows = rows.expect("should have cc rows");
    let tx_dir = home.join("tx");
    let undo = ccswitch::apply_rows(&db, rows, &tx_dir).unwrap();

    let conn = Connection::open(&db).unwrap();
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM providers", [], |r| r.get(0)).unwrap();
    assert_eq!(count, 3);
    let cfg: String = conn
        .query_row("SELECT settings_config FROM providers WHERE id='evanone-codex'", [], |r| r.get(0))
        .unwrap();
    let v: serde_json::Value = serde_json::from_str(&cfg).unwrap();
    assert_eq!(v["auth"]["OPENAI_API_KEY"], "sk-test-1234567890abcdef");
    assert!(v["config"].as_str().unwrap().contains("base_url = \"https://api.evanone.com/v1\""));
    let cur: i64 = conn
        .query_row("SELECT is_current FROM providers WHERE id='evanone-claude'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(cur, 0, "new provider must not steal current");
    drop(conn);

    // 再跑一次 build 应为无改动（幂等）
    let out2 = ccswitch::build(&home, &ctx());
    assert!(out2.writes.is_empty(), "second run should be a no-op");

    // 回滚后只剩官方供应商
    ccswitch::undo(&db, &undo).unwrap();
    let conn = Connection::open(&db).unwrap();
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM providers", [], |r| r.get(0)).unwrap();
    assert_eq!(count, 1);
}

#[test]
fn ccswitch_update_restores_old_row_on_undo() {
    let home = tmp_home("ccs2");
    let db = fake_ccswitch_db(&home);
    {
        let conn = Connection::open(&db).unwrap();
        conn.execute(
            "INSERT INTO providers (id, app_type, name, settings_config, website_url, category, created_at, sort_index, meta, is_current, in_failover_queue, cost_multiplier)
             VALUES ('evanone-claude','claude','Old Name','{\"env\":{\"ANTHROPIC_BASE_URL\":\"https://old\"}}','https://evanone.com',NULL,5,7,'{}',1,0,'1.0')",
            [],
        )
        .unwrap();
    }
    let out = ccswitch::build(&home, &ctx());
    assert!(out.plan.ok);
    let rows = out
        .writes
        .iter()
        .find_map(|w| match w {
            WriteJob::CcRows { rows, .. } => Some(rows),
            _ => None,
        })
        .unwrap();
    let undo = ccswitch::apply_rows(&db, rows, &home.join("tx")).unwrap();
    {
        let conn = Connection::open(&db).unwrap();
        let (name, cur): (String, i64) = conn
            .query_row("SELECT name, is_current FROM providers WHERE id='evanone-claude'", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(name, "Evanone");
        assert_eq!(cur, 1, "is_current must be preserved on update");
    }
    ccswitch::undo(&db, &undo).unwrap();
    let conn = Connection::open(&db).unwrap();
    let (name, cfg): (String, String) = conn
        .query_row("SELECT name, settings_config FROM providers WHERE id='evanone-claude'", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!(name, "Old Name");
    assert!(cfg.contains("https://old"));
}

#[test]
fn ccswitch_missing_db_is_graceful() {
    let home = tmp_home("ccs3");
    let out = ccswitch::build(&home, &ctx());
    assert!(!out.plan.ok);
    assert!(out.plan.error.unwrap().contains("cc-switch.db"));
}

#[test]
fn end_to_end_apply_then_rollback() {
    let home = tmp_home("e2e");
    // claude: 已有 settings.json（带 hooks 与其它 env）
    std::fs::create_dir_all(home.join(".claude")).unwrap();
    let claude_p = home.join(".claude").join("settings.json");
    let original = r#"{"hooks":{"Stop":["echo hi"]},"env":{"FOO":"1"}}"#.to_string();
    std::fs::write(&claude_p, &original).unwrap();
    // codex: 带注释的 config.toml + 已有 auth.json
    std::fs::create_dir_all(home.join(".codex")).unwrap();
    let cfg_p = home.join(".codex").join("config.toml");
    let cfg_orig = "# keep me\nmodel = \"gpt-5.5\"\n".to_string();
    std::fs::write(&cfg_p, &cfg_orig).unwrap();
    let auth_p = home.join(".codex").join("auth.json");
    let auth_orig = r#"{"OPENAI_API_KEY":"sk-old-0000000000"}"#.to_string();
    std::fs::write(&auth_p, &auth_orig).unwrap();
    // ccswitch 假库
    let db = fake_ccswitch_db(&home);
    // opencode 尚未创建

    let state = crate::AppState {
        home: home.clone(),
        data_dir: home.join(".appdata"),
    };
    let targets: Vec<String> = ["claude_code", "codex", "opencode", "ccswitch"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let mut settings = Settings::default();
    settings.opencode_models = vec!["claude-sonnet-4-6".into()];
    let res = crate::do_apply(&state, "sk-test-1234567890abcdef".into(), settings, targets);
    assert!(res.can_rollback);
    assert!(!res.tx_id.is_empty());
    for r in &res.results {
        assert!(r.ok, "{} 写入失败：{}", r.name, r.message);
    }

    // 校验写入结果
    let cv: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&claude_p).unwrap()).unwrap();
    assert_eq!(cv["env"]["ANTHROPIC_AUTH_TOKEN"], "sk-test-1234567890abcdef");
    assert_eq!(cv["env"]["FOO"], "1");
    assert_eq!(cv["hooks"]["Stop"][0], "echo hi");
    let cfg_now = std::fs::read_to_string(&cfg_p).unwrap();
    assert!(cfg_now.contains("# keep me"));
    assert!(cfg_now.contains("[model_providers.evanone]"));
    assert!(cfg_now.contains("model_catalog_json = \"evanone-model-catalog.json\""));
    let cat = home.join(".codex").join("evanone-model-catalog.json");
    assert!(cat.is_file(), "Codex 模型目录应被创建");
    let op = home.join(".config").join("opencode").join("opencode.json");
    assert!(op.is_file(), "opencode 配置应被创建");
    {
        let conn = Connection::open(&db).unwrap();
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM providers WHERE id LIKE 'evanone-%'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 2);
    }
    // 事务记录已落盘
    assert!(state.data_dir.join("transactions").join(format!("{}.json", res.tx_id)).is_file());

    // 回滚
    let rb = crate::do_rollback(&state, &res.tx_id).unwrap();
    for r in &rb {
        assert!(r.ok, "{} 回滚失败：{}", r.name, r.message);
    }
    assert_eq!(std::fs::read_to_string(&claude_p).unwrap(), original);
    assert_eq!(std::fs::read_to_string(&cfg_p).unwrap(), cfg_orig);
    assert_eq!(std::fs::read_to_string(&auth_p).unwrap(), auth_orig);
    assert!(!op.exists(), "新建的 opencode 配置应在回滚时被删除");
    assert!(!cat.exists(), "新建的 Codex 模型目录应在回滚时被删除");
    {
        let conn = Connection::open(&db).unwrap();
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM providers WHERE id LIKE 'evanone-%'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0);
    }
    // 重复回滚应被拒绝
    assert!(crate::do_rollback(&state, &res.tx_id).is_err());
}

#[test]
fn validation_rejects_bad_input() {
    let mut s = Settings::default();
    s.base_anthropic = "ftp://x".into();
    let c = Ctx::from("sk-1234567890", &s);
    assert!(c.validation_error().is_some());
    let c2 = Ctx::from("", &s);
    assert!(c2.validation_error().is_some());
    let c3 = Ctx::from("sk-1234567890", &Settings::default());
    assert!(c3.validation_error().is_none());
}


/* -------------------- 网络接口（本地 Mock 服务器） -------------------- */

use std::io::{Read, Write};
use std::net::TcpListener;

struct MockServer {
    base: String,
    _h: std::thread::JoinHandle<()>,
}

fn mock_server<F>(n: usize, handler: F) -> MockServer
where
    F: Fn(&str, &str, &str) -> (u16, String) + Send + Sync + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let h = std::thread::spawn(move || {
        for _ in 0..n {
            let Ok((mut stream, _)) = listener.accept() else { break };
            let mut buf: Vec<u8> = Vec::new();
            let mut tmp = [0u8; 4096];
            let mut header_end = None;
            loop {
                let k = stream.read(&mut tmp).unwrap_or(0);
                if k == 0 {
                    break;
                }
                buf.extend_from_slice(&tmp[..k]);
                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    header_end = Some(pos);
                    break;
                }
            }
            let Some(he) = header_end else { continue };
            let head = String::from_utf8_lossy(&buf[..he]).to_string();
            let mut lines = head.split("\r\n");
            let req_line = lines.next().unwrap_or("");
            let mut parts = req_line.split_whitespace();
            let method = parts.next().unwrap_or("").to_string();
            let path = parts.next().unwrap_or("").to_string();
            let mut content_len = 0usize;
            for l in lines {
                if let Some((k, v)) = l.split_once(':') {
                    if k.eq_ignore_ascii_case("content-length") {
                        content_len = v.trim().parse().unwrap_or(0);
                    }
                }
            }
            while buf.len() < he + 4 + content_len {
                let k = stream.read(&mut tmp).unwrap_or(0);
                if k == 0 {
                    break;
                }
                buf.extend_from_slice(&tmp[..k]);
            }
            let end = (he + 4 + content_len).min(buf.len());
            let body = String::from_utf8_lossy(&buf[he + 4..end]).to_string();
            let (status, resp_body) = handler(&method, &path, &body);
            let resp = format!(
                "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp_body}",
                resp_body.as_bytes().len()
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.flush();
        }
    });
    MockServer {
        base: format!("http://127.0.0.1:{port}"),
        _h: h,
    }
}

#[test]
fn fetch_models_openai_style() {
    let srv = mock_server(1, |_m, path, _b| {
        assert!(path.ends_with("/v1/models"), "unexpected path {path}");
        (
            200,
            r#"{"object":"list","data":[{"id":"claude-sonnet-4-6"},{"id":"gpt-5.4-codex"},{"id":"claude-opus-4-6"}]}"#.into(),
        )
    });
    let r = crate::net::fetch_models(&format!("{}/v1", srv.base), &srv.base, "sk-test-1234567890", "", "openai").unwrap();
    assert_eq!(r.models, vec!["claude-opus-4-6", "claude-sonnet-4-6", "gpt-5.4-codex"]);
    assert!(r.source.ends_with("/v1/models"));
}

#[test]
fn fetch_models_falls_back_to_anthropic() {
    let srv = mock_server(3, |_m, path, _b| {
        if path == "/v1/models" {
            (200, r#"{"data":[{"id":"claude-sonnet-4-6","display_name":"Sonnet"}]}"#.into())
        } else {
            (404, r#"{"error":"not found"}"#.into())
        }
    });
    let r = crate::net::fetch_models(&format!("{}/oa", srv.base), &srv.base, "sk-test-1234567890", "", "openai").unwrap();
    assert_eq!(r.models, vec!["claude-sonnet-4-6"]);
    assert!(r.source.ends_with("/v1/models"));
    assert!(!r.tried.is_empty());
}

#[test]
fn fetch_models_reports_errors_when_both_fail() {
    let srv = mock_server(3, |_m, _p, _b| (401, r#"{"error":"invalid key"}"#.into()));
    let e = crate::net::fetch_models(&srv.base, &srv.base, "sk-test-1234567890", "", "openai").unwrap_err();
    assert!(e.contains("没能获取到模型列表"));
    assert!(e.contains("401"));
}

#[test]
fn site_login_and_keys() {
    let srv = mock_server(2, |m, path, _body| match (m, path) {
        ("POST", "/api/user/login") => (
            200,
            r#"{"success":true,"message":"","data":{"id":7,"username":"alice","display_name":"Alice","quota":2500000,"used_quota":500000,"group":"default","access_token":"tok123"}}"#.into(),
        ),
        ("GET", p) if p.starts_with("/api/token/") => (
            200,
            r#"{"success":true,"data":{"items":[{"id":3,"name":"默认","key":"abc123def456","status":1,"unlimited_quota":true,"remain_quota":0}]}}"#.into(),
        ),
        _ => (404, "{}".into()),
    });
    let r = crate::net::site_login(&srv.base, "alice", "pw").unwrap();
    assert!(r.ok);
    assert_eq!(r.user.id, 7);
    assert_eq!(r.user.username, "alice");
    assert!((r.user.balance - 5.0).abs() < 1e-9);
    assert_eq!(r.keys.len(), 1);
    assert_eq!(r.keys[0].key, "sk-abc123def456");
    assert_eq!(r.keys[0].masked, "sk-a••••f456");
    assert_eq!(r.access_token, "tok123");
    assert!(r.notice.is_none());
}

#[test]
fn site_login_rejects_wrong_password() {
    let srv = mock_server(1, |_m, _p, _b| (200, r#"{"success":false,"message":"用户名或密码错误"}"#.into()));
    let e = crate::net::site_login(&srv.base, "alice", "bad").unwrap_err();
    assert!(e.contains("用户名或密码错误"));
}

/* -------------------- Claude 桌面版（3p 第三方推理） -------------------- */

#[test]
fn claude_desktop_3p_config_flow() {
    let home = tmp_home("cld");
    let root = home.join("AppData").join("Local").join("Claude-3p");
    let lib = root.join("configLibrary");
    std::fs::create_dir_all(&lib).unwrap();
    std::fs::write(
        root.join("claude_desktop_config.json"),
        r#"{"deploymentMode":"1p","preferences":{"userThemeMode":"system"}}"#,
    )
    .unwrap();
    std::fs::write(lib.join("existing-cc.json"), r#"{"inferenceProvider":"gateway"}"#).unwrap();
    std::fs::write(
        lib.join("_meta.json"),
        r#"{"appliedId":"existing-cc","entries":[{"id":"existing-cc","name":"CC Switch"}]}"#,
    )
    .unwrap();

    let mut c = ctx();
    c.models_enabled = vec!["claude-sonnet-4-6".into(), "claude-opus-4-6".into()];
    let out = claude_desktop::build(&home, &c);
    assert!(out.plan.ok, "plan err: {:?}", out.plan.error);
    assert_eq!(out.writes.len(), 3);

    let mut wrote = std::collections::HashMap::new();
    for w in &out.writes {
        if let WriteJob::File { path, content } = w {
            wrote.insert(path.clone(), content.clone());
        }
    }
    let meta_path = lib.join("_meta.json");
    let meta: serde_json::Value = serde_json::from_str(&wrote[&meta_path]).unwrap();
    let applied = meta["appliedId"].as_str().unwrap().to_string();
    assert_ne!(applied, "existing-cc");
    assert_eq!(meta["entries"].as_array().unwrap().len(), 2);
    assert_eq!(meta["entries"][0]["name"], "CC Switch");

    let prov_path = lib.join(format!("{applied}.json"));
    let prov: serde_json::Value = serde_json::from_str(&wrote[&prov_path]).unwrap();
    assert_eq!(prov["inferenceProvider"], "gateway");
    assert_eq!(prov["inferenceGatewayBaseUrl"], "https://api.evanone.com");
    assert_eq!(prov["inferenceGatewayApiKey"], "sk-test-1234567890abcdef");
    assert_eq!(prov["inferenceGatewayAuthScheme"], "bearer");
    assert_eq!(prov["disableDeploymentModeChooser"], true);
    let models: Vec<&str> = prov["inferenceModels"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["name"].as_str().unwrap())
        .collect();
    assert_eq!(models, vec!["claude-sonnet-4-6", "claude-opus-4-6"]);

    let cfg: serde_json::Value =
        serde_json::from_str(&wrote[&root.join("claude_desktop_config.json")]).unwrap();
    assert_eq!(cfg["deploymentMode"], "3p");
    assert_eq!(cfg["preferences"]["userThemeMode"], "system");

    // 落盘后重跑：幂等、复用同一个条目
    for (p, c) in &wrote {
        std::fs::write(p, c).unwrap();
    }
    let out2 = claude_desktop::build(&home, &c);
    assert!(out2.writes.is_empty(), "second run should be a no-op");
    let meta2: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&meta_path).unwrap()).unwrap();
    assert_eq!(meta2["entries"].as_array().unwrap().len(), 2, "must reuse entry, not append");
}

#[test]
fn claude_desktop_missing_dir_is_graceful() {
    let home = tmp_home("cld2");
    let out = claude_desktop::build(&home, &ctx());
    assert!(!out.plan.ok);
    assert!(out.plan.error.unwrap().contains("Claude-3p"));
}

#[test]
fn enabled_models_filters_disabled() {
    let mut s = Settings::default();
    s.models = vec!["a".into(), "b".into(), "c".into()];
    s.disabled_models = vec!["b".into()];
    assert_eq!(s.enabled_models(), vec!["a", "c"]);
    s.models.clear();
    s.opencode_models = vec!["x".into()];
    assert_eq!(s.enabled_models(), vec!["x"]);
}

/// 用真实主目录打印一次探测结果（仅本机核对用）：cargo test detect_real_home -- --ignored --nocapture
#[test]
#[ignore]
fn detect_real_home_snapshot() {
    let home = std::env::var("USERPROFILE").map(PathBuf::from).unwrap_or_default();
    for t in adapters::detect_all(&home) {
        let surfs: Vec<String> = t
            .surfaces
            .iter()
            .map(|s| format!("{}={}", s.name, s.installed))
            .collect();
        println!(
            "{:<16} supported={:<5} installed={:<5} surfaces=[{}]",
            t.id, t.supported, t.installed, surfs.join(", ")
        );
    }
}

/// 用与产品完全相同的 Agent 访问真实 HTTPS，确认 TLS 后端生效（需联网）：
/// cargo test https_smoke -- --ignored --nocapture
#[test]
#[ignore]
fn https_smoke_works() {
    let r = crate::net::agent()
        .get("https://rsproxy.cn/index/config.json")
        .call();
    match r {
        Ok(resp) => println!("https ok, status={}", resp.status()),
        Err(e) => panic!("https request failed: {e}"),
    }
}


#[test]
fn settings_roundtrip_and_fallback_dir() {
    let home = tmp_home("settings");
    // 主目录不可用（这里故意给一个已存在的普通文件当目录）→ 应退回 home/AppData/Local/com.evanone.connect
    let bad_primary = home.join("not-a-dir");
    std::fs::write(&bad_primary, b"x").unwrap();
    let data_dir = crate::resolve_data_dir(bad_primary, &home);
    assert!(data_dir.ends_with("com.evanone.connect"), "fallback dir = {}", data_dir.display());
    assert_ne!(data_dir, home.join("not-a-dir"));

    let mut s = Settings::default();
    s.models = vec!["m1".into(), "m2".into()];
    s.disabled_models = vec!["m2".into(), "ghost".into()];
    s.username = "lin6820".into();
    s.login_mode = "account".into();
    s.remember_key = true;
    s.saved_key = "sk-keep-0123456789".into();
    crate::save_settings_impl(&data_dir, s.clone()).unwrap();
    assert!(data_dir.join("settings.json").is_file());

    let loaded = crate::load_settings_impl(&data_dir);
    assert_eq!(loaded.username, "lin6820");
    assert_eq!(loaded.login_mode, "account");
    assert_eq!(loaded.models, vec!["m1", "m2"]);
    assert_eq!(loaded.disabled_models, vec!["m2"], "unknown disabled ids are dropped");
    assert_eq!(loaded.saved_key, "sk-keep-0123456789");

    // 未勾选记住 Key 时不落盘
    let mut s2 = s.clone();
    s2.remember_key = false;
    crate::save_settings_impl(&data_dir, s2).unwrap();
    let raw = std::fs::read_to_string(data_dir.join("settings.json")).unwrap();
    assert!(!raw.contains("sk-keep-0123456789"));
}

/// 用与产品相同的代码路径请求真实站点（错误账号），验证 TLS / 端点 / 错误解析（需联网）：
/// cargo test real_site -- --ignored --nocapture
#[test]
#[ignore]
fn real_site_login_wrong_creds() {
    let r = crate::net::site_login("https://evanone.com", "__probe_not_exist__", "wrong-password-123");
    match r {
        Err(e) => {
            println!("site_login err = {e}");
            assert!(e.contains("登录失败"), "unexpected error: {e}");
        }
        Ok(_) => panic!("unexpected login success"),
    }
}

#[test]
#[ignore]
fn real_fetch_models_invalid_key() {
    let e = crate::net::fetch_models("https://api.evanone.com/v1", "https://api.evanone.com", "sk-invalid-probe-000000", "", "openai")
        .unwrap_err();
    println!("fetch_models err = {e}");
    assert!(e.contains("没能获取到模型列表") && e.contains("401"), "unexpected error: {e}");
}


/* -------------------- 第二批适配器（Gemini / WorkBuddy / CodeBuddy / OpenClaw / Hermes / pi） -------------------- */

#[test]
fn gemini_env_merges_and_preserves() {
    let home = tmp_home("gem");
    let dir = home.join(".gemini");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(".env");
    std::fs::write(&p, "# my gemini env\nFOO=bar\nexport GEMINI_API_KEY=old-key-000000\nGEMINI_MODEL=gemini-old\n").unwrap();

    let mut c = ctx();
    c.gemini_model = "gemini-2.5-pro".into();
    let out = gemini_cli::build(&home, &c);
    assert!(out.plan.ok, "plan err: {:?}", out.plan.error);
    let content = writes_of(&out, &p).expect("should write");
    assert!(content.contains("FOO=bar"), "other vars kept:\n{content}");
    assert!(content.contains("# my gemini env"));
    assert!(content.contains("GEMINI_API_KEY=sk-test-1234567890abcdef"));
    assert!(content.contains("GOOGLE_GEMINI_BASE_URL=https://api.evanone.com"));
    assert!(content.contains("GEMINI_MODEL=gemini-2.5-pro"));
    assert!(!content.contains("old-key-000000"));
    let dump = serde_json::to_string(&out.plan).unwrap();
    assert!(!dump.contains("sk-test-1234567890abcdef"), "key must be masked in plan");

    std::fs::write(&p, content).unwrap();
    let out2 = gemini_cli::build(&home, &c);
    assert!(out2.writes.is_empty(), "second run should be a no-op");
}

#[test]
fn workbuddy_models_json_additive_and_idempotent() {
    let home = tmp_home("wb");
    let dir = home.join(".workbuddy");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("models.json");
    std::fs::write(
        &p,
        r#"{"models":[{"id":"user-model","name":"Mine","vendor":"Me","url":"https://x/v1/chat/completions","apiKey":"sk-user"},
                      {"id":"stale","name":"Evanone","vendor":"Evanone","url":"https://old","apiKey":"sk-x","ccSwitchProviderId":"evanone"}],
            "availableModels":["user-model"]}"#,
    )
    .unwrap();

    let spec = models_json::Spec { id: workbuddy::ID, name: workbuddy::NAME, desc: workbuddy::DESC, hint: workbuddy::HINT };
    let out = models_json::build(&spec, &p, &ctx());
    assert!(out.plan.ok, "plan err: {:?}", out.plan.error);
    let content = writes_of(&out, &p).expect("should write");
    let v: serde_json::Value = serde_json::from_str(&content).unwrap();
    let arr = v["models"].as_array().unwrap();
    // 用户条目保留 + 旧的 evanone 条目被替换为 2 个启用模型
    assert_eq!(arr.len(), 3);
    assert_eq!(arr[0]["id"], "user-model");
    let ours: Vec<&serde_json::Value> = arr.iter().filter(|e| e["ccSwitchProviderId"] == "evanone").collect();
    assert_eq!(ours.len(), 2);
    assert_eq!(ours[0]["id"], "claude-sonnet-4-6");
    assert_eq!(ours[0]["url"], "https://api.evanone.com/v1"); // WorkBuddy：url 写到 /v1（与实测一致）
    assert_eq!(ours[0]["apiKey"], "sk-test-1234567890abcdef");
    assert_eq!(ours[0]["vendor"], "Evanone");
    // availableModels 非空 → 追加我们的模型
    let avail: Vec<&str> = v["availableModels"].as_array().unwrap().iter().map(|x| x.as_str().unwrap()).collect();
    assert_eq!(avail, vec!["user-model", "claude-sonnet-4-6", "claude-opus-4-6"]);

    std::fs::write(&p, content).unwrap();
    let out2 = models_json::build(&spec, &p, &ctx());
    assert!(out2.writes.is_empty(), "second run should be a no-op");
}

#[test]
fn codebuddy_models_json_creates_from_scratch() {
    let home = tmp_home("cb");
    let p = home.join(".codebuddy").join("models.json");
    let spec = models_json::Spec { id: codebuddy::ID, name: codebuddy::NAME, desc: codebuddy::DESC, hint: codebuddy::HINT };
    let out = models_json::build(&spec, &p, &ctx());
    assert!(out.plan.ok, "plan err: {:?}", out.plan.error);
    let content = writes_of(&out, &p).expect("should create");
    let v: serde_json::Value = serde_json::from_str(&content).unwrap();
    assert_eq!(v["models"].as_array().unwrap().len(), 2);
    assert_eq!(v["models"][0]["id"], "claude-sonnet-4-6");
}

#[test]
fn models_json_without_enabled_models_is_noop_with_warning() {
    let home = tmp_home("wb2");
    let mut c = ctx();
    c.models_enabled = vec![];
    let spec = models_json::Spec { id: workbuddy::ID, name: workbuddy::NAME, desc: workbuddy::DESC, hint: workbuddy::HINT };
    let out = models_json::build(&spec, &home.join("models.json"), &c);
    assert!(out.plan.ok);
    assert!(out.writes.is_empty());
    assert!(!out.plan.warnings.is_empty());
}

#[test]
fn openclaw_json5_merge_and_primary() {
    let home = tmp_home("oc");
    let dir = home.join(".openclaw");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("openclaw.json");
    std::fs::write(
        &p,
        "{\n  // 用户注释\n  gateway: { mode: 'local', port: 18789 },\n  models: { mode: 'merge', providers: { other: { baseUrl: 'https://o/v1', apiKey: 'k', api: 'openai-completions', models: [{ id: 'm1' }] } } },\n  agents: { defaults: { model: { primary: 'other/m1' } } },\n}\n",
    )
    .unwrap();

    let out = openclaw::build(&home, &ctx());
    assert!(out.plan.ok, "plan err: {:?}", out.plan.error);
    let content = writes_of(&out, &p).expect("should write");
    let v: serde_json::Value = serde_json::from_str(&content).unwrap();
    assert_eq!(v["gateway"]["port"], 18789);
    assert_eq!(v["models"]["providers"]["other"]["baseUrl"], "https://o/v1");
    let ev = &v["models"]["providers"][SLUG];
    assert_eq!(ev["baseUrl"], "https://api.evanone.com/v1");
    assert_eq!(ev["apiKey"], "sk-test-1234567890abcdef");
    assert_eq!(ev["api"], "openai-completions");
    assert_eq!(ev["models"][0]["id"], "claude-sonnet-4-6");
    assert_eq!(v["agents"]["defaults"]["model"]["primary"], "evanone/claude-sonnet-4-6");
    assert!(!out.plan.warnings.is_empty(), "json5 comment loss should be warned");

    std::fs::write(&p, content).unwrap();
    let out2 = openclaw::build(&home, &ctx());
    assert!(out2.writes.is_empty(), "second run should be a no-op");
}

#[test]
fn hermes_yaml_merge_and_idempotent() {
    let home = tmp_home("hm");
    let dir = home.join("AppData").join("Local").join("hermes");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("config.yaml");
    std::fs::write(
        &p,
        "model:\n  default: old/model\n  provider: openrouter\n  base_url: https://openrouter.ai/api/v1\nagent:\n  max_turns: 50\ncustom_providers:\n  - name: openrouter\n    base_url: https://openrouter.ai/api/v1\n    api_key: sk-or-x\n",
    )
    .unwrap();

    let out = hermes::build(&home, &ctx());
    assert!(out.plan.ok, "plan err: {:?}", out.plan.error);
    let content = writes_of(&out, &p).expect("should write");
    let v: serde_json::Value = serde_yaml::from_str(&content).unwrap();
    assert_eq!(v["model"]["provider"], "evanone");
    assert_eq!(v["model"]["default"], "claude-sonnet-4-6");
    assert_eq!(v["model"]["base_url"], "https://api.evanone.com/v1");
    assert_eq!(v["agent"]["max_turns"], 50);
    let cps = v["custom_providers"].as_array().unwrap();
    assert_eq!(cps.len(), 2);
    assert_eq!(cps[0]["name"], "openrouter");
    let ours = cps.iter().find(|x| x["name"] == "Evanone").expect("our entry");
    assert_eq!(ours["base_url"], "https://api.evanone.com/v1");
    assert_eq!(ours["api_key"], "sk-test-1234567890abcdef");
    assert_eq!(ours["model"], "claude-sonnet-4-6");
    assert!(ours["models"].get("claude-opus-4-6").is_some());
    assert!(!out.plan.warnings.is_empty(), "yaml comment loss warning expected");

    std::fs::write(&p, content).unwrap();
    let out2 = hermes::build(&home, &ctx());
    assert!(out2.writes.is_empty(), "second run should be a no-op");
}

#[test]
fn pi_models_merge_and_idempotent() {
    let home = tmp_home("pi");
    let dir = home.join(".pi").join("agent");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("models.json");
    std::fs::write(&p, r#"{"providers":{"anthropic":{"baseUrl":"https://api.anthropic.com","apiKey":"x"}}}"#).unwrap();

    let out = pi::build(&home, &ctx());
    assert!(out.plan.ok, "plan err: {:?}", out.plan.error);
    let content = writes_of(&out, &p).expect("should write");
    let v: serde_json::Value = serde_json::from_str(&content).unwrap();
    assert!(v["providers"]["anthropic"].is_object());
    let ev = &v["providers"][SLUG];
    assert_eq!(ev["baseUrl"], "https://api.evanone.com/v1");
    assert_eq!(ev["api"], "openai-completions");
    assert_eq!(ev["apiKey"], "sk-test-1234567890abcdef");
    assert_eq!(ev["models"][1]["id"], "claude-opus-4-6");

    std::fs::write(&p, content).unwrap();
    let out2 = pi::build(&home, &ctx());
    assert!(out2.writes.is_empty(), "second run should be a no-op");
}



#[test]
fn workbuddy_real_array_shape() {
    // 与本机 ~/.workbuddy/models.json 实测一致的顶层数组形态
    let home = tmp_home("wb3");
    let p = home.join("models.json");
    std::fs::write(
        &p,
        r#"[{"id":"Qwen4","name":"Qwen4","vendor":"Custom","url":"http://127.0.0.1:8081/v1","apiKey":"sk-user","supportsToolCall":true,"supportsImages":true,"supportsReasoning":true,"useCustomProtocol":false,"maxInputTokens":262144,"maxOutputTokens":65536}]"#,
    )
    .unwrap();
    let spec = models_json::Spec { id: workbuddy::ID, name: workbuddy::NAME, desc: workbuddy::DESC, hint: workbuddy::HINT };
    let out = models_json::build(&spec, &p, &ctx());
    assert!(out.plan.ok, "plan err: {:?}", out.plan.error);
    let content = writes_of(&out, &p).expect("should write");
    let v: serde_json::Value = serde_json::from_str(&content).unwrap();
    assert!(v.is_array(), "must stay a top-level array");
    let arr = v.as_array().unwrap();
    assert_eq!(arr.len(), 3);
    assert_eq!(arr[0]["id"], "Qwen4");
    assert_eq!(arr[0]["maxInputTokens"], 262144, "user entry untouched");
    let ours: Vec<&serde_json::Value> = arr.iter().filter(|e| e["ccSwitchProviderId"] == "evanone").collect();
    assert_eq!(ours.len(), 2);
    assert_eq!(ours[0]["supportsToolCall"], true);
    assert_eq!(ours[0]["url"], "https://api.evanone.com/v1");
    assert_eq!(ours[0]["apiKey"], "sk-test-1234567890abcdef");

    std::fs::write(&p, content).unwrap();
    let out2 = models_json::build(&spec, &p, &ctx());
    assert!(out2.writes.is_empty(), "second run should be a no-op");
}

#[test]
fn kimi_toml_merge_and_idempotent() {
    let home = tmp_home("kimi");
    let p = home.join(".kimi-code").join("config.toml");
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    let initial = "# keep this comment\ndefault_model = 'official/k3'\n\n[providers.official]\ntype = 'kimi'\nbase_url = 'https://api.kimi.com/coding/v1'\napi_key = 'keep'\n\n[models.'official/k3']\nprovider = 'official'\nmodel = 'k3'\nmax_context_size = 262144\n";
    std::fs::write(&p, initial).unwrap();

    let out = kimi::build(&home, &ctx());
    assert!(out.plan.ok, "plan err: {:?}", out.plan.error);
    let content = writes_of(&out, &p).expect("should write");
    assert!(content.contains("# keep this comment"), "comments preserved, got:\n{content}");
    assert!(content.contains("api_key = 'keep'"), "foreign provider preserved");
    assert!(content.contains("[models.'official/k3']"), "foreign model preserved");
    assert!(content.contains("base_url = \"https://api.evanone.com/v1\""));
    assert!(content.contains("api_key = \"sk-test-1234567890abcdef\""));
    assert!(content.contains("default_model = \"evanone/claude-sonnet-4-6\""));
    assert!(content.contains("[models.\"evanone/claude-opus-4-6\"]"));
    std::fs::write(&p, &content).unwrap();
    assert!(kimi::build(&home, &ctx()).writes.is_empty(), "second run should be a no-op");

    std::fs::write(&p, "not = [valid").unwrap();
    assert!(!kimi::build(&home, &ctx()).plan.ok, "broken TOML should be refused");
}

#[test]
fn zcode_provider_rule_merge_and_idempotent() {
    let home = tmp_home("zcode");
    let p = home.join(".zcode").join("v2").join("provider_config.json");
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(
        &p,
        r#"{"schemaVersion":1,"config":{"defaultModelSelection":{"providerId":"foreign","modelId":"m"},"providerConfigRules":{"providerRules":[{"providerId":"foreign","config":{"access":{"type":"api-key","apiKey":"keep"}}}]},"modelConfigRules":{"providerModelRules":[],"manualProviderModelRules":[]}}}"#,
    )
    .unwrap();

    let out = zcode::build(&home, &ctx());
    assert!(out.plan.ok, "plan err: {:?}", out.plan.error);
    let content = writes_of(&out, &p).expect("should write");
    let v: serde_json::Value = serde_json::from_str(&content).unwrap();
    assert_eq!(v["schemaVersion"], 1);
    assert_eq!(v["config"]["defaultModelSelection"]["providerId"], "foreign", "selection untouched");
    let rules = v["config"]["providerConfigRules"]["providerRules"].as_array().unwrap();
    assert_eq!(rules.len(), 2);
    assert_eq!(rules[0]["providerId"], "foreign");
    assert_eq!(rules[1]["providerId"], "evanone");
    assert_eq!(rules[1]["config"]["access"]["apiKey"], "sk-test-1234567890abcdef");
    assert_eq!(rules[1]["config"]["api"]["baseUrl"], "https://api.evanone.com/v1");
    assert_eq!(rules[1]["config"]["api"]["type"], "openai-chat-completions");
    assert_eq!(rules[1]["config"]["modelOrder"].as_array().unwrap().len(), 2);
    assert!(v.get("providerOrder").is_none(), "providerOrder must not be written");
    std::fs::write(&p, &content).unwrap();
    assert!(zcode::build(&home, &ctx()).writes.is_empty(), "second run should be a no-op");
}

#[test]
fn qoder_settings_merge_and_idempotent() {
    let home = tmp_home("qoder");
    let global = home.join(".qoder").join("settings.json");
    let cn = home.join(".qoder-cn").join("settings.json");
    std::fs::create_dir_all(global.parent().unwrap()).unwrap();
    std::fs::create_dir_all(cn.parent().unwrap()).unwrap();
    std::fs::write(
        &global,
        "// comment\n{\"model\":{\"name\":\"other/m1\"},\"providers\":{\"other\":{\"baseUrl\":\"https://keep.test\",\"apiKey\":\"keep\"}}}",
    )
    .unwrap();
    std::fs::write(&cn, "{\"providers\":{}}").unwrap();

    let out = qoder::build(&home, &ctx());
    assert!(out.plan.ok, "plan err: {:?}", out.plan.error);
    assert!(out.plan.warnings.iter().any(|w| w.contains("注释")));
    let g = writes_of(&out, &global).expect("global settings written");
    let c = writes_of(&out, &cn).expect("cn settings written");
    let gv: serde_json::Value = serde_json::from_str(&g).unwrap();
    let cv: serde_json::Value = serde_json::from_str(&c).unwrap();
    assert_eq!(gv["model"]["name"], "other/m1", "existing default preserved");
    assert_eq!(gv["providers"]["other"]["apiKey"], "keep");
    assert_eq!(gv["providers"]["evanone"]["protocol"], "openai");
    assert_eq!(gv["providers"]["evanone"]["apiKey"], "sk-test-1234567890abcdef");
    assert_eq!(gv["providers"]["evanone"]["models"].as_array().unwrap().len(), 2);
    assert_eq!(cv["providers"]["evanone"]["baseUrl"], "https://api.evanone.com/v1");
    std::fs::write(&global, &g).unwrap();
    std::fs::write(&cn, &c).unwrap();
    assert!(qoder::build(&home, &ctx()).writes.is_empty(), "second run should be a no-op");
}

#[test]
fn grok_build_toml_merge_and_idempotent() {
    let home = tmp_home("grok");
    let p = home.join(".grok").join("config.toml");
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, "# keep\n[mcp_servers.echo]\ncommand = \"echo\"\n").unwrap();

    let out = grok_build::build(&home, &ctx());
    assert!(out.plan.ok, "plan err: {:?}", out.plan.error);
    let content = writes_of(&out, &p).expect("should write");
    assert!(content.contains("# keep"));
    assert!(content.contains("[mcp_servers.echo]"));
    assert!(content.contains("default = \"evanone/claude-sonnet-4-6\""));
    assert!(content.contains("[model.\"evanone/claude-opus-4-6\"]"));
    assert!(content.contains("api_backend = \"responses\""));
    assert!(content.contains("api_key = \"sk-test-1234567890abcdef\""));
    std::fs::write(&p, &content).unwrap();
    assert!(grok_build::build(&home, &ctx()).writes.is_empty(), "second run should be a no-op");
}

#[test]
fn dsh_credentials_and_patch_merge_and_idempotent() {
    let home = tmp_home("dsh");
    let cred = home.join(".dsh").join(".credentials.yaml");
    let patch = home.join(".dsh").join("profiles").join("web").join("cordis.patch.yml");
    std::fs::create_dir_all(cred.parent().unwrap()).unwrap();
    std::fs::create_dir_all(patch.parent().unwrap()).unwrap();
    std::fs::write(&cred, "version: 1\nrefs:\n  FOREIGN_KEY: keep-secret\n").unwrap();
    std::fs::write(&patch, "- id: other\n  config:\n    keep: true\n").unwrap();

    let out = dsh::build(&home, &ctx());
    assert!(out.plan.ok, "plan err: {:?}", out.plan.error);
    let cred_next = writes_of(&out, &cred).expect("credentials written");
    let patch_next = writes_of(&out, &patch).expect("patch written");
    let cv: serde_yaml::Value = serde_yaml::from_str(&cred_next).unwrap();
    assert_eq!(cv["refs"]["FOREIGN_KEY"], "keep-secret");
    assert_eq!(cv["refs"]["EVANONE_CONNECT_API_KEY"], "sk-test-1234567890abcdef");
    let pv: serde_yaml::Value = serde_yaml::from_str(&patch_next).unwrap();
    let arr = pv.as_sequence().unwrap();
    assert_eq!(arr.len(), 2);
    assert_eq!(arr[0]["config"]["keep"], true);
    let prov = &arr[1]["config"]["providers"]["evanone"];
    assert_eq!(prov["apiKeyEnv"], "EVANONE_CONNECT_API_KEY");
    assert_eq!(prov["baseURL"], "https://api.evanone.com/v1");
    assert_eq!(prov["models"].as_sequence().unwrap().len(), 2);
    assert!(!patch_next.contains("sk-test-1234567890abcdef"), "profile patch must not contain raw key");
    std::fs::write(&cred, &cred_next).unwrap();
    std::fs::write(&patch, &patch_next).unwrap();
    assert!(dsh::build(&home, &ctx()).writes.is_empty(), "second run should be a no-op");
}

#[test]
fn qwen_iflow_crush_config_merge_and_idempotent() {
    let home = tmp_home("newclis");

    // 1) Qwen Code：裸数组 modelProviders.openai + env Key + selectedType + model.name；保留其他供应商与原有 openai 条目
    let qp = home.join(".qwen").join("settings.json");
    std::fs::create_dir_all(qp.parent().unwrap()).unwrap();
    std::fs::write(&qp, r#"{"modelProviders":{"openai":[{"id":"mine","baseUrl":"https://other.test/v1","envKey":"MY_KEY"}]},"env":{"OTHER":"1"},"ui":{"theme":"dark"}}"#).unwrap();
    let out = adapters::build(&home, "qwen_code", &ctx());
    assert!(out.plan.ok);
    let content = writes_of(&out, &qp).unwrap();
    let v: serde_json::Value = serde_json::from_str(&content).unwrap();
    let arr = v["modelProviders"]["openai"].as_array().unwrap();
    assert_eq!(arr.len(), 3, "keeps other openai entry and appends 2 ours");
    assert_eq!(v["env"]["OTHER"], "1");
    assert_eq!(v["env"]["EVANONE_CONNECT_API_KEY"], "sk-test-1234567890abcdef");
    assert_eq!(v["security"]["auth"]["selectedType"], "openai");
    assert_eq!(v["model"]["name"], "claude-sonnet-4-6");
    assert_eq!(v["ui"]["theme"], "dark");
    // 预览中的 changes 不泄露明文 Key
    for f in &out.plan.files {
        for ch in &f.changes {
            assert!(!ch.after.contains("sk-test-1234567890abcdef") && !ch.before.contains("sk-test-1234567890abcdef"));
        }
    }
    std::fs::write(&qp, &content).unwrap();
    assert!(adapters::build(&home, "qwen_code", &ctx()).writes.is_empty(), "qwen second run should be no-op");
    // 插件版卡片别名写同一文件但 plan.id 为自身卡片 id
    let pv = adapters::build(&home, "qwen_code_vscode", &ctx());
    assert!(pv.plan.ok && pv.plan.id == "qwen_code_vscode");

    // 2) iFlow：openai-compatible 四字段
    let ip = home.join(".iflow").join("settings.json");
    std::fs::create_dir_all(ip.parent().unwrap()).unwrap();
    let out = adapters::build(&home, "iflow", &ctx());
    assert!(out.plan.ok);
    let content = writes_of(&out, &ip).unwrap();
    let v: serde_json::Value = serde_json::from_str(&content).unwrap();
    assert_eq!(v["selectedAuthType"], "openai-compatible");
    assert_eq!(v["apiKey"], "sk-test-1234567890abcdef");
    assert_eq!(v["baseUrl"], "https://api.evanone.com/v1");
    assert_eq!(v["modelName"], "claude-sonnet-4-6");
    std::fs::write(&ip, &content).unwrap();
    assert!(adapters::build(&home, "iflow", &ctx()).writes.is_empty(), "iflow second run should be no-op");

    // 3) Crush：providers.evanone openai-compat + models.large/small
    let cp = home.join(".config").join("crush").join("crush.json");
    std::fs::create_dir_all(cp.parent().unwrap()).unwrap();
    let out = adapters::build(&home, "crush", &ctx());
    assert!(out.plan.ok);
    let content = writes_of(&out, &cp).unwrap();
    let v: serde_json::Value = serde_json::from_str(&content).unwrap();
    assert_eq!(v["providers"]["evanone"]["type"], "openai-compat");
    assert_eq!(v["providers"]["evanone"]["api_key"], "sk-test-1234567890abcdef");
    assert_eq!(v["models"]["large"]["model"], "claude-sonnet-4-6");
    assert_eq!(v["models"]["large"]["provider"], "evanone");
    assert_eq!(v["models"]["small"]["model"], "claude-sonnet-4-6");
    std::fs::write(&cp, &content).unwrap();
    assert!(adapters::build(&home, "crush", &ctx()).writes.is_empty(), "crush second run should be no-op");
}

#[test]
fn workbuddy_versioned_layout_beats_stale_stub_and_registry() {
    use crate::toolmgr::plans::{dir_from_reg_entry, find_msix_local, workbuddy_local_version, AppxInfo, RegApp};
    let base = std::env::temp_dir().join(format!("ec-wb-ver-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let v512 = base.join("versions").join("5.12.2");
    let v513 = base.join("versions").join("5.13.2");
    let stub513 = base.join("versions").join(".5.13.2.stub");
    let incomplete = base.join("versions").join("9.9.9");
    std::fs::create_dir_all(&v512).unwrap();
    std::fs::create_dir_all(&v513).unwrap();
    std::fs::create_dir_all(&stub513).unwrap();
    std::fs::create_dir_all(&incomplete).unwrap();
    std::fs::write(v512.join("WorkBuddy-app.exe"), b"old").unwrap();
    std::fs::write(v513.join("WorkBuddy-app.exe"), b"new").unwrap();
    std::fs::write(stub513.join("WorkBuddy.exe"), b"stub").unwrap();
    // incomplete 目录故意不放主程序，不能被误判为 9.9.9

    assert_eq!(workbuddy_local_version("5.12.2", base.to_str().unwrap()), "5.13.2");
    assert_eq!(workbuddy_local_version("5.14.0", base.to_str().unwrap()), "5.14.0");
    assert_eq!(workbuddy_local_version("5.12.2", "C:/nonexistent-wb-dir"), "5.12.2");

    // DisplayIcon 带 ,0 后缀也能解析出安装根目录
    let reg = RegApp {
        key_name: "WorkBuddy".into(),
        display_name: "WorkBuddy 5.12.2".into(),
        version: "5.12.2".into(),
        install_location: String::new(),
        display_icon: format!("{},0", base.join("WorkBuddy.exe").display()),
        uninstall_string: format!("\"{}\\Uninstall WorkBuddy.exe\" /allusers", base.display()),
        quiet_uninstall_string: String::new(),
    };
    assert_eq!(dir_from_reg_entry(&reg).as_deref(), Some(base.as_path()));

    // 同时存在旧直装包与新 Store 包时取最高版本
    let appx = vec![
        AppxInfo { name: "Claude".into(), full_name: "Claude_1.18286.0.0_x64__pzs8sxrjxfjjc".into(), version: "1.18286.0.0".into(), install_location: String::new() },
        AppxInfo { name: "AnthropicPBC.Claude".into(), full_name: "AnthropicPBC.Claude_19.56994.1.0_x64__fnn82j28hfe8t".into(), version: "19.56994.1.0".into(), install_location: String::new() },
    ];
    assert_eq!(find_msix_local("claude_desktop", &appx).map(|a| a.version), Some("19.56994.1.0".into()));
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn multi_copy_cli_registry_and_plugins_pick_consistent_best() {
    use crate::toolmgr::plans::{best_desktop_reg_entry, find_edition, DetectCache, RegApp};
    let base = std::env::temp_dir().join(format!("ec-multi-ver-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mk_npm_copy = |name: &str, ver: &str| {
        let root = base.join(name);
        let pkg_dir = root.join("node_modules").join("@qwen-code/qwen-code");
        std::fs::create_dir_all(&pkg_dir).unwrap();
        std::fs::write(pkg_dir.join("package.json"), format!("{{\"version\":\"{ver}\"}}")).unwrap();
        std::fs::write(root.join("qwen.cmd"), "@echo off\r\n").unwrap();
        root
    };
    let p_old = mk_npm_copy("prefix_old", "0.1.5");
    let p_new = mk_npm_copy("prefix_new", "0.3.2");
    let p_mid = mk_npm_copy("prefix_mid", "0.2.0");

    let ed = find_edition("qwen_code", "cli").unwrap();
    let mut cache = DetectCache::new();
    // 记录目录里旧版在前，仍应报告本机所有已知副本中版本最高的 0.3.2 与对应前缀目录
    let dirs = vec![p_old.clone(), p_new.clone(), p_mid.clone()];
    let got = cache.detect_local_scoped(std::path::Path::new("C:/fake-home"), "qwen_code", &ed, &dirs, true);
    assert!(got.installed);
    assert_eq!(got.version, "0.3.2");
    assert_eq!(std::path::PathBuf::from(&got.install_dir), p_new);

    // 仅限定在刚安装/更新的目录时，不被其它前缀更高版本干扰
    let scoped = cache.detect_local_scoped(std::path::Path::new("C:/fake-home"), "qwen_code", &ed, std::slice::from_ref(&p_old), true);
    assert_eq!(scoped.version, "0.1.5");
    assert_eq!(std::path::PathBuf::from(&scoped.install_dir), p_old);

    // 注册表多卸载项并存取版本最高项
    let mk_reg = |name: &str, ver: &str| RegApp {
        key_name: name.into(),
        display_name: name.into(),
        version: ver.into(),
        install_location: format!("D:\\{name}"),
        display_icon: String::new(),
        uninstall_string: format!("D:\\{name}\\uninstall.exe"),
        quiet_uninstall_string: String::new(),
    };
    let regs = vec![mk_reg("DSH NEXT 2.0.28-next", "2.0.28-next"), mk_reg("DSH NEXT 2.0.29-next", "2.0.29-next"), mk_reg("DSH Desktop 9.9.9", "9.9.9")];
    let best = best_desktop_reg_entry("dsh", "next", &regs).unwrap();
    assert_eq!(best.version, "2.0.29-next");
    let best_desk = best_desktop_reg_entry("dsh", "desktop", &regs).unwrap();
    assert_eq!(best_desk.version, "9.9.9");
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn agy_gateway_merge_and_idempotent() {
    let home = tmp_home("agy");
    let p = home.join(".gemini").join("config").join("config.json");
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, r#"{"caCertPath":"/tmp/ca.pem","gateway":{"enabled":false,"url":"https://old.test"}}"#).unwrap();

    let out = agy::build(&home, &ctx());
    assert!(out.plan.ok, "plan err: {:?}", out.plan.error);
    let content = writes_of(&out, &p).expect("should write");
    let v: serde_json::Value = serde_json::from_str(&content).unwrap();
    assert_eq!(v["caCertPath"], "/tmp/ca.pem");
    assert_eq!(v["gateway"]["enabled"], true);
    assert_eq!(v["gateway"]["url"], "https://api.evanone.com", "version suffix stripped");
    assert_eq!(v["gateway"]["wireProtocol"], "openai");
    assert_eq!(v["gateway"]["apiKey"], "sk-test-1234567890abcdef");
    assert_eq!(v["models"]["defaultModelId"], "claude-sonnet-4-6");
    assert_eq!(v["models"]["list"].as_array().unwrap().len(), 2);
    std::fs::write(&p, &content).unwrap();
    assert!(agy::build(&home, &ctx()).writes.is_empty(), "second run should be a no-op");
}

#[test]
fn omp_yaml_merge_and_idempotent() {
    let home = tmp_home("omp");
    let p = home.join(".omp").join("agent").join("models.yml");
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, "# keep\nproviders:\n  other:\n    baseUrl: https://keep.test\n    apiKey: keep\n").unwrap();

    let out = omp::build(&home, &ctx());
    assert!(out.plan.ok, "plan err: {:?}", out.plan.error);
    assert!(out.plan.warnings.iter().any(|w| w.contains("注释")));
    let content = writes_of(&out, &p).expect("should write");
    let v: serde_yaml::Value = serde_yaml::from_str(&content).unwrap();
    assert_eq!(v["providers"]["other"]["apiKey"], "keep");
    assert_eq!(v["providers"]["evanone"]["api"], "openai-completions");
    assert_eq!(v["providers"]["evanone"]["apiKey"], "sk-test-1234567890abcdef");
    assert_eq!(v["providers"]["evanone"]["models"].as_sequence().unwrap().len(), 2);
    std::fs::write(&p, &content).unwrap();
    assert!(omp::build(&home, &ctx()).writes.is_empty(), "second run should be a no-op");
}

#[test]
fn mcode_yaml_merge_and_idempotent() {
    let home = tmp_home("mcode");
    let p = home.join(".minimax").join("config.yaml");
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, "minimax_api:\n  apiKey: keep-secret\ncustom_provider:\n  other:\n    name: Keep\n").unwrap();

    let out = mcode::build(&home, &ctx());
    assert!(out.plan.ok, "plan err: {:?}", out.plan.error);
    assert!(out.plan.warnings.iter().any(|w| w.contains("注释")));
    let content = writes_of(&out, &p).expect("should write");
    let v: serde_yaml::Value = serde_yaml::from_str(&content).unwrap();
    assert_eq!(v["minimax_api"]["apiKey"], "keep-secret");
    assert_eq!(v["custom_provider"]["other"]["name"], "Keep");
    assert_eq!(v["custom_provider"]["evanone"]["options"]["apiKey"], "sk-test-1234567890abcdef");
    assert_eq!(v["defaultModel"], "custom_provider:evanone/claude-sonnet-4-6");
    std::fs::write(&p, &content).unwrap();
    assert!(mcode::build(&home, &ctx()).writes.is_empty(), "second run should be a no-op");
}

#[test]
fn copilot_cli_byok_merge_and_idempotent() {
    let home = tmp_home("copilot");
    let p = home.join(".copilot").join("providers.json");
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(
        &p,
        r#"{"providers":[{"name":"foundry","type":"openai","baseUrl":"http://localhost:5272/v1"}],"models":[{"id":"phi","provider":"foundry"},{"id":"old","provider":"evanone"}]}"#,
    )
    .unwrap();

    let out = copilot_cli::build(&home, &ctx());
    assert!(out.plan.ok, "plan err: {:?}", out.plan.error);
    let content = writes_of(&out, &p).expect("should write");
    let v: serde_json::Value = serde_json::from_str(&content).unwrap();
    assert_eq!(v["providers"].as_array().unwrap().len(), 2);
    assert_eq!(v["providers"][0]["name"], "foundry");
    assert_eq!(v["providers"][1]["name"], "evanone");
    assert_eq!(v["providers"][1]["wireApi"], "completions");
    assert_eq!(v["providers"][1]["apiKey"], "sk-test-1234567890abcdef");
    let ours: Vec<&serde_json::Value> = v["models"].as_array().unwrap().iter().filter(|m| m["provider"] == "evanone").collect();
    assert_eq!(ours.len(), 2, "stale evanone model replaced");
    assert_eq!(ours[0]["id"], "claude-sonnet-4-6");
    assert_eq!(v["models"][0]["id"], "phi");
    std::fs::write(&p, &content).unwrap();
    assert!(copilot_cli::build(&home, &ctx()).writes.is_empty(), "second run should be a no-op");
}

#[test]
fn catalog_all_supported_and_buildable() {
    let home = tmp_home("catalog");
    let targets = adapters::detect_all(&home);
    assert_eq!(targets.len(), 44, "44 independent edition cards expected");
    assert!(targets.iter().any(|t| t.id == "grok_bot" && t.app_id == "grok_bot" && t.edition_id == "desktop" && t.group == "xai"));
    let gb_noop = adapters::build(&home, "grok_bot", &ctx());
    assert!(gb_noop.plan.ok && gb_noop.plan.files.is_empty() && gb_noop.writes.is_empty());
    assert!(crate::toolmgr::plans::desktop_reg_matches("grok_bot", "desktop", "Grok Bot", ""));
    assert!(crate::toolmgr::plans::desktop_reg_matches("grok_bot", "desktop", "Grok Bot 1.15.1", ""));
    assert!(!crate::toolmgr::plans::desktop_reg_matches("grok_bot", "desktop", "Grok Build", ""));
    assert!(!crate::toolmgr::plans::desktop_reg_matches("grok_bot", "desktop", "Grok Build TUI", ""));
    assert!(crate::adapters::is_codex_msix_dir("OpenAI.ChatGPT_26.1218.0_x64__2p2nqsd0c76g0"));
    assert!(crate::adapters::is_codex_msix_dir("openai.codex_1.0_x64__abc"));
    assert!(!crate::adapters::is_codex_msix_dir("openai.chatgpt.primaryruntime_x64"));
    assert!(targets.iter().all(|t| t.supported), "all catalog entries should be supported");
    let mut ids = std::collections::BTreeSet::new();
    let mut editions = std::collections::BTreeSet::new();
    for t in &targets {
        assert!(ids.insert(t.id.clone()), "duplicate target id {}", t.id);
        assert!(editions.insert((t.app_id.clone(), t.edition_id.clone())), "duplicate app/edition for {}", t.id);
    }
    // 开源组必须排在最后
    let max_non_oss = targets.iter().filter(|t| t.group != "opensource").map(|t| t.group_order).max().unwrap_or(0);
    let min_oss = targets.iter().filter(|t| t.group == "opensource").map(|t| t.group_order).min().unwrap_or(0);
    assert!(min_oss > max_non_oss, "opensource group must be last");
    for t in &targets {
        let out = adapters::build(&home, &t.id, &ctx());
        if (t.id == claude_desktop::ID && !home.join("AppData/Local/Claude-3p").is_dir())
            || (t.id == ccswitch::ID && !home.join(".cc-switch/cc-switch.db").is_file())
        {
            // Claude 桌面版 / CC Switch 依赖真实安装产物，缺失时应优雅报错而不是写坏文件
            assert!(!out.plan.ok && out.writes.is_empty());
            continue;
        }
        assert!(out.plan.ok, "{} failed: {:?}", t.id, out.plan.error);
    }

    // Qoder 国际 / 国内 / IDE 各自独立：qoder_cn 只写 .qoder-cn，且 target_overrides 按卡片 id 隔离
    let mut s = Settings::default();
    let ov = crate::model::TargetOverride {
        enabled: true,
        db_path: String::new(),
        files: vec![crate::model::TargetFileRule { path: "~/.custom-qoder-cn.json".into(), content: r#"{"k":"{{key}}"}"#.into(), format: "json".into(), merge: false }],
    };
    s.target_overrides.insert("qoder_cn".into(), ov);
    let c = Ctx::from("sk-test-1234567890", &s);
    let cn = adapters::build(&home, "qoder_cn", &c);
    assert_eq!(cn.plan.files.len(), 1);
    assert!(cn.plan.files[0].path.contains(".custom-qoder-cn.json"), "override on qoder_cn only affects its own card: {:?}", cn.plan.files);
    let intl = adapters::build(&home, "qoder", &c);
    assert!(intl.plan.files.iter().all(|f| !f.path.contains(".custom-qoder-cn.json")));
    assert!(intl.plan.files.iter().any(|f| f.path.replace('\\', "/").contains(".qoder/settings.json")));

    let cn_default = adapters::build(&home, "qoder_cn", &ctx());
    assert!(cn_default.plan.files.iter().all(|f| f.path.replace('\\', "/").contains(".qoder-cn/settings.json")), "qoder_cn default path must be .qoder-cn only");
    let ide_default = adapters::build(&home, "qoder_desktop", &ctx());
    assert!(ide_default.plan.files.iter().all(|f| f.path.replace('\\', "/").contains(".qoder/settings.json")));

    // Codex wire_api 支持 chat / responses 切换
    let mut sc = Settings::default();
    sc.codex_wire_api = "chat".into();
    let cx = adapters::build(&home, "codex", &Ctx::from("sk-test-1234567890", &sc));
    assert!(cx.plan.ok);

    // v0.8 新增 10 张特殊版本卡片：id、分组与共享配置文件映射核对
    let new_cards: &[(&str, &str, &str, &str, &str, &str)] = &[
        ("codebuddy_vscode", "codebuddy", "vscode_ext", "tencent", "plugin", ".codebuddy/models.json"),
        ("codebuddy_vs", "codebuddy", "vs_ext", "tencent", "plugin", ""),
        ("codebuddy_native", "codebuddy", "cli_native", "tencent", "cli", ".codebuddy/models.json"),
        ("claude_code_vscode", "claude_code", "vscode_ext", "anthropic", "plugin", ".claude/settings.json"),
        ("codex_vscode", "codex", "vscode_ext", "openai", "plugin", ".codex/config.toml"),
        ("gemini_cli_vscode", "gemini_cli", "vscode_ext", "google", "plugin", ".gemini/.env"),
        ("kimi_vscode", "kimi", "vscode_ext", "moonshot", "plugin", ".kimi-code/config.toml"),
        ("opencode_vscode", "opencode", "vscode_ext", "opensource", "plugin", ".config/opencode/opencode.json"),
        ("opencode_desktop", "opencode", "desktop", "opensource", "desktop", ".config/opencode/opencode.json"),
        ("qoder_cn_desktop", "qoder", "desktop_cn", "alibaba", "desktop", ".qoder-cn/settings.json"),
        ("codex_plus", "codex_plus", "desktop", "openai", "desktop", ".codex/config.toml"),
        ("dsh_next", "dsh", "next", "deepseek", "desktop", ".credentials.yaml"),
        ("dsh_desktop", "dsh", "desktop", "deepseek", "desktop", ".credentials.yaml"),
        ("qwen_code", "qwen_code", "cli", "alibaba", "cli", ".qwen/settings.json"),
        ("qwen_code_vscode", "qwen_code", "vscode_ext", "alibaba", "plugin", ".qwen/settings.json"),
        ("iflow", "iflow", "cli", "opensource", "cli", ".iflow/settings.json"),
        ("crush", "crush", "cli", "opensource", "cli", ".config/crush/crush.json"),
    ];
    for (tid, app_id, eid, group, kind, cfg_frag) in new_cards {
        let t = targets.iter().find(|x| x.id == *tid).unwrap_or_else(|| panic!("missing card {tid}"));
        assert_eq!((t.app_id.as_str(), t.edition_id.as_str(), t.group.as_str(), t.kind.as_str()), (*app_id, *eid, *group, *kind));
        assert_eq!(t.supported, true);
        assert!(crate::toolmgr::plans::find_edition(app_id, eid).is_some(), "missing EditionSpec for {app_id}/{eid}");
        let out = adapters::build(&home, tid, &ctx());
        assert!(out.plan.ok, "{tid} plan should be ok: {:?}", out.plan.error);
        if cfg_frag.is_empty() {
            assert!(out.writes.is_empty(), "codebuddy_vs must never write files");
            assert!(out.plan.files.is_empty());
        } else {
            let norm = |s: String| s.replace('\\', "/");
            assert!(out.plan.files.iter().any(|f| norm(f.path.clone()).contains(cfg_frag)), "{tid} should target {cfg_frag}, got {:?}", out.plan.files.iter().map(|f| f.path.clone()).collect::<Vec<_>>());
        }
    }

    // codebuddy_vs 即使被人为配置了自定义写入规则，也绝不落盘
    let mut sov = Settings::default();
    sov.target_overrides.insert("codebuddy_vs".into(), crate::model::TargetOverride {
        enabled: true,
        db_path: String::new(),
        files: vec![crate::model::TargetFileRule { path: home.join("should-not-exist.json").to_string_lossy().to_string(), content: "{\"x\":1}".into(), format: "json".into(), merge: false }],
    });
    let vs_out = adapters::build(&home, "codebuddy_vs", &Ctx::from("sk-test-1234567890", &sov));
    assert!(vs_out.writes.is_empty() && vs_out.plan.files.is_empty() && vs_out.plan.ok);
    assert!(!home.join("should-not-exist.json").exists());
}

#[test]
fn thirdparty_mode_and_key_persistence_rules() {
    let dir = tmp_home("thirdparty-save").join("data");
    let mut s = Settings::default();
    s.login_mode = "thirdparty".into();
    s.thirdparty_preset = "deepseek".into();
    s.thirdparty_key = "sk-thirdparty-secret-123456".into();
    s.provider_name = "DeepSeek".into();
    s.codex_wire_api = "chat".into();
    crate::save_settings_impl(&dir, s.clone()).unwrap();
    let loaded = crate::load_settings_impl(&dir);
    assert_eq!(loaded.login_mode, "thirdparty");
    assert_eq!(loaded.thirdparty_preset, "deepseek");
    assert_eq!(loaded.thirdparty_key, "", "key must not persist unless remember_key is on");
    let raw = std::fs::read_to_string(dir.join("settings.json")).unwrap();
    assert!(!raw.contains("sk-thirdparty-secret-123456"));

    s.remember_key = true;
    crate::save_settings_impl(&dir, s.clone()).unwrap();
    assert_eq!(crate::load_settings_impl(&dir).thirdparty_key, "sk-thirdparty-secret-123456");

    // 非法 login_mode 归一为 manual
    s.login_mode = "bogus".into();
    crate::save_settings_impl(&dir, s).unwrap();
    assert_eq!(crate::load_settings_impl(&dir).login_mode, "manual");
}

/* ---------------- 自定义写入规则（路径 / JSON / 预览 / 回滚） ---------------- */

fn ov_rule(path: &str, content: &str, merge: bool) -> crate::model::TargetFileRule {
    crate::model::TargetFileRule { path: path.into(), content: content.into(), format: String::new(), merge }
}

#[test]
fn custom_expand_path_tilde_and_env_vars() {
    let home = PathBuf::from("C://Users//demo");
    let p = adapters::custom::expand_path(&home, "~/.claude/custom.json");
    assert_eq!(p, home.join(".claude/custom.json"));
    let p2 = adapters::custom::expand_path(&home, "%EVANONE_TEST_UNSET_VAR_123%\\MyApp\\cfg.json");
    assert_eq!(p2, home.join("%EVANONE_TEST_UNSET_VAR_123%\\MyApp\\cfg.json"));
    let p3 = adapters::custom::expand_path(&home, "%USERPROFILE%\\MyApp\\cfg.json");
    let expected_base = std::env::var("USERPROFILE").map(PathBuf::from).unwrap_or_else(|_| home.clone());
    assert_eq!(p3, expected_base.join("MyApp/cfg.json"));
}

#[test]
fn custom_json_merge_null_deletes_and_preview_masks_key() {
    let home = tmp_home("ov-json");
    let dir = home.join(".claude");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("settings.json");
    std::fs::write(&p, r#"{"env":{"ANTHROPIC_API_KEY":"sk-old-999999","KEEP":"yes","DROP":"x"},"hooks":{"a":1}}"#).unwrap();

    let ov = crate::model::TargetOverride {
        enabled: true,
        files: vec![ov_rule("~/.claude/settings.json", r#"{"env":{"ANTHROPIC_AUTH_TOKEN":"{{key}}","ANTHROPIC_API_KEY":null}}"#, true)],
        db_path: String::new(),
    };
    let out = adapters::custom::build_override(&home, "claude_code", &ctx(), &ov);
    assert!(out.plan.ok, "err: {:?}", out.plan.error);
    let preview = adapters::custom::preview_detail(&home, "claude_code", &ctx(), &ov);
    assert!(preview.ok);
    assert!(!serde_json::to_string(&preview).unwrap().contains("sk-test-1234567890abcdef"));
    let after = &preview.details[0].after;
    let v: serde_json::Value = serde_json::from_str(after).unwrap();
    assert_eq!(v["env"]["KEEP"], "yes");
    assert_eq!(v["env"]["ANTHROPIC_AUTH_TOKEN"], "sk-t••••cdef");
    assert!(v["env"].get("ANTHROPIC_API_KEY").is_none(), "null 应删除字段");
    assert_eq!(v["hooks"]["a"], 1);
    assert!(writes_of(&out, &p).is_some());
    std::fs::remove_dir_all(&home).ok();
}

#[test]
fn custom_overwrite_rejects_broken_json_and_non_object() {
    let home = tmp_home("ov-bad");
    let dir = home.join(".claude");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("settings.json"), r#"{"a":1}"#).unwrap();

    let bad = crate::model::TargetOverride { enabled: true, files: vec![ov_rule("~/.claude/settings.json", "{not json", false)], db_path: String::new() };
    assert!(adapters::custom::build_override(&home, "claude_code", &ctx(), &bad).plan.ok == false);

    let arr = crate::model::TargetOverride { enabled: true, files: vec![ov_rule("~/.claude/settings.json", "[1,2,3]", false)], db_path: String::new() };
    assert!(!adapters::custom::build_override(&home, "claude_code", &ctx(), &arr).plan.ok);
    std::fs::remove_dir_all(&home).ok();
}

#[test]
fn custom_toml_merge_keeps_comments_and_models_placeholder() {
    let home = tmp_home("ov-toml");
    let dir = home.join(".grok");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("config.toml");
    std::fs::write(&p, "# 顶部注释\nfoo = 1\n\n[keep]\nbar = \"yes\"\n").unwrap();
    let mut s = Settings::default();
    s.models = vec!["grok-4".into(), "grok-3".into()];
    let c = Ctx::from("sk-test-1234567890abcdef", &s);
    let ov = crate::model::TargetOverride {
        enabled: true,
        files: vec![ov_rule("~/.grok/config.toml", "extra = {{models_json}}\n[keep]\nadded = \"ok\"\n", true)],
        db_path: String::new(),
    };
    let out = adapters::custom::build_override(&home, "grok_build", &c, &ov);
    assert!(out.plan.ok, "{:?}", out.plan.error);
    let text = writes_of(&out, &p).unwrap();
    assert!(text.contains("# 顶部注释"));
    assert!(text.contains("bar = \"yes\""));
    assert!(text.contains("grok-4"));
    std::fs::remove_dir_all(&home).ok();
}

#[test]
fn custom_env_line_merge_and_draft_prefill() {
    let home = tmp_home("ov-env");
    let dir = home.join(".gemini");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(".env"), "# c\nOTHER=1\nGEMINI_API_KEY=old\n").unwrap();
    let ov = crate::model::TargetOverride {
        enabled: true,
        files: vec![ov_rule("~/.gemini/.env", "GEMINI_API_KEY={{key}}\nNEW_VAR=2\n", true)],
        db_path: String::new(),
    };
    let out = adapters::custom::build_override(&home, "gemini_cli", &ctx(), &ov);
    assert!(out.plan.ok);
    let text = writes_of(&out, &dir.join(".env")).unwrap();
    assert!(text.contains("OTHER=1") && text.contains("NEW_VAR=2") && !text.contains("=old"));
    assert!(!text.contains("GEMINI_API_KEY=old"));

    // 草稿预填走内置适配器（忽略已开启的 override），并带变量内容
    let draft = adapters::custom::draft_for(&home, "claude_code", &ctx());
    assert!(!draft.is_ccswitch && !draft.files.is_empty());
    assert!(draft.files[0].path.contains("settings.json"));
    assert!(draft.files[0].content.contains("ANTHROPIC_BASE_URL"));
    std::fs::remove_dir_all(&home).ok();
}

#[test]
fn custom_apply_to_custom_path_and_rollback_restores() {
    let home = tmp_home("ov-e2e");
    let custom_p = home.join("My Custom Dir").join("claude-custom.json");
    std::fs::create_dir_all(custom_p.parent().unwrap()).unwrap();
    let original = r#"{"customRoot":true,"env":{"OLD":"1"}}"#;
    std::fs::write(&custom_p, original).unwrap();

    let mut settings = Settings::default();
    settings.target_overrides.insert(
        "claude_code".into(),
        crate::model::TargetOverride {
            enabled: true,
            files: vec![ov_rule(&custom_p.display().to_string(), r#"{"env":{"ANTHROPIC_AUTH_TOKEN":"{{key}}"}}"#, true)],
            db_path: String::new(),
        },
    );

    let state = crate::AppState { home: home.clone(), data_dir: home.join(".appdata") };
    let res = crate::do_apply(&state, "sk-test-1234567890abcdef".into(), settings, vec!["claude_code".into()]);
    assert!(res.results[0].ok, "{}", res.results[0].message);
    assert!(res.can_rollback);
    // 默认路径不应被创建
    assert!(!home.join(".claude/settings.json").exists());
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&custom_p).unwrap()).unwrap();
    assert_eq!(v["customRoot"], true);
    assert_eq!(v["env"]["OLD"], "1");
    assert_eq!(v["env"]["ANTHROPIC_AUTH_TOKEN"], "sk-test-1234567890abcdef");

    let rb = crate::do_rollback(&state, &res.tx_id).unwrap();
    assert!(rb[0].ok);
    assert_eq!(std::fs::read_to_string(&custom_p).unwrap(), original);
    std::fs::remove_dir_all(&home).ok();
}

#[test]
fn open_external_url_validation_rejects_bad_schemes() {
    assert!(crate::open_external_impl("file:///C:/Windows/notepad.exe").is_err());
    assert!(crate::open_external_impl("javascript:alert(1)").is_err());
    assert!(crate::open_external_impl("https://evil.com/a b").is_err());
    assert!(crate::open_external_impl("https://").is_err());
}


#[test]
fn codex_plus_and_dsh_desktop_registry_matching() {
    use crate::toolmgr::plans::{default_dir_for, desktop_reg_matches, editions_for, find_edition, MethodKind};
    assert!(desktop_reg_matches("codex_plus", "desktop", "Codex++", "D://Codex++//uninstall.exe"));
    assert!(!desktop_reg_matches("codex_plus", "desktop", "Codex", "C://Codex//uninstall.exe"));
    assert!(!desktop_reg_matches("codex_plus", "desktop", "Codex CLI", "C://Codex//uninstall.exe"));
    assert!(!desktop_reg_matches("codex_plus", "desktop", "ChatGPT", "C://ChatGPT//uninstall.exe"));

    assert!(desktop_reg_matches("dsh", "next", "DSH NEXT 2.0.29-next", r#""D:\DSH\DSH NEXT\Uninstall DSH NEXT.exe" /currentuser"#));
    assert!(!desktop_reg_matches("dsh", "desktop", "DSH NEXT 2.0.29-next", r#""D:\DSH\DSH NEXT\Uninstall DSH NEXT.exe" /currentuser"#));
    assert!(desktop_reg_matches("dsh", "desktop", "DSH Desktop 2.0.18", r#""C:\DSH Desktop\Uninstall DSH Desktop.exe" /currentuser"#));
    assert!(desktop_reg_matches("dsh", "desktop", "DSH Desktop", "D://DSH//Uninstall.exe"));
    assert!(!desktop_reg_matches("dsh", "next", "DSH Desktop 2.0.18", "D://DSH//Uninstall.exe"));
    assert!(!desktop_reg_matches("dsh", "desktop", "DSH Desktop Beta 2.0.30", "D://DSH//Uninstall.exe"));
    assert!(!desktop_reg_matches("dsh", "desktop", "DeepSeek CLI", "D://DSH//cli//uninstall.exe"));
    assert!(!desktop_reg_matches("dsh", "cli", "DSH NEXT 2.0.29-next", "D://DSH//DSH NEXT//uninstall.exe"));

    let home = std::path::Path::new("C://Users//probe");
    let dsh_desktop = find_edition("dsh", "desktop").expect("dsh/desktop edition spec");
    assert!(matches!(dsh_desktop.method, MethodKind::DshDesktopSetup));
    assert!(dsh_desktop.supports_custom_dir);
    assert!(dsh_desktop.large_download);
    let dsh_next = find_edition("dsh", "next").expect("dsh/next edition spec");
    assert!(matches!(dsh_next.method, MethodKind::DshNextSetup));
    assert!(dsh_next.supports_custom_dir);
    assert!(find_edition("dsh", "cli").is_some());
    assert_eq!(editions_for("dsh").len(), 3);
    assert!(default_dir_for(home, "dsh", &dsh_desktop).ends_with("DSH Desktop"));
    assert!(default_dir_for(home, "dsh", &dsh_next).ends_with("DSH NEXT"));

    use crate::toolmgr::plans::parse_dsh_channel_location;
    assert_eq!(
        parse_dsh_channel_location("https://modelscope.cn/models/t4wefan/deepseek-harness-desktop/resolve/master/DSH-NEXT-2.0.29-next-x64-Setup.exe", true),
        Some(("2.0.29-next".into(), "DSH-NEXT-2.0.29-next-x64-Setup.exe".into()))
    );
    assert_eq!(
        parse_dsh_channel_location("https://modelscope.cn/models/t4wefan/deepseek-harness-desktop/resolve/master/DSH-Desktop-2.0.18-x64-Setup.exe?download=1", false),
        Some(("2.0.18".into(), "DSH-Desktop-2.0.18-x64-Setup.exe".into()))
    );
    assert!(parse_dsh_channel_location("https://modelscope.cn/x/DSH-Desktop-2.0.18-x64-Setup.exe", true).is_none());
    assert!(parse_dsh_channel_location("https://modelscope.cn/x/DSH-NEXT-2.0.29-next-x64-Setup.exe", false).is_none());
    assert!(parse_dsh_channel_location("https://modelscope.cn/x/DSH-Desktop-2.0.30-beta.1-x64-Setup.exe", false).is_none());

    let cp = find_edition("codex_plus", "desktop").expect("codex_plus/desktop edition spec");
    assert!(matches!(cp.method, MethodKind::CodexPlusSetup));
    assert!(cp.supports_custom_dir);
    assert!(default_dir_for(home, "codex_plus", &cp).to_string_lossy().replace('\\', "/").ends_with("Programs/Codex++"));
}

#[test]
#[ignore]
fn real_codex_plus_and_dsh_desktop_detect_smoke() {
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from).expect("USERPROFILE");
    let all = adapters::detect_all(&home);
    for t in all.iter().filter(|t| t.installed) {
        println!("INSTALLED_NOW: {} ({}) dir={}", t.id, t.name, t.install_dir);
    }
    let cp = all.iter().find(|t| t.id == "codex_plus").unwrap();
    assert!(cp.installed && cp.install_dir.contains("Codex++"), "Codex++ should be detected on this machine: {cp:?}");
    let dnext = all.iter().find(|t| t.id == "dsh_next").unwrap();
    assert!(dnext.installed && dnext.install_dir.contains("DSH"), "DSH NEXT desktop should be detected on dsh_next card: {dnext:?}");
    let dd = all.iter().find(|t| t.id == "dsh_desktop").unwrap();
    assert!(!dd.installed, "DSH regular desktop card should NOT match DSH NEXT: {dd:?}");
    let dcli = all.iter().find(|t| t.id == "dsh").unwrap();
    assert!(!dcli.installed, "DSH CLI must not be confused with DSH NEXT desktop when dsh not on PATH");
    // 旧误报不应回来：~/.gemini（Antigravity）、~/.copilot（IDE 插件目录）不算对应 CLI 已安装
    assert!(!all.iter().find(|t| t.id == "gemini_cli").unwrap().installed);
    assert!(!all.iter().find(|t| t.id == "copilot_cli").unwrap().installed);
}

#[test]
#[ignore]
fn real_github_nsis_release_fetch_smoke() {
    use crate::toolmgr::plans::{fetch_latest_version, find_edition};
    let home = PathBuf::from("C://probe-home");
    let cp_ed = find_edition("codex_plus", "desktop").unwrap();
    let cp_ver = fetch_latest_version(&home, "codex_plus", &cp_ed, false).expect("codex plus latest version query").unwrap();
    println!("CodexPlusPlus latest version: {cp_ver}");
    assert!(!cp_ver.is_empty() && cp_ver.chars().next().unwrap().is_ascii_digit());
    let dnext_ed = find_edition("dsh", "next").unwrap();
    let dnext_ver = fetch_latest_version(&home, "dsh", &dnext_ed, false).expect("dsh next latest version query").unwrap();
    println!("DSH NEXT latest version: {dnext_ver}");
    assert!(dnext_ver.to_ascii_lowercase().contains("next"));
    let dd_ed = find_edition("dsh", "desktop").unwrap();
    let dd_ver = fetch_latest_version(&home, "dsh", &dd_ed, false).expect("dsh desktop latest version query").unwrap();
    println!("DSH Desktop latest version: {dd_ver}");
    assert!(!dd_ver.is_empty() && dd_ver.chars().next().unwrap().is_ascii_digit() && !dd_ver.contains('-'), "DSH Desktop version must be plain semver, got {dd_ver}");
}

#[test]
fn github_sha256sums_parse_and_asset_names() {
    let sums = "82f7f74e31431d0c97e4c1037b6d0055ba00bb711952b4ee1ef2ca0e44a751c2  CodexPlusPlus-2.9.19-windows-x64-setup.exe\n\
                1af3d0d84f4ebfd9a4122d095734fb40c25d47439ce27fde8f3e5e1727c1399a *CodexPlusPlus-2.9.19-windows-x64.zip\n";
    assert_eq!(
        crate::toolmgr::plans::parse_sha256_for_file(sums, "CodexPlusPlus-2.9.19-windows-x64-setup.exe").as_deref(),
        Some("82f7f74e31431d0c97e4c1037b6d0055ba00bb711952b4ee1ef2ca0e44a751c2")
    );
    assert_eq!(
        crate::toolmgr::plans::parse_sha256_for_file(sums, "CodexPlusPlus-2.9.19-windows-x64.zip").as_deref(),
        Some("1af3d0d84f4ebfd9a4122d095734fb40c25d47439ce27fde8f3e5e1727c1399a")
    );
    assert!(crate::toolmgr::plans::parse_sha256_for_file(sums, "missing.exe").is_none());
}
