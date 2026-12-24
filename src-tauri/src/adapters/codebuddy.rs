use super::models_json::{self, Spec};
use super::{AdapterOutput, Ctx};
use std::path::{Path, PathBuf};

pub const ID: &str = "codebuddy";
pub const NAME: &str = "CodeBuddy";
pub const DESC: &str = "写入 ~/.codebuddy/models.json：为每个启用的模型加一条自定义模型（Evanone）";
pub const HINT: &str = "新开一个 CodeBuddy 会话后，在 /model 里选择 Evanone 的模型即可。";

const SPEC: Spec = Spec { id: ID, name: NAME, desc: DESC, hint: HINT };

pub fn dir(home: &Path) -> PathBuf {
    match std::env::var_os("CODEBUDDY_CONFIG_DIR") {
        Some(v) if !v.is_empty() => PathBuf::from(v),
        _ => home.join(".codebuddy"),
    }
}

pub fn build(home: &Path, ctx: &Ctx) -> AdapterOutput {
    models_json::build(&SPEC, &dir(home).join("models.json"), ctx)
}
