use crate::adapters::{self, ccswitch, claude, codex, opencode, Ctx, WriteJob, SLUG};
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

    // 回写后应幂等
    std::fs::write(&cfg, &new_cfg).unwrap();
    std::fs::write(&auth, &new_auth).unwrap();
    let out2 = codex::build(&home, &ctx());
    assert!(out2.writes.is_empty(), "second run should be a no-op");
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
    let res = crate::do_apply(&state, "sk-test-1234567890abcdef".into(), Settings::default(), targets);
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
