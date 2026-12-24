use super::models_json::{self, Spec};
use super::{AdapterOutput, Ctx};
use std::path::{Path, PathBuf};

pub const ID: &str = "workbuddy";
pub const NAME: &str = "WorkBuddy";
pub const DESC: &str = "写入 ~/.workbuddy/models.json：为每个启用的模型加一条自定义模型（Evanone）";
pub const HINT: &str = "WorkBuddy 会热加载 models.json；新开对话后模型菜单里即可看到 Evanone 的模型。";

const SPEC: Spec = Spec { id: ID, name: NAME, desc: DESC, hint: HINT };

pub fn dir(home: &Path) -> PathBuf {
    match std::env::var_os("WORKBUDDY_CONFIG_DIR") {
        Some(v) if !v.is_empty() => PathBuf::from(v),
        _ => home.join(".workbuddy"),
    }
}

pub fn build(home: &Path, ctx: &Ctx) -> AdapterOutput {
    models_json::build(&SPEC, &dir(home).join("models.json"), ctx)
}
