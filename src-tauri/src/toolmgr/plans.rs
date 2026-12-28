//! 各应用 CLI / Desktop 安装计划、版本查询、本机探测与静默执行实现。
use super::runtime::*;
use serde_json::Value;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/* ------------------------------ 方法定义 ------------------------------ */

#[derive(Clone, Debug)]
pub enum MethodKind {
    ClaudeNative,
    CodexZip,
    OpencodeZip,
    KimiExe,
    AgyCli,
    Npm { pkg: &'static str, bin: &'static str, extra: &'static [&'static str] },
    McodeScript,
    HermesScript,
    OmpScript,
    WingetMsix { pkg_id: &'static str },
    WingetNsis { pkg_id: &'static str },
    WingetInno { pkg_id: &'static str },
    AntigravityDesktop,
    ZcodeDesktop,
    CcswitchZip,
    VsCodeExt { ext_id: &'static str },
    VsExt { item_id: &'static str, vsix_id: &'static str, max_vs_major: u32 },
    CodebuddyNative,
    OpenCodeDesktop,
    QoderCnInno,
    CodexPlusSetup,
    DshNextSetup,
    DshDesktopSetup,
}

#[derive(Clone, Debug)]
pub struct EditionSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub kind: &'static str, // "cli" | "desktop" | "plugin"
    pub method: MethodKind,
    pub method_label: &'static str,
    pub supports_custom_dir: bool,
    pub bin_name: &'static str,    // 用于探测/加入 PATH 的可执行名（不含扩展名）
    pub bin_subdir: &'static str,  // 相对于安装根目录的子目录（如 Hermes 的 "bin"）
    pub large_download: bool,
    pub note: &'static str,
}

#[cfg(test)]
pub const APP_IDS: &[&str] = &[
    "claude_code", "claude_desktop", "codex", "codex_plus", "opencode", "ccswitch", "gemini_cli", "workbuddy",
    "codebuddy", "openclaw", "hermes", "pi", "kimi", "zcode", "qoder", "grok_build", "dsh", "agy",
    "omp", "mcode", "copilot_cli", "grok_bot", "qwen_code", "iflow", "crush",
];

pub fn editions_for(app_id: &str) -> Vec<EditionSpec> {
    let np = |pkg, bin, extra: &'static [&'static str]| MethodKind::Npm { pkg, bin, extra };
    let e = |id, label, kind, method: MethodKind, method_label, supports_custom_dir, bin_name, bin_subdir, large_download, note| EditionSpec {
        id, label, kind, method, method_label, supports_custom_dir, bin_name, bin_subdir, large_download, note,
    };
    match app_id {
        "claude_code" => vec![
            e("cli", "Claude Code CLI", "cli", MethodKind::ClaudeNative, "官方原生二进制（免 Node）", true, "claude", "", false, "直接下载官方 claude.exe，写入目录并加入用户 PATH。"),
            e("vscode_ext", "Claude Code VS Code 插件", "plugin", MethodKind::VsCodeExt { ext_id: "anthropic.claude-code" }, "VS Marketplace 官方扩展", false, "", "", false, "安装官方 anthropic.claude-code 扩展到本机 Visual Studio Code。与 Claude Code CLI 共用 ~/.claude/settings.json，支持第三方接口地址。"),
        ],
        "claude_desktop" => vec![e("desktop", "Claude 桌面版", "desktop", MethodKind::WingetMsix { pkg_id: "Anthropic.Claude" }, "官方 MSIX 包", false, "", "", false, "MSIX 由 Windows 统一安装到系统应用目录，不支持自定义安装目录。")],
        "codex" => vec![
            e("cli", "Codex CLI（命令行）", "cli", MethodKind::CodexZip, "官方 GitHub 二进制包（免 Node）", true, "codex", "", false, "下载官方 codex.exe 压缩包并解压到所选目录，自动校验并加入 PATH。"),
            e("desktop", "Codex 桌面版（ChatGPT 应用）", "desktop", MethodKind::WingetMsix { pkg_id: "OpenAI.ChatGPT" }, "官方 MSIX 包", false, "", "", true, "安装包约 850 MB，下载耗时较长；MSIX 安装到系统目录，不支持自定义目录。"),
            e("vscode_ext", "Codex VS Code 插件", "plugin", MethodKind::VsCodeExt { ext_id: "openai.chatgpt" }, "VS Marketplace 官方扩展", false, "", "", false, "安装 OpenAI 官方 Codex VS Code 扩展（openai.chatgpt），配置与 Codex CLI 共用 ~/.codex/config.toml 与 auth.json。"),
        ],
        "codex_plus" => vec![e("desktop", "Codex++ 桌面增强版", "desktop", MethodKind::CodexPlusSetup, "GitHub 官方 NSIS 安装包", true, "", "", false, "Codex++（BigPizzaV3/CodexPlusPlus）第三方桌面增强宿主，与 Codex 共用 ~/.codex/config.toml 与 auth.json（不会改写 Codex CLI 安装）。支持 GitHub 官方 Windows x64 安装包静默安装/更新并校验 SHA256。")],
        "opencode" => vec![
            e("cli", "OpenCode CLI", "cli", MethodKind::OpencodeZip, "官方二进制压缩包（免 Node）", true, "opencode", "", false, "默认安装官方稳定 1.x 最新版，解压 opencode.exe 到所选目录。"),
            e("desktop", "OpenCode 桌面版", "desktop", MethodKind::OpenCodeDesktop, "官方桌面版安装包", true, "", "", true, "OpenCode 官方桌面应用（与 CLI 共用 ~/.config/opencode/opencode.json 配置）。安装包约 166 MB，静默安装并支持自定义目录。"),
            e("vscode_ext", "OpenCode VS Code 插件", "plugin", MethodKind::VsCodeExt { ext_id: "sst-dev.opencode" }, "VS Marketplace 官方扩展", false, "", "", false, "安装 sst-dev.opencode 扩展到 VS Code（开源），在编辑器内使用 OpenCode，供应商与 Key 共用 ~/.config/opencode/opencode.json。"),
        ],
        "ccswitch" => vec![e("desktop", "CC Switch 桌面版", "desktop", MethodKind::CcswitchZip, "官方便携版 ZIP（原地覆盖更新）", true, "cc-switch", "", false, "便携版直接解压覆盖到目标目录，保留原有配置与数据。")],
        "gemini_cli" => vec![
            e("cli", "Gemini CLI", "cli", np("@google/gemini-cli", "gemini", &[]), "官方 npm 包", true, "gemini", "", false, "通过 npm 全局安装到所选目录；若电脑未装 Node，会自动准备内置便携 Node 22。"),
            e("vscode_ext", "Gemini CLI Companion 插件", "plugin", MethodKind::VsCodeExt { ext_id: "Google.gemini-cli-vscode-ide-companion" }, "VS Marketplace 官方扩展", false, "", "", false, "Gemini CLI 官方 VS Code 伴侣插件（IDE Companion），模型与 Key 走 ~/.gemini/.env。插件底层调用 Gemini CLI，建议同时安装「Gemini CLI」卡片。"),
        ],
        "workbuddy" => vec![e("desktop", "WorkBuddy 桌面版", "desktop", MethodKind::WingetNsis { pkg_id: "Tencent.WorkBuddy" }, "官方 NSIS 安装包", true, "", "", false, "NSIS 静默安装（/S），支持自定义目录。若正在运行 WorkBuddy 请先关闭。")],
        "codebuddy" => vec![
            e("cli", "CodeBuddy CLI（命令行）", "cli", np("@tencent-ai/codebuddy-code", "codebuddy", &["--ignore-scripts=false", "--include=optional"]), "官方 npm 包（内置 Node 兜底）", true, "codebuddy", "", false, "安装 CodeBuddy Code 命令行（codebuddy / cbc），写入所选目录并加入 PATH。"),
            e("desktop", "CodeBuddy 桌面 IDE", "desktop", MethodKind::WingetInno { pkg_id: "Tencent.CodeBuddy" }, "官方 Inno 安装包", true, "", "", false, "Inno 完全静默安装（/VERYSILENT），支持自定义目录。"),
            e("vscode_ext", "CodeBuddy VS Code 插件", "plugin", MethodKind::VsCodeExt { ext_id: "Tencent-Cloud.coding-copilot" }, "VS Marketplace 官方扩展", false, "", "", false, "安装官方 VS Code 扩展（商店内名称 Tencent Cloud WorkBuddy Code），安装目录固定为 VS Code 扩展目录。国内/国际站共用扩展包，在插件登录页选站点。配置写入 ~/.codebuddy/models.json（若插件实际使用 ~/.codebuddycn，可在自定义规则改路径）。"),
            e("vs_ext", "CodeBuddy Visual Studio 插件", "plugin", MethodKind::VsExt { item_id: "Tencent-Cloud.coding-copilot-vs", vsix_id: "TencentCloudAICodeAssistant.4cc90f7d-6c9c-422e-ba3b-b6762be1e43b", max_vs_major: 17 }, "VSIX 官方扩展（仅 VS 2022）", false, "", "", false, "仅支持 Visual Studio 2022（17.x），不支持 VS 2026（18.x）！安装与卸载前请完全关闭 Visual Studio 窗口。该插件仅支持在 VS 内登录腾讯云官方账号，不支持写入第三方 Key / 接口地址。"),
            e("cli_native", "CodeBuddy CLI 原生版", "cli", MethodKind::CodebuddyNative, "官方原生二进制（免 Node，Beta）", true, "codebuddy", "", false, "免 Node 原生可执行文件，下载官方 ZIP 并校验 SHA256 后解压 codebuddy.exe 到独立目录（默认 %LOCALAPPDATA%\\codebuddy\\bin）。与 npm 版目录完全分开；若两者同时安装，codebuddy 命令以 PATH 靠前目录为准。"),
        ],
        "openclaw" => vec![e("cli", "OpenClaw CLI", "cli", np("openclaw", "openclaw", &["--ignore-scripts=false"]), "官方 npm 包", true, "openclaw", "", false, "npm 包体积较大且含原生依赖，安装时间可能较长。")],
        "hermes" => vec![e("cli", "Hermes Agent CLI", "cli", MethodKind::HermesScript, "官方安装脚本（静默参数）", true, "hermes", "bin", false, "使用官方 install.ps1，跳过浏览器与后台常驻服务，静默完成安装。")],
        "pi" => vec![e("cli", "Pi Coding Agent CLI", "cli", np("@earendil-works/pi-coding-agent", "pi", &["--ignore-scripts"]), "官方 npm 包", true, "pi", "", false, "通过 npm 安装到所选目录，自动加入用户 PATH。")],
        "kimi" => vec![
            e("cli", "Kimi Code CLI（命令行）", "cli", MethodKind::KimiExe, "官方原生二进制（免 Node）", true, "kimi", "", false, "下载官方 kimi-code Windows 二进制并校验 SHA256，生成 kimi.exe。"),
            e("desktop", "Kimi Code 桌面版", "desktop", MethodKind::WingetNsis { pkg_id: "MoonshotAI.KimiCodeDesktop" }, "官方 NSIS 安装包", true, "", "", false, "Kimi Code 桌面 IDE（NSIS 静默安装）。注：本工具的配置写入主要面向 CLI 的 ~/.kimi-code/config.toml。"),
            e("vscode_ext", "Kimi Code VS Code 插件", "plugin", MethodKind::VsCodeExt { ext_id: "moonshot-ai.kimi-code" }, "VS Marketplace 官方扩展", false, "", "", false, "安装 moonshot-ai.kimi-code 扩展；模型与接口地址由底层 kimi CLI 的 ~/.kimi-code/config.toml 提供，建议同时安装 Kimi Code CLI。"),
        ],
        "zcode" => vec![e("desktop", "ZCode 桌面版", "desktop", MethodKind::ZcodeDesktop, "官方 NSIS 安装包", true, "", "", false, "从 Z.ai 官方安装页解析最新桌面安装包并静默安装。")],
        "qoder" => vec![
            e("cli", "Qoder CLI 国际版", "cli", np("@qoder-ai/qodercli", "qodercli", &[]), "官方 npm 包", true, "qodercli", "", false, "国际版命令行（qodercli / qoder），读取 ~/.qoder 配置。"),
            e("cli_cn", "Qoder CLI 国内版", "cli", np("@qodercn-ai/qoderclicn", "qoderclicn", &[]), "官方 npm 包", true, "qoderclicn", "", false, "国内版命令行（qoderclicn / qodercn），读取 ~/.qoder-cn 配置。"),
            e("desktop", "Qoder IDE 桌面版", "desktop", MethodKind::WingetInno { pkg_id: "Alibaba.QoderIDE" }, "官方 Inno 安装包", true, "", "", false, "Qoder IDE 图形桌面端（Inno 静默安装）。注：本工具的配置写入面向 Qoder CLI 的 settings.json。"),
            e("desktop_cn", "Qoder CN IDE 国内桌面版", "desktop", MethodKind::QoderCnInno, "官方 Inno 安装包（国内站）", true, "", "", true, "Qoder CN IDE 国内桌面版（官网国内直链约 215 MB，Inno 静默安装，与国际版桌面版互不影响）。写入 ~/.qoder-cn/settings.json；若桌面端模型下拉未出现，可在「设置 → 模型 → 添加模型」手动添加自定义接口。"),
        ],
        "grok_bot" => vec![e("desktop", "Grok Bot 桌面版", "desktop", MethodKind::WingetNsis { pkg_id: "xAI.GrokBot" }, "官方 NSIS 安装包", true, "", "", true, "Grok Bot AI 队友桌面应用（Bot 在云端电脑执行任务，安装包约 135MB，NSIS 静默安装并支持自定义目录）。仅支持官方账号登录，不支持写入第三方 Key / Base URL。")],
        "grok_build" => vec![e("cli", "Grok Build CLI", "cli", np("@xai-official/grok", "grok", &["--ignore-scripts=false", "--include=optional", "--allow-scripts=@xai-official/grok"]), "官方 npm 包", true, "grok", "", false, "通过 npm 官方包安装，自动拉取 Windows 预编译二进制。")],
        "dsh" => vec![
            e("cli", "DeepSeek DSH CLI", "cli", np("@deepseek-ai/dsh", "dsh", &["--engine-strict", "--ignore-scripts=false", "--allow-scripts=@deepseek-ai/dsh-subprocess-local,koffi,node-pty,protobufjs"]), "官方 npm 包", true, "dsh", "", false, "通过 npm 安装并允许必要原生模块构建脚本运行（命令行版，写入 ~/.dsh）。"),
            e("next", "DSH NEXT 桌面版", "desktop", MethodKind::DshNextSetup, "官网 NEXT 渠道 NSIS 安装包", true, "", "", true, "DeepSeek Harness 官方 NEXT 新版桌面应用（官网 channel=next 渠道解析最新版本，GitHub anywhere-labs/dsh-desktop Release 校验 SHA256，安装包约 360 MB），NSIS 静默安装并支持自定义目录。与 CLI / 普通桌面版共用 ~/.dsh 凭据与供应商配置；不往系统 PATH 注入 dsh 命令。"),
            e("desktop", "DSH Desktop 桌面版（原版）", "desktop", MethodKind::DshDesktopSetup, "官网原版渠道 NSIS 安装包", true, "", "", true, "DeepSeek Harness 原版桌面应用 DSH Desktop（官网默认 stable 渠道，即官网标注的原版 DSH Desktop，区别于 NEXT 新版；GitHub Release 校验 SHA256），NSIS 静默安装并支持自定义目录。与 CLI / NEXT 共用 ~/.dsh 配置。"),
        ],
        "qwen_code" => vec![
            e("cli", "Qwen Code CLI", "cli", np("@qwen-code/qwen-code", "qwen", &["--ignore-scripts=false"]), "官方 npm 包", true, "qwen", "", false, "阿里通义千问官方命令行 qwen（npm @qwen-code/qwen-code，内置 Node 22 兜底），配置写入 ~/.qwen/settings.json。"),
            e("vscode_ext", "Qwen Code Companion 插件", "plugin", MethodKind::VsCodeExt { ext_id: "qwenlm.qwen-code-vscode-ide-companion" }, "VS Marketplace 官方扩展", false, "", "", false, "安装官方 qwenlm.qwen-code-vscode-ide-companion 扩展到 VS Code（插件底层调用 qwen 命令，建议同时安装 Qwen Code CLI）。与 CLI 共用 ~/.qwen/settings.json。"),
        ],
        "iflow" => vec![e("cli", "iFlow CLI（心流）", "cli", np("@iflow-ai/iflow-cli", "iflow", &["--ignore-scripts=false"]), "官方 npm 包", true, "iflow", "", false, "心流开放平台官方命令行（npm @iflow-ai/iflow-cli，官方要求 Node 22+，本工具自动准备便携 Node 22），支持 OpenAI 兼容第三方接口，写入 ~/.iflow/settings.json。")],
        "crush" => vec![e("cli", "Crush CLI", "cli", np("@charmland/crush", "crush", &["--ignore-scripts=false"]), "官方 npm 包", true, "crush", "", false, "Charm 出品的开源终端 AI 编程 Agent（npm @charmland/crush，postinstall 拉取官方预编译二进制），配置写入 ~/.config/crush/crush.json。")],
        "agy" => vec![
            e("cli", "Antigravity CLI（命令行）", "cli", MethodKind::AgyCli, "官方原生二进制（SHA512 校验）", true, "agy", "", false, "从 Google 官方 manifest 下载 agy.exe 并校验 SHA512，写入所选目录。"),
            e("desktop", "Antigravity 桌面版", "desktop", MethodKind::AntigravityDesktop, "官方 NSIS 安装包", true, "", "", true, "Antigravity 桌面 IDE（安装包较大），NSIS 静默安装并支持自定义目录。"),
        ],
        "omp" => vec![e("cli", "OMP Coding Agent CLI", "cli", MethodKind::OmpScript, "官方预编译二进制脚本", true, "omp", "", false, "官方 install.ps1 -Binary 模式，自带签名校验，输出 omp.exe 到所选目录。")],
        "mcode" => vec![e("cli", "MiniMax MCode CLI", "cli", MethodKind::McodeScript, "官方安装脚本（自带运行时）", true, "mcode", "", false, "官方脚本自动准备运行时并生成 mcode.cmd，重跑即为原地更新。")],
        "copilot_cli" => vec![e("cli", "GitHub Copilot CLI", "cli", np("@github/copilot", "copilot", &["--ignore-scripts=false", "--include=optional"]), "官方 npm 包", true, "copilot", "", false, "通过 npm 安装到所选目录（若与旧版 gh copilot 冲突请注意命令优先级）。")],
        _ => vec![],
    }
}

pub fn find_edition(app_id: &str, edition_id: &str) -> Option<EditionSpec> {
    editions_for(app_id).into_iter().find(|e| e.id == edition_id)
}

/* ------------------------------ 路径工具 ------------------------------ */

pub fn expand_dir_path(input: &str, home: &Path) -> Result<PathBuf, String> {
    let mut s = input.trim().trim_matches('"').trim_matches('\'').to_string();
    if s.is_empty() {
        return Err("安装目录不能为空".into());
    }
    if s == "~" || s.starts_with("~/") || s.starts_with("~\\") {
        s = format!("{}{}", home.display(), &s[1..]);
    }
    let envs = [
        ("%LOCALAPPDATA%", std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| home.join("AppData/Local"))),
        ("%APPDATA%", std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| home.join("AppData/Roaming"))),
        ("%USERPROFILE%", home.to_path_buf()),
    ];
    for (token, val) in envs {
        loop {
            let upper = s.to_ascii_uppercase();
            let Some(pos) = upper.find(token) else { break };
            s = format!("{}{}{}", &s[..pos], val.display(), &s[pos + token.len()..]);
        }
    }
    if s.chars().any(|c| c.is_control() || matches!(c, '<' | '>' | '"' | '|' | '?' | '*')) {
        return Err("安装目录包含非法字符".into());
    }
    let p = PathBuf::from(&s);
    if !p.is_absolute() {
        return Err(format!("请输入绝对路径（例如 D:\\Tools\\xxx），当前为：{s}"));
    }
    Ok(p)
}

pub fn local_appdata(home: &Path) -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| home.join("AppData/Local"))
}

pub fn default_dir_for(home: &Path, app_id: &str, ed: &EditionSpec) -> PathBuf {
    let local = local_appdata(home);
    let la_prog = local.join("Programs");
    match (&ed.method, app_id, ed.id) {
        (MethodKind::ClaudeNative, _, _) => home.join(".local/bin"),
        (MethodKind::CodexZip, _, _) => la_prog.join("OpenAI/Codex/bin"),
        (MethodKind::OpencodeZip, _, _) => home.join(".opencode/bin"),
        (MethodKind::KimiExe, _, _) => home.join(".kimi-code/bin"),
        (MethodKind::AgyCli, _, _) => local.join("agy/bin"),
        (MethodKind::McodeScript, _, _) => home.join(".minimax-code"),
        (MethodKind::HermesScript, _, _) => local.join("hermes"),
        (MethodKind::OmpScript, _, _) => local.join("omp"),
        (MethodKind::Npm { .. }, _, _) => {
            let name = match ed.id {
                "cli_cn" => "Qoder CN CLI",
                _ => match app_id {
                    "gemini_cli" => "Gemini CLI",
                    "codebuddy" => "CodeBuddy CLI",
                    "openclaw" => "OpenClaw",
                    "pi" => "Pi CLI",
                    "grok_build" => "Grok Build CLI",
                    "dsh" => "DSH CLI",
                    "qwen_code" => "Qwen Code CLI",
                    "iflow" => "iFlow CLI",
                    "crush" => "Crush CLI",
                    "copilot_cli" => "Copilot CLI",
                    "qoder" => "Qoder CLI",
                    _ => ed.label,
                },
            };
            la_prog.join(name)
        }
        (MethodKind::CcswitchZip, _, _) => la_prog.join("CC Switch"),
        (MethodKind::AntigravityDesktop, _, _) => la_prog.join("antigravity"),
        (MethodKind::ZcodeDesktop, _, _) => la_prog.join("ZCode"),
        (MethodKind::CodebuddyNative, _, _) => local.join("codebuddy/bin"),
        (MethodKind::OpenCodeDesktop, _, _) => la_prog.join("OpenCode"),
        (MethodKind::QoderCnInno, _, _) => la_prog.join("Qoder CN IDE"),
        (MethodKind::CodexPlusSetup, _, _) => la_prog.join("Codex++"),
        (MethodKind::DshNextSetup, _, _) => la_prog.join("DSH NEXT"),
        (MethodKind::DshDesktopSetup, _, _) => la_prog.join("DSH Desktop"),
        (MethodKind::WingetNsis { .. }, "grok_bot", _) => la_prog.join("Grok Bot"),
        (MethodKind::WingetMsix { .. }, _, _) | (MethodKind::VsCodeExt { .. }, _, _) | (MethodKind::VsExt { .. }, _, _) => PathBuf::new(),
        _ => la_prog.join(ed.label.replace(' ', "")),
    }
}

/// 在安装根目录查找可执行文件（支持 .exe/.cmd/.bat/.ps1/无扩展名）。
pub fn find_bin_in_dir(dir: &Path, bin_subdir: &str, bin_name: &str) -> Option<PathBuf> {
    if bin_name.is_empty() {
        return None;
    }
    let base = if bin_subdir.is_empty() { dir.to_path_buf() } else { dir.join(bin_subdir) };
    for name in [format!("{bin_name}.exe"), format!("{bin_name}.cmd"), format!("{bin_name}.bat"), format!("{bin_name}.ps1"), bin_name.to_string()] {
        let p = base.join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

pub fn find_bin_on_path(bin_name: &str, home: &Path) -> Option<PathBuf> {
    if bin_name.is_empty() {
        return None;
    }
    let path_os = std::env::var_os("PATH").unwrap_or_default();
    let eff = current_effective_path(home);
    let mut dirs: Vec<PathBuf> = std::env::split_paths(&path_os).collect();
    for d in eff.split(';').map(|s| s.trim()).filter(|s| !s.is_empty()) {
        if !dirs.iter().any(|x| x.to_string_lossy().eq_ignore_ascii_case(d)) {
            dirs.push(PathBuf::from(d));
        }
    }
    for d in dirs {
        for ext in ["exe", "cmd", "bat"] {
            let p = d.join(format!("{bin_name}.{ext}"));
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// 从找到的可执行文件路径反推用户意义上的「安装目录」。
fn install_root_from_bin(bin: &Path, bin_subdir: &str) -> PathBuf {
    let parent = bin.parent().unwrap_or_else(|| Path::new(""));
    if !bin_subdir.is_empty() && parent.file_name().map(|n| n.to_string_lossy().eq_ignore_ascii_case(bin_subdir)).unwrap_or(false) {
        return parent.parent().unwrap_or(parent).to_path_buf();
    }
    parent.to_path_buf()
}

/* ------------------------------ 版本比较 ------------------------------ */

pub fn extract_version_token(s: &str) -> Option<String> {
    let chars: Vec<(usize, char)> = s.char_indices().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].1.is_ascii_digit() {
            let start = chars[i].0;
            let mut end = chars[i].0 + 1;
            let mut dots = 0;
            let mut j = i + 1;
            while j < chars.len() {
                let c = chars[j].1;
                if c.is_ascii_digit() {
                    end = chars[j].0 + 1;
                    j += 1;
                } else if c == '.' && j + 1 < chars.len() && chars[j + 1].1.is_ascii_digit() {
                    dots += 1;
                    end = chars[j].0 + 1;
                    j += 1;
                } else {
                    break;
                }
            }
            if dots >= 1 {
                // 可选的预发布后缀（-beta.1 等，不拼入比较段时也可保留）
                let mut full_end = end;
                if j < chars.len() && chars[j].1 == '-' {
                    let mut k = j + 1;
                    let mut pre_end = end;
                    while k < chars.len() && (chars[k].1.is_ascii_alphanumeric() || chars[k].1 == '.' || chars[k].1 == '-') {
                        pre_end = chars[k].0 + chars[k].1.len_utf8();
                        k += 1;
                    }
                    full_end = pre_end;
                }
                return Some(s[start..full_end].to_string());
            }
        }
        i += 1;
    }
    None
}

fn version_parts(v: &str) -> (Vec<u64>, String) {
    let core = v.trim().trim_start_matches(['v', 'V']);
    let (num_part, pre) = match core.split_once('-') {
        Some((a, b)) => (a, b.to_string()),
        None => (core, String::new()),
    };
    let nums = num_part.split('.').map(|seg| seg.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    (nums, pre)
}

pub fn version_cmp(a: &str, b: &str) -> Ordering {
    let (mut na, pa) = version_parts(a);
    let (mut nb, pb) = version_parts(b);
    let len = na.len().max(nb.len());
    na.resize(len, 0);
    nb.resize(len, 0);
    for (x, y) in na.iter().zip(nb.iter()) {
        match x.cmp(y) {
            Ordering::Equal => continue,
            other => return other,
        }
    }
    match (pa.is_empty(), pb.is_empty()) {
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        _ => pa.cmp(&pb),
    }
}

pub fn is_remote_newer(local: &str, remote: &str, is_msix: bool) -> bool {
    if local.trim().is_empty() || remote.trim().is_empty() {
        return false;
    }
    if is_msix {
        // 不同来源 MSIX 包编号体系可能不同（如 1.18xxx vs 19.x），只在主版本一致时提示
        let la = version_parts(local).0.first().copied().unwrap_or(0);
        let rb = version_parts(remote).0.first().copied().unwrap_or(0);
        if la != rb || la == 0 {
            return false;
        }
    }
    version_cmp(local, remote) == Ordering::Less
}

/* ------------------------------ Winget 元数据（免 winget CLI / 免 API 配额） ------------------------------ */

pub struct WingetInstaller {
    pub version: String,
    pub url: String,
    pub sha256: String,
    pub scope: String,
}

pub fn winget_dir_for(pkg_id: &str) -> String {
    let parts: Vec<&str> = pkg_id.split('.').collect();
    if parts.is_empty() {
        return String::new();
    }
    let first = parts[0].chars().next().unwrap_or('a').to_ascii_lowercase();
    format!("{}/{}", first, parts.join("/"))
}

pub fn max_semver<I: IntoIterator<Item = String>>(items: I) -> Option<String> {
    items
        .into_iter()
        .filter(|s| {
            let p: Vec<&str> = s.trim().split('.').collect();
            p.len() >= 2 && p[0].chars().all(|c| c.is_ascii_digit()) && !p[0].is_empty()
        })
        .max_by(|a, b| version_cmp(a, b))
}

/// 从 GitHub 目录页 HTML 解析版本目录名：优先精确解析内嵌 `react-app.embeddedData` 中当前目录的 `tree.items`
/// （contentType == directory，避免把父级/兄弟软件包目录名混入 max_semver）；失败时回退 HTML `"name":"` 扫描。
pub(crate) fn winget_versions_from_html(html: &str) -> Vec<String> {
    let marker = "data-target=\"react-app.embeddedData\">";
    if let Some(pos) = html.find(marker) {
        let rest = &html[pos + marker.len()..];
        if let Some(end) = rest.find("</script>") {
            if let Ok(doc) = serde_json::from_str::<Value>(rest[..end].trim()) {
                let items = doc
                    .get("payload")
                    .and_then(|p| p.get("codeViewTreeRoute"))
                    .and_then(|c| c.get("tree"))
                    .and_then(|t| t.get("items"))
                    .and_then(|i| i.as_array());
                if let Some(items) = items {
                    let names: Vec<String> = items
                        .iter()
                        .filter(|it| it.get("contentType").and_then(|c| c.as_str()) == Some("directory"))
                        .filter_map(|it| it.get("name").and_then(|n| n.as_str()).map(|s| s.trim().to_string()))
                        .collect();
                    if !names.is_empty() {
                        return names;
                    }
                }
            }
        }
    }
    html.split("\"name\":\"").skip(1).filter_map(|rest| rest.split('"').next().map(|s| s.to_string())).collect()
}

pub fn winget_latest_version(pkg_id: &str) -> Result<String, String> {
    let dir = winget_dir_for(pkg_id);
    let html = get_text(&format!("https://github.com/microsoft/winget-pkgs/tree/master/manifests/{dir}"), 20)
        .map_err(|e| format!("获取 {pkg_id} 版本列表失败：{e}"))?;
    let names = winget_versions_from_html(&html);
    max_semver(names).ok_or_else(|| format!("未能在 winget 清单目录中找到 {pkg_id} 的版本号"))
}

fn yaml_str(v: &serde_yaml::Value, key: &str) -> Option<String> {
    let val = v.get(key)?;
    match val {
        serde_yaml::Value::String(s) => Some(s.trim().to_string()),
        serde_yaml::Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// winget InstallerType 兼容匹配：msix 任务同时接受 msix / msixbundle / appx。
fn winget_type_matches(actual: &str, want_type: &str) -> bool {
    if want_type.eq_ignore_ascii_case("msix") {
        ["msix", "msixbundle", "appx"].iter().any(|t| actual.eq_ignore_ascii_case(t))
    } else {
        actual.eq_ignore_ascii_case(want_type)
    }
}

pub fn parse_winget_installer_yaml(yaml_text: &str, want_type: &str) -> Result<(String, Vec<serde_yaml::Value>), String> {
    let doc: serde_yaml::Value = serde_yaml::from_str(yaml_text).map_err(|e| format!("解析安装清单 YAML 失败：{e}"))?;
    let ver = yaml_str(&doc, "PackageVersion").ok_or("安装清单缺少 PackageVersion")?;
    // winget schema 允许把 InstallerType 放在顶层作为默认，条目内字段可省略（如 OpenAI.ChatGPT 26.1212+）。
    let default_type = yaml_str(&doc, "InstallerType");
    let default_scope = yaml_str(&doc, "Scope");
    let list = doc.get("Installers").and_then(|x| x.as_sequence()).ok_or("安装清单缺少 Installers")?;
    let matched: Vec<serde_yaml::Value> = list
        .iter()
        .filter_map(|it| {
            let eff_type = yaml_str(it, "InstallerType").or_else(|| default_type.clone());
            if !eff_type.as_deref().map(|t| winget_type_matches(t, want_type)).unwrap_or(false) {
                return None;
            }
            // 规范化继承字段：把顶层默认 InstallerType / Scope 写回候选条目，后续 Scope 选择与 scope 返回保持一致
            let mut m = it.as_mapping()?.clone();
            let ty_key = serde_yaml::Value::String("InstallerType".into());
            let sc_key = serde_yaml::Value::String("Scope".into());
            if !m.contains_key(&ty_key) {
                if let Some(t) = &default_type { m.insert(ty_key, serde_yaml::Value::String(t.clone())); }
            }
            if !m.contains_key(&sc_key) {
                if let Some(s) = &default_scope { m.insert(sc_key, serde_yaml::Value::String(s.clone())); }
            }
            Some(serde_yaml::Value::Mapping(m))
        })
        .collect();
    Ok((ver, matched))
}

/// 从候选安装包中选择指定架构的安装项：优先 user scope，再退到任意 scope；优先明确架构，再退到 neutral。
pub fn pick_winget_candidate(
    candidates: &[serde_yaml::Value],
    arch: &str,
    want_type: &str,
) -> Option<serde_yaml::Value> {
    let score = |it: &serde_yaml::Value| -> u32 {
        let s = yaml_str(it, "Scope").unwrap_or_default();
        let scope_score = if s.eq_ignore_ascii_case("user") { 4 } else { 1 };
        let a = yaml_str(it, "Architecture").unwrap_or_default();
        let arch_score = if a.eq_ignore_ascii_case(arch) { 2 } else { 1 };
        scope_score * 10 + arch_score
    };
    let pick = |require_user: bool| -> Option<serde_yaml::Value> {
        candidates
            .iter()
            .filter(|it| {
                let a_ok = yaml_str(it, "Architecture").map(|a| a.eq_ignore_ascii_case(arch) || a.eq_ignore_ascii_case("neutral")).unwrap_or(true);
                let s_ok = if require_user {
                    yaml_str(it, "Scope").map(|s| s.eq_ignore_ascii_case("user")).unwrap_or(want_type == "msix")
                } else {
                    true
                };
                a_ok && s_ok
            })
            .max_by_key(|it| score(it))
            .cloned()
    };
    pick(true).or_else(|| pick(false))
}

pub fn winget_installer(pkg_id: &str, want_type: &str) -> Result<WingetInstaller, String> {
    let dir = winget_dir_for(pkg_id);
    let ver = winget_latest_version(pkg_id)?;
    let raw_base = format!("https://raw.githubusercontent.com/microsoft/winget-pkgs/master/manifests/{dir}/{ver}/{pkg_id}.installer.yaml");
    let text = get_text(&raw_base, 25).map_err(|e| format!("下载 {pkg_id} {ver} 安装清单失败：{e}"))?;
    let (pkg_ver, candidates) = parse_winget_installer_yaml(&text, want_type)?;
    let arch = if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" };
    let chosen = pick_winget_candidate(&candidates, arch, want_type)
        .ok_or_else(|| format!("安装清单中没有匹配 {arch} 的 {want_type} 安装包"))?;
    let url = yaml_str(&chosen, "InstallerUrl").ok_or("安装清单缺少 InstallerUrl")?;
    let sha256 = yaml_str(&chosen, "InstallerSha256").unwrap_or_default();
    let scope = yaml_str(&chosen, "Scope").unwrap_or_default();
    Ok(WingetInstaller { version: pkg_ver, url, sha256, scope })
}

/* ------------------------------ 最新版本获取 ------------------------------ */

pub fn fetch_npm_latest(pkg: &str, prefer_mirror: bool) -> Result<String, String> {
    let enc = pkg.replace('/', "%2f");
    let official = format!("https://registry.npmjs.org/{enc}/latest");
    let mirror = format!("https://registry.npmmirror.com/{enc}/latest");
    let urls = if prefer_mirror { [mirror, official] } else { [official, mirror] };
    let mut last = String::new();
    for u in urls {
        match get_text(&u, 15).and_then(|t| {
            serde_json::from_str::<Value>(&t)
                .ok()
                .and_then(|v| v.get("version").and_then(|x| x.as_str()).map(|s| s.to_string()))
                .ok_or_else(|| "npm 响应缺少 version 字段".to_string())
        }) {
            Ok(v) => return Ok(v),
            Err(e) => last = e,
        }
    }
    Err(format!("查询 {pkg} 最新版本失败：{last}"))
}

pub fn fetch_latest_version(_home: &Path, app_id: &str, ed: &EditionSpec, mirror: bool) -> Result<Option<String>, String> {
    match &ed.method {
        MethodKind::ClaudeNative => Ok(Some(get_text("https://downloads.claude.ai/claude-code-releases/latest", 15)?.trim().to_string())),
        MethodKind::CodexZip => Ok(Some(fetch_npm_latest("@openai/codex", mirror)?)),
        MethodKind::OpencodeZip => Ok(Some(fetch_npm_latest("opencode-ai", mirror)?)),
        MethodKind::KimiExe => Ok(Some(get_text("https://code.kimi.com/kimi-code/latest", 15)?.trim().to_string())),
        MethodKind::AgyCli => {
            let txt = get_text("https://antigravity-cli-auto-updater-974169037036.us-central1.run.app/manifests/windows_amd64.json", 20)?;
            let v: Value = serde_json::from_str(&txt).map_err(|e| format!("解析 Agy manifest 失败：{e}"))?;
            Ok(v.get("version").and_then(|x| x.as_str()).map(|s| s.to_string()))
        }
        MethodKind::Npm { pkg, .. } => Ok(Some(fetch_npm_latest(pkg, mirror)?)),
        MethodKind::McodeScript => Ok(fetch_npm_latest("@minimax-ai/code", mirror).ok()),
        MethodKind::HermesScript => {
            let txt = get_text("https://pypi.org/pypi/hermes-agent/json", 15)?;
            let v: Value = serde_json::from_str(&txt).map_err(|e| format!("解析 PyPI 响应失败：{e}"))?;
            Ok(v.get("info").and_then(|i| i.get("version")).and_then(|x| x.as_str()).map(|s| s.to_string()))
        }
        MethodKind::OmpScript => Ok(None), // 官方脚本自动取最新，脚本本身执行版本校验
        MethodKind::WingetMsix { pkg_id } | MethodKind::WingetNsis { pkg_id } | MethodKind::WingetInno { pkg_id } => {
            let _ = app_id;
            Ok(Some(winget_latest_version(pkg_id)?))
        }
        MethodKind::AntigravityDesktop => {
            let html = get_text("https://antigravity.google/download", 20)?;
            let (ver_build, _) = antigravity_desktop_link(&html)?;
            // 与安装时记录口径一致：URL 目录段形如 2.43.1-4643048328658944，展示纯语义版本 2.43.1
            Ok(Some(ver_build.split('-').next().unwrap_or(&ver_build).to_string()))
        }
        MethodKind::ZcodeDesktop => {
            let html = get_text("https://zcode.z.ai/cn/docs/install", 20)?;
            let (ver, _) = zcode_desktop_link(&html)?;
            Ok(Some(ver))
        }
        MethodKind::CcswitchZip => {
            let txt = get_text("https://github.com/farion1231/cc-switch/releases/latest/download/latest.json", 20)?;
            let v: Value = serde_json::from_str(&txt).map_err(|e| format!("解析 CC Switch 更新信息失败：{e}"))?;
            Ok(v.get("version").and_then(|x| x.as_str()).map(|s| s.trim_start_matches('v').to_string()))
        }
        MethodKind::VsCodeExt { ext_id } => {
            let (ver, _) = super::plugins::fetch_vs_marketplace_ext(ext_id)?;
            Ok(if ver.is_empty() { None } else { Some(ver) })
        }
        MethodKind::VsExt { item_id, .. } => {
            let (ver, _) = super::plugins::fetch_vs_marketplace_ext(item_id)?;
            Ok(if ver.is_empty() { None } else { Some(ver) })
        }
        MethodKind::CodebuddyNative => Ok(Some(super::plugins::fetch_codebuddy_native_version()?)),
        MethodKind::OpenCodeDesktop => Ok(super::plugins::fetch_opencode_desktop_version()),
        MethodKind::QoderCnInno => Ok(None), // 官方固定最新直链，无公开版本号接口，更新时原地拉取最新安装包
        MethodKind::CodexPlusSetup => Ok(Some(github_nsis_release("BigPizzaV3/CodexPlusPlus", &codex_plus_asset_name)?.0)),
        MethodKind::DshNextSetup => Ok(Some(dsh_channel_release(true)?.0)),
        MethodKind::DshDesktopSetup => Ok(Some(dsh_channel_release(false)?.0)),
    }
}

fn codex_plus_asset_name(ver: &str) -> String {
    format!("CodexPlusPlus-{ver}-windows-x64-setup.exe")
}

fn dsh_next_asset_name(ver: &str) -> String {
    format!("DSH-NEXT-{ver}-x64-Setup.exe")
}

fn dsh_desktop_asset_name(ver: &str) -> String {
    format!("DSH-Desktop-{ver}-x64-Setup.exe")
}

/// 从 DSH 官网下载接口的 302 Location 解析 (版本号, 安装包文件名)。
/// NEXT: .../DSH-NEXT-2.0.29-next-x64-Setup.exe → ("2.0.29-next", ...)
/// 普通版: .../DSH-Desktop-2.0.18-x64-Setup.exe → ("2.0.18", ...)
pub(crate) fn parse_dsh_channel_location(loc: &str, is_next: bool) -> Option<(String, String)> {
    let clean = loc.split(['?', '#']).next().unwrap_or(loc);
    let fname = clean.rsplit('/').next()?.trim().to_string();
    let (prefix, suffix) = if is_next { ("DSH-NEXT-", "-x64-Setup.exe") } else { ("DSH-Desktop-", "-x64-Setup.exe") };
    if !fname.starts_with(prefix) || !fname.ends_with(suffix) {
        return None;
    }
    let ver = &fname[prefix.len()..fname.len() - suffix.len()];
    if ver.is_empty() || !ver.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
        return None;
    }
    let vl = ver.to_ascii_lowercase();
    if !is_next && (vl.contains("next") || vl.contains("beta")) {
        return None;
    }
    Some((ver.to_string(), fname))
}

/// 只读取 DSH 官网下载接口 302 Location（GET，不跟随重定向，HEAD 会被官网 405 拒绝）。
fn dsh_channel_location(is_next: bool) -> Result<String, String> {
    let url = if is_next {
        "https://www.dshdesktop.cn/api/downloads/windows?fromweb=1&channel=next"
    } else {
        "https://www.dshdesktop.cn/api/downloads/windows?fromweb=1"
    };
    let agent = http_agent_no_redirect()?;
    let resp = match agent.get(url).timeout(Duration::from_secs(20)).call() {
        Ok(r) => r,
        Err(ureq::Error::Status(_, r)) => r,
        Err(e) => return Err(format!("请求 DSH 官网下载渠道失败：{e}")),
    };
    let loc = resp.header("location").unwrap_or("").trim().to_string();
    if loc.is_empty() {
        return Err(format!("DSH 官网下载接口未返回重定向地址（HTTP {}）", resp.status()));
    }
    Ok(loc)
}

/// DSH 渠道 Release：优先用官网 dshdesktop.cn 对应渠道（next / 默认 stable）302 解析最新版本与安装包名，
/// 再拼 GitHub Release（anywhere-labs/dsh-desktop）下载直链并从同 tag 的 SHA256SUMS.txt 取校验值。
/// 若官网接口不可用：NEXT 回退 GitHub /releases/latest；普通版回退扫描 releases.atom 中非 next/beta 的正式 tag。
fn dsh_channel_release(is_next: bool) -> Result<(String, String, Option<HashExpect>), String> {
    let repo = "anywhere-labs/dsh-desktop";
    let build_from_ver = |ver: &str, asset_name: &str| -> (String, String, Option<HashExpect>) {
        let dl_base = format!("https://github.com/{repo}/releases/download/v{ver}");
        let url = format!("{dl_base}/{asset_name}");
        let mut expect = None;
        if let Ok(sums) = get_text(&format!("{dl_base}/SHA256SUMS.txt"), 20) {
            if let Some(hex) = parse_sha256_for_file(&sums, asset_name) {
                expect = Some(HashExpect::Sha256(hex));
            }
        }
        (ver.to_string(), url, expect)
    };

    if let Ok(loc) = dsh_channel_location(is_next) {
        if let Some((ver, asset_name)) = parse_dsh_channel_location(&loc, is_next) {
            // 官网 302 Location 目前指向 ModelScope CDN（与 GitHub Release 文件同源同 SHA256）。
            // 优先用官网返回的真实分发地址下载（国内更快、不会因 GitHub tag 未同步而 404），SHA256 仍取 GitHub 同版本校验和。
            let mut tuple = build_from_ver(&ver, &asset_name);
            if loc.starts_with("https://") || loc.starts_with("http://") {
                tuple.1 = loc;
            } else if loc.starts_with('/') {
                tuple.1 = format!("https://www.dshdesktop.cn{loc}");
            }
            return Ok(tuple);
        }
    }

    if is_next {
        return github_nsis_release(repo, &dsh_next_asset_name);
    }
    // 普通 Desktop 兜底：GitHub /releases/latest 目前指向 NEXT，因此扫描 atom feed 找正式版 tag（纯 x.y.z）
    let atom = get_text(&format!("https://github.com/{repo}/releases.atom"), 20)?;
    let mut search = atom.as_str();
    while let Some(pos) = search.find("/releases/tag/") {
        let tail = &search[pos + "/releases/tag/".len()..];
        let tag: String = tail.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-' || *c == '_').collect();
        let ver = tag.trim_start_matches('v');
        let pure = !ver.is_empty()
            && ver.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false)
            && ver.split('.').count() == 3
            && !ver.contains('-');
        if pure {
            let asset = dsh_desktop_asset_name(ver);
            let dl_base = format!("https://github.com/{repo}/releases/download/{tag}");
            if let Ok(sums) = get_text(&format!("{dl_base}/SHA256SUMS.txt"), 20) {
                if let Some(hex) = parse_sha256_for_file(&sums, &asset) {
                    return Ok((ver.to_string(), format!("{dl_base}/{asset}"), Some(HashExpect::Sha256(hex))));
                }
            }
        }
        search = &tail[tag.len().max(1)..];
        if search.is_empty() {
            break;
        }
    }
    Err("未能从官网渠道或 GitHub 正式版记录解析 DSH Desktop 最新版本".into())
}

/// 解析 GitHub Release 中的 SHA256SUMS.txt（格式：<64位hex>  <文件名> 或 <hash> *<文件名>）。
pub(crate) fn parse_sha256_for_file(sums: &str, filename: &str) -> Option<String> {
    for line in sums.lines() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        let mut parts = t.split_whitespace();
        let hash = parts.next().unwrap_or("");
        let fname = parts.next().unwrap_or("").trim_start_matches('*');
        if hash.len() == 64 && fname == filename && hash.chars().all(|c| c.is_ascii_hexdigit()) {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

/// 查询 GitHub 官方仓库最新 Release 的 NSIS 安装包（避免 api.github.com 未认证限流：解析 releases/latest 网页重定向 URL）。
/// 返回 (版本号(去 v 前缀), 下载直链, 可选 SHA256 校验值)；仓库改名时 final_url 会带新仓库名。
fn github_nsis_release(repo: &str, asset_name_fn: &dyn Fn(&str) -> String) -> Result<(String, String, Option<HashExpect>), String> {
    let page = format!("https://github.com/{repo}/releases/latest");
    let agent = http_agent()?;
    let resp = agent.get(&page).timeout(Duration::from_secs(25)).call().map_err(|e| format!("请求 GitHub Release 页面失败（{repo}）：{e}"))?;
    let final_url = resp.get_url().to_string();
    let pos = final_url.find("/releases/tag/").ok_or_else(|| format!("未能从 {repo} 的 GitHub 重定向地址解析版本号：{final_url}"))?;
    let repo_base = &final_url[..pos];
    let tag = final_url[pos + "/releases/tag/".len()..].split(['?', '#']).next().unwrap_or("").trim_end_matches('/').to_string();
    if tag.is_empty() {
        return Err(format!("未能从 {final_url} 提取 tag 版本号"));
    }
    let ver = tag.trim_start_matches('v').to_string();
    let asset_name = asset_name_fn(&ver);
    let dl_base = format!("{repo_base}/releases/download/{tag}");
    let url = format!("{dl_base}/{asset_name}");
    let mut expect = None;
    if let Ok(sums) = get_text(&format!("{dl_base}/SHA256SUMS.txt"), 20) {
        if let Some(hex) = parse_sha256_for_file(&sums, &asset_name) {
            expect = Some(HashExpect::Sha256(hex));
        }
    }
    Ok((ver, url, expect))
}

fn install_github_nsis(ctx: &ExecCtx, app_id: &str, ed: &EditionSpec, repo: &str, asset_name_fn: &dyn Fn(&str) -> String, label: &str, install_root: &Path, stage_dir: &Path) -> Result<(String, String), String> {
    let tuple = github_nsis_release(repo, asset_name_fn)?;
    run_github_nsis_tuple(ctx, app_id, ed, label, install_root, stage_dir, tuple, None)
}

fn install_dsh_channel(ctx: &ExecCtx, app_id: &str, ed: &EditionSpec, is_next: bool, label: &str, install_root: &Path, stage_dir: &Path) -> Result<(String, String), String> {
    let tuple = dsh_channel_release(is_next)?;
    // 若主下载源（如官网 302 指向的 ModelScope）下载失败，回退到 GitHub Release 同版本资产重试
    let gh_fallback = format!(
        "https://github.com/anywhere-labs/dsh-desktop/releases/download/v{}/{}",
        tuple.0,
        if is_next { dsh_next_asset_name(&tuple.0) } else { dsh_desktop_asset_name(&tuple.0) }
    );
    let fb = if gh_fallback != tuple.1 { Some(gh_fallback.as_str()) } else { None };
    run_github_nsis_tuple(ctx, app_id, ed, label, install_root, stage_dir, tuple, fb)
}

fn run_github_nsis_tuple(ctx: &ExecCtx, app_id: &str, ed: &EditionSpec, label: &str, install_root: &Path, stage_dir: &Path, (ver, url, expect): (String, String, Option<HashExpect>), fallback_url: Option<&str>) -> Result<(String, String), String> {
    (ctx.log)(&format!("从官方渠道下载 {label} v{ver}…"));
    if expect.is_none() {
        (ctx.log)("提示：未获取到 SHA256SUMS 校验值，将使用官方 HTTPS 直链下载。");
    }
    let dest = stage_dir.join(format!("{app_id}-{}-setup.exe", ed.id));
    let dl_res = download_to_file(&url, &dest, expect.as_ref(), &|d, t| (ctx.progress)("正在下载官方安装包", download_ratio(d, t) * 88.0, d, t));
    if let Err(e) = dl_res {
        if let Some(fb) = fallback_url {
            (ctx.log)(&format!("主下载源失败（{e}），切换备用官方源重试…"));
            download_to_file(fb, &dest, expect.as_ref(), &|d, t| (ctx.progress)("正在下载官方安装包", download_ratio(d, t) * 88.0, d, t))?;
        } else {
            return Err(e);
        }
    }
    (ctx.progress)("正在静默安装（NSIS）", 92.0, 0, None);
    exec_nsis(&dest, install_root, "user", ctx)?;
    fs::remove_file(&dest).ok();
    // NSIS 可能派生子进程后提前返回，轮询确认系统安装列表已登记（最多 45 秒）
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(45) {
        if read_uninstall_apps().iter().any(|r| desktop_reg_matches(app_id, ed.id, &r.display_name, &r.uninstall_string)) {
            (ctx.log)("已确认桌面版安装完成（系统安装列表已登记）。");
            return Ok((ver, String::new()));
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    (ctx.log)("静默安装进程已结束（若桌面尚未启动可稍候片刻查看开始菜单快捷方式）。");
    Ok((ver, String::new()))
}

fn extract_urls_with(html: &str, needle: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut start = 0;
    while let Some(pos) = html[start..].find("https://") {
        let abs = start + pos;
        let tail = &html[abs..];
        let end = tail
            .find(|c: char| matches!(c, '"' | '\'' | ' ' | '\n' | '\r' | '\t' | '<' | '>' | '\\' | ')'))
            .unwrap_or(tail.len());
        let u = &tail[..end];
        if u.contains(needle) && !out.iter().any(|x| x == u) {
            out.push(u.to_string());
        }
        start = abs + end.max(8);
    }
    out
}

pub fn antigravity_desktop_link(html: &str) -> Result<(String, String), String> {
    let urls = extract_urls_with(html, "/antigravity-hub/");
    let best = urls
        .into_iter()
        .filter(|u| u.contains("/windows-x64/Antigravity-x64.exe"))
        .max_by(|a, b| {
            let va = a.split("/antigravity-hub/").nth(1).and_then(|s| s.split('/').next()).unwrap_or("");
            let vb = b.split("/antigravity-hub/").nth(1).and_then(|s| s.split('/').next()).unwrap_or("");
            version_cmp(va, vb)
        });
    match best {
        Some(u) => {
            let build = u.split("/antigravity-hub/").nth(1).and_then(|s| s.split('/').next()).unwrap_or("").to_string();
            Ok((build, u))
        }
        None => Err("未能在 Antigravity 官方下载页找到 Windows x64 安装包链接".into()),
    }
}

pub fn zcode_desktop_link(html: &str) -> Result<(String, String), String> {
    let urls = extract_urls_with(html, "/zcode/electron/releases/");
    let best = urls
        .into_iter()
        .filter(|u| u.contains("/windows-x64/") && u.ends_with("-win-x64.exe"))
        .max_by(|a, b| {
            let va = a.split("/releases/").nth(1).and_then(|s| s.split('/').next()).unwrap_or("");
            let vb = b.split("/releases/").nth(1).and_then(|s| s.split('/').next()).unwrap_or("");
            version_cmp(va, vb)
        });
    match best {
        Some(u) => {
            let ver = u.split("/releases/").nth(1).and_then(|s| s.split('/').next()).unwrap_or("").to_string();
            Ok((ver, u))
        }
        None => Err("未能在 ZCode 官方安装文档中找到 Windows 安装包链接".into()),
    }
}

/* ------------------------------ 卸载注册表与 Appx 本机信息 ------------------------------ */

#[derive(Clone, Debug)]
pub struct RegApp {
    pub key_name: String,
    pub display_name: String,
    pub version: String,
    pub install_location: String,
    pub uninstall_string: String,
    pub quiet_uninstall_string: String,
    pub display_icon: String,
}

#[cfg(target_os = "windows")]
pub fn read_uninstall_apps() -> Vec<RegApp> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY};
    use winreg::RegKey;
    let mut out = Vec::new();
    for (hive, flag) in [(HKEY_CURRENT_USER, KEY_READ), (HKEY_LOCAL_MACHINE, KEY_READ), (HKEY_LOCAL_MACHINE, KEY_READ | KEY_WOW64_64KEY)] {
        let hk = RegKey::predef(hive);
        if let Ok(key) = hk.open_subkey_with_flags("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall", flag) {
            for sub in key.enum_keys().flatten() {
                if let Ok(sk) = key.open_subkey_with_flags(&sub, KEY_READ) {
                    let get = |k: &str| -> String { sk.get_value::<String, _>(k).unwrap_or_default().trim().to_string() };
                    let dn = get("DisplayName");
                    if !dn.is_empty() {
                        out.push(RegApp {
                            key_name: sub.clone(),
                            display_name: dn,
                            version: get("DisplayVersion"),
                            install_location: get("InstallLocation"),
                            uninstall_string: get("UninstallString"),
                            quiet_uninstall_string: get("QuietUninstallString"),
                            display_icon: get("DisplayIcon"),
                        });
                    }
                }
            }
        }
    }
    out
}

#[cfg(not(target_os = "windows"))]
pub fn read_uninstall_apps() -> Vec<RegApp> {
    Vec::new()
}

/// 从卸载字符串 / 图标路径推导安装目录。
pub fn dir_from_reg_entry(r: &RegApp) -> Option<PathBuf> {
    let clean = |s: &str| -> String { s.trim().trim_matches('"').to_string() };
    if !r.install_location.is_empty() {
        let p = PathBuf::from(clean(&r.install_location));
        if p.exists() || p.is_absolute() {
            return Some(p);
        }
    }
    let raw_icon = clean(&r.display_icon);
    // DisplayIcon 常带 ",0" 等图标索引后缀，如 "D:\App\WorkBuddy.exe,0"
    let icon = match raw_icon.rsplit_once(',') {
        Some((head, tail)) if !tail.trim().is_empty() && tail.trim().chars().all(|c| c.is_ascii_digit()) => head.trim().to_string(),
        _ => raw_icon,
    };
    if icon.to_ascii_lowercase().ends_with(".exe") {
        let p = PathBuf::from(icon);
        if p.is_file() {
            return p.parent().map(|x| x.to_path_buf());
        }
    }
    let us = clean(&r.uninstall_string);
    if us.to_ascii_lowercase().contains(".exe") {
        let exe_part = us.split(".exe").next().unwrap_or("").to_string() + ".exe";
        let p = PathBuf::from(exe_part);
        if p.is_absolute() && !p.to_string_lossy().to_ascii_lowercase().contains("msiexec") {
            return p.parent().map(|x| x.to_path_buf());
        }
    }
    None
}

/// 桌面应用在注册表卸载项中的匹配规则（edition_id 用于隔离国内版/国际版等并列桌面版本）。
pub fn desktop_reg_matches(app_id: &str, edition_id: &str, display_name: &str, uninstall_string: &str) -> bool {
    let dn = display_name.to_ascii_lowercase();
    let us = uninstall_string.to_ascii_lowercase();
    match app_id {
        "workbuddy" => dn.starts_with("workbuddy ") || dn == "workbuddy",
        "codex_plus" => dn == "codex++" || dn.starts_with("codex++ "),
        "dsh" => match edition_id {
            "next" => dn.starts_with("dsh next") || dn.starts_with("dsh-next"),
            "desktop" => (dn == "dsh desktop" || dn.starts_with("dsh desktop ")) && !dn.contains("next") && !dn.contains("beta"),
            _ => false,
        },
        "grok_bot" => edition_id == "desktop" && (dn == "grok bot" || dn.starts_with("grok bot ")),
        "agy" => dn.contains("antigravity"),
        "zcode" => dn.contains("zcode"),
        "codebuddy" => (dn.starts_with("codebuddy") || us.contains("codebuddy")) && !dn.contains("cli") && !us.contains("codebuddy-cli"),
        "qoder" => {
            let base = (dn.starts_with("qoder") || us.contains("qoder")) && !dn.contains("cli") && !us.contains("qodercli");
            let is_cn = dn.contains("qoder cn") || dn.contains("qodercn");
            if edition_id == "desktop_cn" {
                base && is_cn
            } else {
                base && !is_cn
            }
        }
        "opencode" => edition_id == "desktop" && (dn == "opencode" || dn.starts_with("opencode ")) && !dn.contains("cli"),
        "kimi" => dn.contains("kimi code") || dn.contains("kimicode") || us.contains("kimicode"),
        _ => false,
    }
}

#[derive(Clone, Debug)]
pub struct AppxInfo {
    pub name: String,
    pub full_name: String,
    pub version: String,
    pub install_location: String,
}

/// 批量查询 MSIX Appx 包（一次 PowerShell 调用）。只返回主应用包，排除 PrimaryRuntime 等运行时组件。
pub fn query_appx_packages() -> Vec<AppxInfo> {
    #[cfg(target_os = "windows")]
    {
        let script = "Get-AppxPackage | Where-Object { ($_.Name -eq 'AnthropicPBC.Claude' -or $_.Name -eq 'Claude' -or $_.Name -eq 'OpenAI.Codex' -or $_.Name -like '*ChatGPT*') -and $_.Name -notlike '*PrimaryRuntime*' } | Select-Object Name, PackageFullName, Version, InstallLocation | ConvertTo-Json -Compress";
        if let Ok((0, out)) = run_ps_snippet(script, Duration::from_secs(25)) {
            for line in out.lines().rev() {
                let t = line.trim();
                if t.starts_with('{') || t.starts_with('[') {
                    if let Ok(v) = serde_json::from_str::<Value>(t) {
                        let arr = match v {
                            Value::Array(a) => a,
                            other => vec![other],
                        };
                        return arr
                            .into_iter()
                            .map(|it| AppxInfo {
                                name: it.get("Name").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                                full_name: it.get("PackageFullName").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                                version: it.get("Version").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                                install_location: it.get("InstallLocation").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                            })
                            .filter(|a| !a.name.is_empty() && !a.name.contains("PrimaryRuntime"))
                            .collect();
                    }
                }
            }
        }
        Vec::new()
    }
    #[cfg(not(target_os = "windows"))]
    {
        Vec::new()
    }
}

pub fn msix_matches_app(app_id: &str, name: &str) -> bool {
    if name.contains("PrimaryRuntime") {
        return false;
    }
    match app_id {
        "claude_desktop" => name == "AnthropicPBC.Claude" || name == "Claude",
        "codex" => name == "OpenAI.Codex" || name.to_ascii_lowercase().contains("chatgpt"),
        _ => false,
    }
}

pub fn find_msix_all(app_id: &str, appx: &[AppxInfo]) -> Vec<AppxInfo> {
    appx.iter().filter(|a| msix_matches_app(app_id, &a.name)).cloned().collect()
}

pub fn find_msix_local(app_id: &str, appx: &[AppxInfo]) -> Option<AppxInfo> {
    // 同一产品可能同时存在直装 MSIX 与 Store MSIX 两个包（如 Claude 的 Claude_1.x 与 AnthropicPBC.Claude_19.x），
    // 固定偏好某一名称可能取到陈旧旧包；统一取版本号最高者。
    find_msix_all(app_id, appx)
        .into_iter()
        .max_by(|a, b| version_cmp(&a.version, &b.version))
}

/// 校验是否为纯数字点分版本（可带预发布后缀），避免把普通目录名当版本号。
fn is_clean_ver_token(s: &str) -> bool {
    extract_version_token(s).as_deref() == Some(s) && s.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false)
}

/// WorkBuddy 新版采用版本子目录布局：`<root>\versions\<ver>\WorkBuddy-app.exe`（以及 `.versions\.<ver>.stub\WorkBuddy.exe`）。
/// 原地热升级后根目录启动器 `WorkBuddy.exe` 与注册表 `DisplayVersion` 可能仍停留在旧版（如根 stub 5.12.2、实际运行 5.13.2），
/// 因此直接扫描 `versions` 下带主程序的版本目录，取最高真实版本；无匹配目录时回退空串由调用方使用注册表版本。
pub fn workbuddy_versioned_dir_version(install_root: &Path) -> String {
    let mut best = String::new();
    let Ok(rd) = fs::read_dir(install_root.join("versions")) else { return best };
    for ent in rd.flatten() {
        let dir = ent.path();
        if !dir.is_dir() {
            continue;
        }
        let raw = ent.file_name().to_string_lossy().to_string();
        let (ver, marker_ok) = if let Some(inner) = raw.strip_prefix('.').and_then(|s| s.strip_suffix(".stub")) {
            (inner.to_string(), dir.join("WorkBuddy.exe").is_file())
        } else {
            (raw, dir.join("WorkBuddy-app.exe").is_file())
        };
        if marker_ok && is_clean_ver_token(&ver) && (best.is_empty() || version_cmp(&ver, &best).is_gt()) {
            best = ver;
        }
    }
    best
}

pub fn workbuddy_local_version(reg_version: &str, install_dir: &str) -> String {
    let dir_ver = if install_dir.trim().is_empty() { String::new() } else { workbuddy_versioned_dir_version(Path::new(install_dir)) };
    max_ver_pick(&dir_ver, reg_version.trim())
}

fn max_ver_pick(a: &str, b: &str) -> String {
    if a.trim().is_empty() {
        return b.trim().to_string();
    }
    if b.trim().is_empty() {
        return a.trim().to_string();
    }
    if version_cmp(a, b).is_gt() { a.trim().to_string() } else { b.trim().to_string() }
}

/// 同一桌面软件可能有多个注册表卸载项（多版本并存、每用户+全机器各装一份）。
/// 统一选有效版本号最高的一项（版本相同保留先出现项），保证卡片识别与版本探测选中同一安装。
pub fn best_desktop_reg_entry<'a>(app_id: &str, edition_id: &str, reg_apps: &'a [RegApp]) -> Option<&'a RegApp> {
    let mut best: Option<(&'a RegApp, String)> = None;
    for r in reg_apps {
        if !desktop_reg_matches(app_id, edition_id, &r.display_name, &r.uninstall_string) {
            continue;
        }
        let eff_ver = if app_id == "workbuddy" {
            let dir = dir_from_reg_entry(r).map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
            workbuddy_local_version(&r.version, &dir)
        } else {
            r.version.trim().to_string()
        };
        let replace = match &best {
            None => true,
            Some((_, bv)) => version_cmp(&eff_ver, bv).is_gt(),
        };
        if replace {
            best = Some((r, eff_ver));
        }
    }
    best.map(|(r, _)| r)
}

/// 从目录中读取 npm 包 package.json 的版本号。
pub fn npm_pkg_version_at(root: &Path, pkg: &str) -> String {
    fs::read_to_string(root.join("node_modules").join(pkg).join("package.json"))
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .and_then(|v| v.get("version").and_then(|x| x.as_str()).map(|s| s.trim().to_string()))
        .unwrap_or_default()
}

/// 在单个目录中查找指定命令的候选启动器：优先 .cmd/.exe，避免同一前缀下 .cmd 与 .bat 重复计为多份安装。
fn find_bin_in_dir_single(base: &Path, bin_name: &str, is_npm: bool, npm_root_ok: bool) -> Option<PathBuf> {
    if bin_name.is_empty() {
        return None;
    }
    let exts: &[&str] = if is_npm { &["cmd", "bat", "ps1", "exe"] } else { &["exe", "cmd", "bat", "ps1"] };
    for ext in exts {
        let p = base.join(format!("{bin_name}.{ext}"));
        if !p.is_file() {
            continue;
        }
        if is_npm && *ext == "exe" && !npm_root_ok {
            continue;
        }
        return Some(p);
    }
    if !is_npm {
        let p = base.join(bin_name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn norm_dir_key(p: &Path) -> String {
    p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_ascii_lowercase()
}

fn push_unique_dir(v: &mut Vec<PathBuf>, d: &Path) {
    if d.as_os_str().is_empty() {
        return;
    }
    let key = norm_dir_key(d);
    if key.is_empty() || key == "\\" || key.ends_with(':') {
        return;
    }
    if !v.iter().any(|x| norm_dir_key(x) == key) {
        v.push(d.to_path_buf());
    }
}

/// 通用 CLI 多副本版本解析：扫描记录目录、默认目录、所有 PATH 目录（以及 %APPDATA%\\npm），
/// 每个安装前缀只计一次；优先取语义版本最高的一份，版本相同（或均未知）时按传入目录顺序（记录 > 默认 > PATH）取先者。
fn detect_cli_multi(
    home: &Path,
    app_id: &str,
    ed: &EditionSpec,
    preferred_dirs: &[PathBuf],
    restrict_to_preferred: bool,
    probe_version: bool,
) -> LocalInstall {
    let is_npm = matches!(ed.method, MethodKind::Npm { .. });
    let pkg = match &ed.method {
        MethodKind::Npm { pkg, .. } => *pkg,
        _ => "",
    };
    let mut search_dirs: Vec<PathBuf> = Vec::new();
    for d in preferred_dirs {
        push_unique_dir(&mut search_dirs, d);
    }
    if !restrict_to_preferred {
        push_unique_dir(&mut search_dirs, &default_dir_for(home, app_id, ed));
        for seg in current_effective_path(home).split(';').map(|s| s.trim()).filter(|s| !s.is_empty()) {
            push_unique_dir(&mut search_dirs, Path::new(seg));
        }
        if is_npm {
            push_unique_dir(&mut search_dirs, &home.join("AppData/Roaming/npm"));
        }
    }

    // (root, version)
    let mut candidates: Vec<(PathBuf, String)> = Vec::new();
    let mut seen_roots: Vec<String> = Vec::new();
    let mut query_budget = 16usize;
    for d in &search_dirs {
        let base = if ed.bin_subdir.is_empty() { d.clone() } else { d.join(ed.bin_subdir) };
        let root = install_root_from_bin(&base.join(format!("{}.cmd", ed.bin_name)), ed.bin_subdir);
        let pkg_dir_ok = if is_npm { !pkg.is_empty() && root.join("node_modules").join(pkg).is_dir() } else { true };
        let Some(bin) = find_bin_in_dir_single(&base, ed.bin_name, is_npm, pkg_dir_ok) else { continue };
        if is_npm {
            // 非 cmd/bat/ps1 的启动器必须对应 node_modules 下的目标包，防止同名原生程序混入
            let ext = bin.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
            let is_script = ext == "cmd" || ext == "bat" || ext == "ps1";
            if !is_script && !pkg_dir_ok {
                continue;
            }
            if is_script && !pkg_dir_ok {
                // 若是标准 shim（脚本内引用 node_modules/<pkg>）也认可；杂散同名 cmd 跳过
                let txt = fs::read_to_string(&bin).unwrap_or_default();
                if !txt.replace('/', "\\").to_ascii_lowercase().contains(&pkg.to_ascii_lowercase()) {
                    continue;
                }
            }
        }
        let rkey = norm_dir_key(&root);
        if seen_roots.contains(&rkey) {
            continue;
        }
        seen_roots.push(rkey);

        let mut version = if is_npm { npm_pkg_version_at(&root, pkg) } else { String::new() };
        if version.is_empty() && probe_version && query_budget > 0 {
            version = query_bin_version(&bin, home).unwrap_or_default();
            query_budget -= 1;
        }
        candidates.push((root, version.trim().to_string()));
    }

    if candidates.is_empty() {
        return LocalInstall::default();
    }
    // 选最高非空版本；全部为空则选顺序最前者
    let mut best_idx: Option<usize> = None;
    for (i, c) in candidates.iter().enumerate() {
        if c.1.is_empty() {
            continue;
        }
        if let Some(b) = best_idx {
            if version_cmp(&c.1, &candidates[b].1).is_gt() {
                best_idx = Some(i);
            }
        } else {
            best_idx = Some(i);
        }
    }
    let idx = best_idx.unwrap_or(0);
    let (root, version) = &candidates[idx];
    LocalInstall {
        installed: true,
        version: version.clone(),
        install_dir: root.to_string_lossy().to_string(),
    }
}

/* ------------------------------ 本机已安装探测汇总 ------------------------------ */

#[derive(Clone, Debug, Default)]
pub struct LocalInstall {
    pub installed: bool,
    pub version: String,
    pub install_dir: String,
}

pub struct DetectCache {
    reg_apps: Vec<RegApp>,
    appx: Vec<AppxInfo>,
    file_version_cache: HashMap<String, String>,
}

impl DetectCache {
    pub fn new() -> Self {
        Self { reg_apps: read_uninstall_apps(), appx: query_appx_packages(), file_version_cache: HashMap::new() }
    }

    fn file_version(&mut self, exe: &Path) -> String {
        let key = exe.to_string_lossy().to_string();
        if let Some(v) = self.file_version_cache.get(&key) {
            return v.clone();
        }
        let script = format!("(Get-Item -LiteralPath {}).VersionInfo.ProductVersion", ps_quote_single(&key));
        let ver = run_ps_snippet(&script, Duration::from_secs(10))
            .ok()
            .and_then(|(c, out)| if c == 0 { extract_version_token(&out).or(Some(out.trim().to_string())) } else { None })
            .unwrap_or_default();
        self.file_version_cache.insert(key, ver.clone());
        ver
    }

    pub fn detect_local(&mut self, home: &Path, app_id: &str, ed: &EditionSpec, recorded_dirs: &[PathBuf]) -> LocalInstall {
        self.detect_local_impl(home, app_id, ed, recorded_dirs, true, false)
    }

    pub fn detect_local_fast(&mut self, home: &Path, app_id: &str, ed: &EditionSpec, recorded_dirs: &[PathBuf]) -> LocalInstall {
        self.detect_local_impl(home, app_id, ed, recorded_dirs, false, false)
    }

    /// 指定安装根目录（如刚执行完安装/更新的目标目录）时，CLI 只探测这些目录内的副本，避免被机器上其它更高版本副本覆盖。
    pub fn detect_local_scoped(&mut self, home: &Path, app_id: &str, ed: &EditionSpec, dirs: &[PathBuf], restrict_cli_to_dirs: bool) -> LocalInstall {
        self.detect_local_impl(home, app_id, ed, dirs, true, restrict_cli_to_dirs && !dirs.is_empty())
    }

    fn detect_local_impl(&mut self, home: &Path, app_id: &str, ed: &EditionSpec, recorded_dirs: &[PathBuf], probe_version: bool, restrict_cli_dirs: bool) -> LocalInstall {
        match &ed.method {
            MethodKind::WingetMsix { .. } => {
                if let Some(a) = find_msix_local(app_id, &self.appx) {
                    return LocalInstall { installed: true, version: a.version, install_dir: a.install_location };
                }
                return LocalInstall::default();
            }
            MethodKind::WingetNsis { .. } | MethodKind::WingetInno { .. } | MethodKind::AntigravityDesktop | MethodKind::ZcodeDesktop | MethodKind::QoderCnInno
            | MethodKind::CodexPlusSetup | MethodKind::DshNextSetup | MethodKind::DshDesktopSetup => {
                if let Some(r) = best_desktop_reg_entry(app_id, ed.id, &self.reg_apps) {
                    let dir = dir_from_reg_entry(r).map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
                    let version = if app_id == "workbuddy" {
                        workbuddy_local_version(&r.version, &dir)
                    } else {
                        r.version.trim().to_string()
                    };
                    return LocalInstall { installed: true, version, install_dir: dir };
                }
                let _ = recorded_dirs;
                return LocalInstall::default();
            }
            MethodKind::OpenCodeDesktop => {
                let mut local = super::plugins::find_opencode_desktop_local(&self.reg_apps, recorded_dirs, &default_dir_for(home, app_id, ed));
                if local.installed && (local.version.is_empty() || probe_version) && !local.install_dir.is_empty() {
                    if let Some(exe) = super::plugins::find_opencode_desktop_exe(Path::new(&local.install_dir)) {
                        let ev = self.file_version(&exe);
                        // 若文件版本与注册表同主版本体系且更新，以文件版本为准（去除末尾 .0 仅在双方均无预发布后缀时）
                        if local.version.is_empty() {
                            local.version = ev;
                        } else if !local.version.contains('-') && ev.strip_suffix(".0").map(|x| version_cmp(x, &local.version).is_gt()).unwrap_or(false) {
                            local.version = ev.strip_suffix(".0").unwrap_or(&ev).to_string();
                        }
                    }
                }
                return local;
            }
            MethodKind::VsCodeExt { ext_id } => {
                if let Some((dir, ver)) = super::plugins::find_vscode_ext_local(home, ext_id) {
                    return LocalInstall { installed: true, version: ver, install_dir: dir.to_string_lossy().to_string() };
                }
                return LocalInstall::default();
            }
            MethodKind::VsExt { vsix_id, .. } => {
                let vs_insts = super::plugins::list_vs_instances();
                if let Some((dir, ver)) = super::plugins::find_vs_ext_local(&local_appdata(home), &vs_insts, vsix_id) {
                    return LocalInstall { installed: true, version: ver, install_dir: dir.to_string_lossy().to_string() };
                }
                return LocalInstall::default();
            }
            MethodKind::CodebuddyNative => {
                // 原生版绝不走 PATH，避免与 npm 版或同名脚本混淆；多个记录目录并存时取版本最高者
                let mut dirs: Vec<PathBuf> = Vec::new();
                for d in recorded_dirs {
                    push_unique_dir(&mut dirs, d);
                }
                if !restrict_cli_dirs {
                    push_unique_dir(&mut dirs, &default_dir_for(home, app_id, ed));
                }
                let mut candidates: Vec<(PathBuf, String)> = Vec::new();
                for d in dirs {
                    let exe = d.join("codebuddy.exe");
                    if !exe.is_file() {
                        continue;
                    }
                    let marker = fs::read_to_string(d.join(".evanone-codebuddy-native-version")).unwrap_or_default().trim().to_string();
                    let ver = if probe_version {
                        query_bin_version(&exe, home).filter(|s| !s.trim().is_empty()).unwrap_or(marker)
                    } else {
                        marker
                    };
                    candidates.push((d, ver));
                }
                if candidates.is_empty() {
                    return LocalInstall::default();
                }
                let mut best = 0usize;
                for i in 0..candidates.len() {
                    if candidates[i].1.is_empty() {
                        continue;
                    }
                    if candidates[best].1.is_empty() || version_cmp(&candidates[i].1, &candidates[best].1).is_gt() {
                        best = i;
                    }
                }
                return LocalInstall { installed: true, version: candidates[best].1.clone(), install_dir: candidates[best].0.to_string_lossy().to_string() };
            }
            MethodKind::CcswitchZip => {
                let mut dirs: Vec<PathBuf> = Vec::new();
                for d in recorded_dirs {
                    push_unique_dir(&mut dirs, d);
                }
                for r in &self.reg_apps {
                    if r.display_name.eq_ignore_ascii_case("CC Switch") {
                        if let Some(d) = dir_from_reg_entry(r) {
                            push_unique_dir(&mut dirs, &d);
                        }
                    }
                }
                if !restrict_cli_dirs {
                    push_unique_dir(&mut dirs, &default_dir_for(home, app_id, ed));
                    push_unique_dir(&mut dirs, &local_appdata(home).join("Programs/CC Switch"));
                    push_unique_dir(&mut dirs, Path::new("D:/CC Switch"));
                }
                let mut found: Vec<(PathBuf, String)> = Vec::new();
                for dir in dirs {
                    let exe = dir.join("cc-switch.exe");
                    if exe.is_file() {
                        let ver = self.file_version(&exe);
                        found.push((dir, ver));
                    }
                }
                if !found.is_empty() {
                    let mut best = 0usize;
                    for i in 0..found.len() {
                        if found[i].1.is_empty() {
                            continue;
                        }
                        if found[best].1.is_empty() || version_cmp(&found[i].1, &found[best].1).is_gt() {
                            best = i;
                        }
                    }
                    let (dir, ver) = &found[best];
                    if !ver.is_empty() || best == 0 {
                        return LocalInstall { installed: true, version: ver.clone(), install_dir: dir.to_string_lossy().to_string() };
                    }
                }
                // 若注册表里有 CC Switch（MSI 安装），也视为已安装，取版本最高项，更新走便携覆盖到该目录
                let mut reg_best: Option<&RegApp> = None;
                for r in self.reg_apps.iter().filter(|r| r.display_name.eq_ignore_ascii_case("CC Switch")) {
                    if reg_best.map(|b| version_cmp(&r.version, &b.version).is_gt()).unwrap_or(true) {
                        reg_best = Some(r);
                    }
                }
                if let Some(r) = reg_best {
                    let dir = dir_from_reg_entry(r).map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
                    return LocalInstall { installed: true, version: r.version.clone(), install_dir: dir };
                }
                return LocalInstall::default();
            }
            _ => {
                return detect_cli_multi(home, app_id, ed, recorded_dirs, restrict_cli_dirs, probe_version);
            }
        }
    }
}

pub fn query_bin_version(bin: &Path, home: &Path) -> Option<String> {
    let ext = bin.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let path_env = format!("{};{}", bin.parent().unwrap_or(home).display(), current_effective_path(home));
    let envs = vec![("PATH".to_string(), path_env)];

    // npm 的 .cmd 启动器优先提取内部 JS 入口，直接用 node.exe 运行（避开中间命令行解释器，兼容受限环境）
    if ext == "cmd" || ext == "bat" {
        if let Ok(shim) = fs::read_to_string(bin) {
            if let Some(entry) = extract_npm_entry_from_shim(&shim) {
                let candidate = bin.parent().unwrap_or(home).join(entry.replace('/', "\\"));
                let entry_path = if candidate.is_file() { candidate } else { candidate };
                if entry_path.is_file() {
                    if let Some(node_bin) = find_bin_on_path("node", home) {
                        if let Ok((code, out)) = run_process(&node_bin, &[entry_path.to_string_lossy().to_string(), "--version".to_string()], None, &envs, None, Duration::from_secs(15), &|_| {}) {
                            if let Some(v) = first_version_line(&out, code) {
                                return Some(v);
                            }
                        }
                    }
                }
            }
        }
        let raw = format!("/d /s /c \"\"{}\" --version\"", bin.display());
        if let Ok((code, out)) = run_process(&cmd_path(), &[], Some(&raw), &envs, None, Duration::from_secs(12), &|_| {}) {
            return first_version_line(&out, code);
        }
        return None;
    }

    if let Ok((code, out)) = run_process(&bin.to_path_buf(), &["--version".to_string()], None, &envs, None, Duration::from_secs(12), &|_| {}) {
        return first_version_line(&out, code);
    }
    None
}

fn first_version_line(out: &str, _code: i32) -> Option<String> {
    for line in out.lines().take(8) {
        if let Some(v) = extract_version_token(line) {
            return Some(v);
        }
    }
    None
}

/// 从 npm 生成的 .cmd shim 文本中解析出 node_modules 下目标脚本相对路径。
pub fn extract_npm_entry_from_shim(shim: &str) -> Option<String> {
    let norm = shim.replace('\\', "/");
    let pos = norm.find("node_modules/")?;
    let tail = &norm[pos..];
    for ext in [".mjs", ".cjs", ".js"] {
        if let Some(end) = tail.find(ext) {
            let rel = &tail[..end + ext.len()];
            if !rel.contains('"') && !rel.contains('%') && !rel.contains(' ') {
                return Some(rel.to_string());
            }
        }
    }
    None
}

/* ------------------------------ 便携 Node 运行时 ------------------------------ */

pub fn managed_node_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("runtime/node")
}

/// 找到可用的 Node 安装目录（含 node.exe 与 npm-cli.js）。优先使用已可用的系统 Node；否则下载内置便携 Node 22 LTS。
pub fn ensure_node_runtime(
    data_dir: &Path,
    home: &Path,
    mirror: bool,
    log: &dyn Fn(&str),
    progress: &dyn Fn(u64, Option<u64>),
) -> Result<PathBuf, String> {
    let has_usable_node = |dir: &Path| -> bool {
        dir.join("node.exe").is_file() && dir.join("node_modules/npm/bin/npm-cli.js").is_file()
    };
    // 1) 已下载的内置 Node
    let managed = managed_node_dir(data_dir);
    if has_usable_node(&managed) {
        return Ok(managed);
    }
    // 2) 系统 PATH 上的 Node（需旁边有 npm-cli.js）
    for seg in current_effective_path(home).split(';').map(|s| s.trim()).filter(|s| !s.is_empty()) {
        let dir = PathBuf::from(seg);
        let node_exe = dir.join("node.exe");
        if !node_exe.is_file() {
            continue;
        }
        if has_usable_node(&dir) {
            log(&format!("使用系统已有 Node：{}", node_exe.display()));
            return Ok(dir);
        }
        // 某些 Node 管理器（nvm 等）目录结构不同，通过 process.execPath 查询真实目录
        if let Ok((0, out)) = run_process(&node_exe, &["-p".into(), "require('path').dirname(process.execPath)".into()], None, &[], None, Duration::from_secs(10), &|_| {}) {
            if let Some(line) = out.lines().map(|l| l.trim()).find(|l| l.len() > 2 && !l.starts_with("Process")) {
                let real = PathBuf::from(line);
                if has_usable_node(&real) {
                    log(&format!("使用系统 Node（真实路径）：{}", real.display()));
                    return Ok(real);
                }
            }
        }
    }
    // 3) 下载便携 Node 22 LTS
    log("未检测到可用 Node 环境，正在准备内置便携 Node 22 LTS（约 30 MB，仅下载一次）…");
    let version = fetch_node22_version(mirror);
    let fname = format!("node-{version}-win-x64.zip");
    let urls = if mirror {
        vec![
            format!("https://registry.npmmirror.com/-/binary/node/{version}/{fname}"),
            format!("https://nodejs.org/dist/{version}/{fname}"),
        ]
    } else {
        vec![
            format!("https://nodejs.org/dist/{version}/{fname}"),
            format!("https://registry.npmmirror.com/-/binary/node/{version}/{fname}"),
        ]
    };
    let sums_text = {
        let mut s = String::new();
        for base in [
            format!("https://nodejs.org/dist/{version}/SHASUMS256.txt"),
            format!("https://registry.npmmirror.com/-/binary/node/{version}/SHASUMS256.txt"),
        ] {
            if let Ok(t) = get_text(&base, 15) {
                s = t;
                break;
            }
        }
        s
    };
    let sha = sums_text
        .lines()
        .find(|l| l.trim_end().ends_with(&fname))
        .and_then(|l| l.split_whitespace().next().map(|s| s.to_string()))
        .unwrap_or_default();

    let tmp_dir = data_dir.join("runtime/tmp");
    fs::create_dir_all(&tmp_dir).map_err(|e| format!("创建临时目录失败：{e}"))?;
    let zip_path = tmp_dir.join(&fname);
    let mut last_err = String::new();
    for url in &urls {
        let node_expect = if sha.is_empty() { None } else { Some(HashExpect::Sha256(sha.clone())) };
        match download_to_file(url, &zip_path, node_expect.as_ref(), progress) {
            Ok(_) => {
                last_err.clear();
                break;
            }
            Err(e) => {
                log(&format!("Node 下载源失败，尝试备用源：{e}"));
                last_err = e;
            }
        }
    }
    if !last_err.is_empty() {
        return Err(format!("下载便携 Node 失败：{last_err}"));
    }

    let staging = data_dir.join("runtime").join(format!("node-staging-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]));
    extract_zip_all(&zip_path, &staging, true)?;
    fs::remove_file(&zip_path).ok();
    if !has_usable_node(&staging) {
        let _ = fs::remove_dir_all(&staging);
        return Err("解压后的便携 Node 缺少 npm，安装包可能不完整".into());
    }
    if let Some(parent) = managed.parent() {
        fs::create_dir_all(parent).ok();
    }
    if managed.exists() {
        let old = data_dir.join("runtime").join(format!("node-old-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]));
        fs::rename(&managed, &old).map_err(|e| format!("替换旧 Node 目录失败：{e}"))?;
        fs::rename(&staging, &managed).map_err(|e| format!("启用新 Node 目录失败：{e}"))?;
        fs::remove_dir_all(&old).ok();
    } else {
        fs::rename(&staging, &managed).map_err(|e| format!("部署便携 Node 失败：{e}"))?;
    }
    log(&format!("便携 Node {version} 已就绪：{}", managed.display()));
    Ok(managed)
}

fn fetch_node22_version(mirror: bool) -> String {
    let urls = if mirror {
        ["https://registry.npmmirror.com/-/binary/node/index.json", "https://nodejs.org/dist/index.json"]
    } else {
        ["https://nodejs.org/dist/index.json", "https://registry.npmmirror.com/-/binary/node/index.json"]
    };
    for u in urls {
        if let Ok(txt) = get_text(u, 15) {
            if let Ok(arr) = serde_json::from_str::<Vec<Value>>(&txt) {
                for it in arr {
                    let ver = it.get("version").and_then(|x| x.as_str()).unwrap_or("");
                    let lts = it.get("lts").and_then(|x| x.as_str()).unwrap_or("");
                    if !lts.is_empty() && ver.starts_with("v22.") {
                        return ver.to_string();
                    }
                }
            }
        }
    }
    "v22.24.0".to_string()
}

/* ------------------------------ 各方法执行器 ------------------------------ */

pub struct ExecCtx<'a> {
    pub home: &'a Path,
    pub data_dir: &'a Path,
    pub dir: PathBuf,           // 目标安装目录（插件与系统托管时为空）
    pub mirror: bool,
    pub instance_id: Option<String>, // VS 插件安装的目标 Visual Studio 实例 ID
    pub log: &'a dyn Fn(&str),
    pub progress: &'a dyn Fn(&str, f64, u64, Option<u64>),
    pub tmp_dir: &'a Path,
}

fn run_installer_url(url: &str, sha256: &str, ctx: &ExecCtx, label: &str) -> Result<PathBuf, String> {
    let fname = url.split('/').next_back().and_then(|s| s.split('?').next()).filter(|s| !s.is_empty()).unwrap_or("installer.exe");
    let dest = ctx.tmp_dir.join(format!("{label}-{}", fname.replace(['/', '\\'], "_")));
    let expect = if sha256.trim().is_empty() { None } else { Some(HashExpect::Sha256(sha256.trim().to_string())) };
    (ctx.log)(&format!("开始下载 {label} 安装包：{url}"));
    download_to_file(url, &dest, expect.as_ref(), &|done, total| (ctx.progress)("正在下载安装包", download_ratio(done, total) * 90.0, done, total))?;
    Ok(dest)
}

fn download_ratio(done: u64, total: Option<u64>) -> f64 {
    match total {
        Some(t) if t > 0 => (done as f64 / t as f64).clamp(0.0, 1.0),
        _ => 0.35, // 未知总大小时给一个进行中的视觉进度
    }
}

/// 执行 NSIS 静默安装：/S /currentuser /D=<目录>（raw_arg 不带引号）。
fn exec_nsis(installer: &Path, dir: &Path, scope: &str, ctx: &ExecCtx) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("创建安装目录失败 {}：{e}", dir.display()))?;
    let mut args = vec!["/S".to_string()];
    if !scope.eq_ignore_ascii_case("machine") {
        args.push("/currentuser".to_string());
    }
    let raw = format!("/D={}", dir.display());
    (ctx.log)(&format!("静默安装参数：{} /D={}", args.join(" "), dir.display()));
    let (code, out) = run_process(installer, &args, Some(&raw), &[], None, Duration::from_secs(600), ctx.log)?;
    if code != 0 {
        return Err(format!("NSIS 静默安装返回退出码 {code}：{out}"));
    }
    Ok(())
}

pub(super) fn exec_inno(installer: &Path, dir: &Path, ctx: &ExecCtx) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("创建安装目录失败 {}：{e}", dir.display()))?;
    let args: Vec<String> = ["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/SP-", "/NOCANCEL", "/CLOSEAPPLICATIONS", "/mergetasks=!runcode"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let raw = format!("/DIR=\"{}\"", dir.display());
    (ctx.log)(&format!("Inno 静默安装到 {}", dir.display()));
    let (code, out) = run_process(installer, &args, Some(&raw), &[], None, Duration::from_secs(900), ctx.log)?;
    if code != 0 {
        return Err(format!("Inno 静默安装返回退出码 {code}：{out}"));
    }
    Ok(())
}

pub(super) fn msix_install_script(path: &str) -> String {
    // Add-AppxPackage 只提供 -Path，没有 -LiteralPath；-Path 按通配符解析，
    // 因此先转义通配符元字符，避免路径含 [ ] * ? 时找不到包。
    let escaped = path
        .replace('`', "``")
        .replace('[', "`[")
        .replace(']', "`]")
        .replace('*', "`*")
        .replace('?', "`?");
    format!(
        "$ErrorActionPreference = 'Continue'; try {{ Add-AppxPackage -Path {} -ForceApplicationShutdown -ErrorAction Stop; Write-Output 'EVANONE_MSIX_OK'; exit 0 }} catch {{ Write-Output ('EVANONE_MSIX_ERR: ' + $_.Exception.Message); if ($_.Exception.Message -match '0x80073D06|0x80073D17') {{ Write-Output 'EVANONE_MSIX_ALREADY'; exit 0 }} else {{ exit 1 }} }}",
        ps_quote_single(&escaped)
    )
}

fn exec_msix(installer: &Path, ctx: &ExecCtx) -> Result<(), String> {
    let path = installer.to_string_lossy().to_string();
    let script = msix_install_script(&path);
    let tmp_ps1 = write_temp_script(ctx.tmp_dir, "install-msix.ps1", &script)?;
    (ctx.log)("正在通过 Add-AppxPackage 静默安装/更新 MSIX…");
    let (code, out) = run_ps_file(&tmp_ps1, &[], &[], Duration::from_secs(600), ctx.log)?;
    fs::remove_file(&tmp_ps1).ok();
    if code != 0 && !out.contains("EVANONE_MSIX_OK") && !out.contains("EVANONE_MSIX_ALREADY") {
        return Err(format!("MSIX 安装失败（退出码 {code}）：\n{out}"));
    }
    Ok(())
}

fn run_official_ps1(urls: &[&str], extra_args: &[String], envs: &[(String, String)], ctx: &ExecCtx, label: &str) -> Result<(), String> {
    let mut content = None;
    for u in urls {
        match get_text(u, 30) {
            Ok(t) if t.len() > 200 => {
                content = Some(t);
                break;
            }
            Ok(_) => continue,
            Err(e) => (ctx.log)(&format!("脚本主源获取失败，尝试备用源：{e}")),
        }
    }
    let text = content.ok_or_else(|| format!("无法下载 {label} 官方安装脚本"))?;
    let path = write_temp_script(ctx.tmp_dir, &format!("{label}-install.ps1"), &text)?;
    let envs_with_path = {
        let mut v: Vec<(String, String)> = proxy_env_pairs();
        for (k, val) in envs {
            v.retain(|(ek, _)| !ek.eq_ignore_ascii_case(k));
            v.push((k.clone(), val.clone()));
        }
        v
    };
    let (code, out) = run_ps_file(&path, extra_args, &envs_with_path, Duration::from_secs(1500), ctx.log)?;
    fs::remove_file(&path).ok();
    if code != 0 {
        return Err(format!("{label} 官方脚本退出码 {code}：\n{out}"));
    }
    Ok(())
}

/// 执行一个版本的完整安装/更新流程（在工作线程内调用）。
pub fn execute_install(ctx: &ExecCtx, app_id: &str, ed: &EditionSpec) -> Result<(String, String), String> {
    fs::create_dir_all(ctx.tmp_dir).map_err(|e| format!("创建临时目录失败：{e}"))?;
    let install_root = ctx.dir.clone();
    let stage_dir = ctx.tmp_dir.join(format!("dl-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]));
    fs::create_dir_all(&stage_dir).map_err(|e| format!("创建下载目录失败：{e}"))?;

    match &ed.method {
        MethodKind::ClaudeNative => {
            let ver = fetch_latest_version(ctx.home, app_id, ed, ctx.mirror)?.ok_or("获取最新版本失败")?;
            let arch = if cfg!(target_arch = "aarch64") { "win32-arm64" } else { "win32-x64" };
            let manifest_url = format!("https://downloads.claude.ai/claude-code-releases/{ver}/manifest.json");
            let manifest: Value = serde_json::from_str(&get_text(&manifest_url, 20)?).map_err(|e| format!("解析 Claude manifest 失败：{e}"))?;
            let sha = manifest
                .get("platforms")
                .and_then(|p| p.get(arch))
                .and_then(|p| p.get("checksum"))
                .and_then(|c| c.as_str())
                .unwrap_or("");
            let url = format!("https://downloads.claude.ai/claude-code-releases/{ver}/{arch}/claude.exe");
            let dest_tmp = stage_dir.join("claude.exe");
            (ctx.log)(&format!("下载 Claude Code v{ver}（{arch}）…"));
            let expect = if sha.is_empty() { None } else { Some(HashExpect::Sha256(sha.to_string())) };
            download_to_file(&url, &dest_tmp, expect.as_ref(), &|d, t| (ctx.progress)("正在下载 claude.exe", download_ratio(d, t) * 92.0, d, t))?;
            install_downloaded_file(&dest_tmp, &install_root.join("claude.exe"))?;
            finalize_cli_path(&install_root, ed.bin_subdir, ctx)?;
            Ok((ver, install_root.join("claude.exe").to_string_lossy().to_string()))
        }
        MethodKind::CodexZip => {
            let ver = fetch_npm_latest("@openai/codex", ctx.mirror)?;
            let target = if cfg!(target_arch = "aarch64") { "codex-aarch64-pc-windows-msvc.exe.zip" } else { "codex-x86_64-pc-windows-msvc.exe.zip" };
            let url = format!("https://github.com/openai/codex/releases/download/rust-v{ver}/{target}");
            let zip = stage_dir.join("codex.zip");
            (ctx.log)(&format!("下载 Codex v{ver} 官方二进制包…"));
            download_to_file(&url, &zip, None, &|d, t| (ctx.progress)("正在下载 Codex", download_ratio(d, t) * 92.0, d, t))?;
            extract_zip_matching(&zip, |n| n.replace('\\', "/").to_ascii_lowercase().ends_with("codex.exe"), &install_root.join("codex.exe"))?;
            finalize_cli_path(&install_root, ed.bin_subdir, ctx)?;
            Ok((ver, install_root.join("codex.exe").to_string_lossy().to_string()))
        }
        MethodKind::OpencodeZip => {
            let ver = fetch_npm_latest("opencode-ai", ctx.mirror)?;
            let url = format!("https://github.com/anomalyco/opencode/releases/download/v{ver}/opencode-windows-x64.zip");
            let zip = stage_dir.join("opencode.zip");
            (ctx.log)(&format!("下载 OpenCode v{ver} 官方压缩包…"));
            download_to_file(&url, &zip, None, &|d, t| (ctx.progress)("正在下载 OpenCode", download_ratio(d, t) * 92.0, d, t))?;
            extract_zip_matching(&zip, |n| n.replace('\\', "/").to_ascii_lowercase().ends_with("opencode.exe"), &install_root.join("opencode.exe"))?;
            finalize_cli_path(&install_root, ed.bin_subdir, ctx)?;
            Ok((ver, install_root.join("opencode.exe").to_string_lossy().to_string()))
        }
        MethodKind::KimiExe => {
            let ver = get_text("https://code.kimi.com/kimi-code/latest", 15)?.trim().to_string();
            let base = format!("https://code.kimi.com/kimi-code/binaries/{ver}");
            let sha_txt = get_text(&format!("{base}/kimi-code-win32-x64.exe.sha256"), 15).unwrap_or_default();
            let sha = sha_txt.split_whitespace().next().unwrap_or("").to_string();
            let tmp = stage_dir.join("kimi.exe");
            (ctx.log)(&format!("下载 Kimi Code v{ver} 二进制…"));
            let expect = if sha.is_empty() { None } else { Some(HashExpect::Sha256(sha)) };
            download_to_file(&format!("{base}/kimi-code-win32-x64.exe"), &tmp, expect.as_ref(), &|d, t| (ctx.progress)("正在下载 Kimi Code", download_ratio(d, t) * 92.0, d, t))?;
            install_downloaded_file(&tmp, &install_root.join("kimi.exe"))?;
            finalize_cli_path(&install_root, ed.bin_subdir, ctx)?;
            Ok((ver, install_root.join("kimi.exe").to_string_lossy().to_string()))
        }
        MethodKind::AgyCli => {
            let txt = get_text("https://antigravity-cli-auto-updater-974169037036.us-central1.run.app/manifests/windows_amd64.json", 20)?;
            let v: Value = serde_json::from_str(&txt).map_err(|e| format!("解析 Agy manifest 失败：{e}"))?;
            let ver = v.get("version").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let url = v.get("url").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let sha512 = v.get("sha512").and_then(|x| x.as_str()).unwrap_or("").to_string();
            if url.is_empty() {
                return Err("Agy manifest 缺少下载地址".into());
            }
            let tmp = stage_dir.join("agy.exe");
            let expect = if sha512.is_empty() { None } else { Some(HashExpect::Sha512(sha512)) };
            download_to_file(&url, &tmp, expect.as_ref(), &|d, t| (ctx.progress)("正在下载 Antigravity CLI", download_ratio(d, t) * 92.0, d, t))?;
            install_downloaded_file(&tmp, &install_root.join("agy.exe"))?;
            finalize_cli_path(&install_root, ed.bin_subdir, ctx)?;
            Ok((ver, install_root.join("agy.exe").to_string_lossy().to_string()))
        }
        MethodKind::Npm { pkg, bin, extra } => {
            let node_dir = ensure_node_runtime(ctx.data_dir, ctx.home, ctx.mirror, ctx.log, &|d, t| (ctx.progress)("正在准备便携 Node", download_ratio(d, t) * 30.0, d, t))?;
            let node_exe = node_dir.join("node.exe");
            let npm_cli = node_dir.join("node_modules/npm/bin/npm-cli.js");
            // 安装前确认系统原本是否已有独立 Node（决定是否需要把托管 Node 追加到用户 PATH）
            let system_had_node = current_effective_path(ctx.home)
                .split(';')
                .map(|s| s.trim())
                .filter(|s| !s.is_empty() && PathBuf::from(s) != node_dir)
                .any(|seg| PathBuf::from(seg).join("node.exe").is_file());

            fs::create_dir_all(&install_root).map_err(|e| format!("创建安装目录失败：{e}"))?;
            let envs: Vec<(String, String)> = vec![(
                "PATH".to_string(),
                format!("{};{}", node_dir.display(), current_effective_path(ctx.home)),
            )];
            let registries = if ctx.mirror {
                ["https://registry.npmmirror.com", "https://registry.npmjs.org"]
            } else {
                ["https://registry.npmjs.org", "https://registry.npmmirror.com"]
            };
            let mut last_err = String::new();
            for reg in registries {
                let mut args: Vec<String> = vec![
                    npm_cli.to_string_lossy().to_string(),
                    "install".into(),
                    "-g".into(),
                    "--prefix".into(),
                    install_root.to_string_lossy().to_string(),
                    format!("{pkg}@latest"),
                    "--registry".into(),
                    reg.to_string(),
                    "--loglevel=info".into(),
                ];
                for ex in *extra {
                    args.push(ex.to_string());
                }
                (ctx.log)(&format!("执行 npm install -g {pkg}@latest（registry: {reg}）→ {}", install_root.display()));
                (ctx.progress)("npm 正在安装依赖与二进制", 45.0, 0, None);
                let start = Instant::now();
                let (code, out) = run_process(&node_exe, &args, None, &envs, None, Duration::from_secs(1200), &|line| {
                    // 把 npm 日志转交外层并顺带刷新动态百分比
                    (ctx.log)(line);
                    let pct = (45.0 + (start.elapsed().as_secs() as f64 * 0.35)).min(93.0);
                    (ctx.progress)("npm 正在安装依赖与二进制", pct, 0, None);
                })?;
                if code == 0 {
                    last_err.clear();
                    break;
                }
                last_err = format!("npm 退出码 {code}：{}", out.lines().rev().take(15).collect::<Vec<_>>().join("\n"));
                (ctx.log)(&format!("当前 npm 源安装失败（{reg}），尝试备用源…"));
            }
            if !last_err.is_empty() {
                return Err(format!("npm 安装 {pkg} 失败：\n{last_err}"));
            }
            let bin_path = find_bin_in_dir(&install_root, "", ed.bin_name)
                .or_else(|| find_bin_in_dir(&install_root, "", bin))
                .ok_or_else(|| format!("安装结束但未在 {} 找到 {bin} 启动器", install_root.display()))?;
            // 写入 PATH：CLI 目录前置；若原本没有系统 Node，托管 Node 追加到用户 PATH 末尾供 .cmd 调用 node
            let prepend = if ed.bin_subdir.is_empty() { vec![install_root.clone()] } else { vec![install_root.join(ed.bin_subdir)] };
            let append = if !system_had_node && node_dir.starts_with(ctx.data_dir) { vec![node_dir.clone()] } else { vec![] };
            if let Err(e) = ensure_user_path(&prepend, &append, ctx.log) {
                (ctx.log)(&format!("自动写入 PATH 未成功（可手动添加 {} 到 PATH）：{e}", prepend[0].display()));
            }
            let mut ver = query_bin_version(&bin_path, ctx.home).unwrap_or_default();
            if ver.is_empty() {
                if let Ok(raw) = fs::read_to_string(install_root.join("node_modules").join(pkg).join("package.json")) {
                    if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                        ver = v.get("version").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    }
                }
            }
            (ctx.log)(&format!("已生成启动器：{}", bin_path.display()));
            Ok((ver, bin_path.to_string_lossy().to_string()))
        }
        MethodKind::McodeScript => {
            (ctx.progress)("官方脚本正在安装 MCode", 35.0, 0, None);
            let envs = vec![
                ("MCODE_INSTALL_DIR".to_string(), install_root.to_string_lossy().to_string()),
                ("MCODE_DOWNLOAD_MIRROR".to_string(), if ctx.mirror { "cn".into() } else { "global".into() }),
            ];
            run_official_ps1(&["https://filecdn.minimax.chat/public/install.ps1"], &[], &envs, ctx, "mcode")?;
            finalize_cli_path(&install_root, ed.bin_subdir, ctx)?;
            let ver = fetch_npm_latest("@minimax-ai/code", ctx.mirror).unwrap_or_default();
            Ok((ver, install_root.join("mcode.cmd").to_string_lossy().to_string()))
        }
        MethodKind::HermesScript => {
            (ctx.progress)("官方脚本正在安装 Hermes Agent", 25.0, 0, None);
            let install_sub = install_root.join("hermes-agent");
            let args = vec![
                "-HermesHome".to_string(), install_root.to_string_lossy().to_string(),
                "-InstallDir".to_string(), install_sub.to_string_lossy().to_string(),
                "-NonInteractive".to_string(),
                "-NoGatewayService".to_string(),
                "-SkipBrowser".to_string(),
            ];
            run_official_ps1(
                &["https://hermes-agent.nousresearch.com/install.ps1", "https://raw.githubusercontent.com/NousResearch/hermes-agent/main/scripts/install.ps1"],
                &args,
                &[],
                ctx,
                "hermes",
            )?;
            let bin_dir = install_root.join("bin");
            let bin_path = find_bin_in_dir(&install_root, "bin", "hermes").unwrap_or_else(|| bin_dir.join("hermes.exe"));
            finalize_cli_path(&install_root, ed.bin_subdir, ctx)?;
            let ver = fetch_latest_version(ctx.home, app_id, ed, ctx.mirror).ok().flatten().unwrap_or_default();
            Ok((ver, bin_path.to_string_lossy().to_string()))
        }
        MethodKind::OmpScript => {
            (ctx.progress)("官方脚本正在安装 OMP 预编译二进制", 35.0, 0, None);
            let envs = vec![("PI_INSTALL_DIR".to_string(), install_root.to_string_lossy().to_string())];
            let args = vec!["-Binary".to_string()];
            run_official_ps1(&["https://omp.sh/install.ps1"], &args, &envs, ctx, "omp")?;
            let bin_path = install_root.join("omp.exe");
            finalize_cli_path(&install_root, ed.bin_subdir, ctx)?;
            let ver = query_bin_version(&bin_path, ctx.home).unwrap_or_default();
            Ok((ver, bin_path.to_string_lossy().to_string()))
        }
        MethodKind::WingetMsix { pkg_id } => {
            let w = winget_installer(pkg_id, "msix")?;
            (ctx.progress)("正在下载 MSIX 安装包", 5.0, 0, None);
            let installer = run_installer_url(&w.url, &w.sha256, ctx, "msix")?;
            (ctx.progress)("正在静默部署 MSIX", 92.0, 0, None);
            exec_msix(&installer, ctx)?;
            fs::remove_file(&installer).ok();
            Ok((w.version, String::new()))
        }
        MethodKind::WingetNsis { pkg_id } => {
            let w = winget_installer(pkg_id, "nullsoft")?;
            let installer = run_installer_url(&w.url, &w.sha256, ctx, "nsis")?;
            (ctx.progress)("正在静默安装（NSIS）", 93.0, 0, None);
            exec_nsis(&installer, &install_root, &w.scope, ctx)?;
            fs::remove_file(&installer).ok();
            Ok((w.version, String::new()))
        }
        MethodKind::WingetInno { pkg_id } => {
            let w = winget_installer(pkg_id, "inno")?;
            let installer = run_installer_url(&w.url, &w.sha256, ctx, "inno")?;
            (ctx.progress)("正在静默安装（Inno Setup）", 93.0, 0, None);
            exec_inno(&installer, &install_root, ctx)?;
            fs::remove_file(&installer).ok();
            Ok((w.version, String::new()))
        }
        MethodKind::AntigravityDesktop => {
            let html = get_text("https://antigravity.google/download", 20)?;
            let (ver_build, url) = antigravity_desktop_link(&html)?;
            (ctx.log)(&format!("下载 Antigravity 桌面版 {ver_build}…"));
            let dest = stage_dir.join("Antigravity-x64.exe");
            download_to_file(&url, &dest, None, &|d, t| (ctx.progress)("正在下载 Antigravity 桌面版", download_ratio(d, t) * 90.0, d, t))?;
            exec_nsis(&dest, &install_root, "user", ctx)?;
            fs::remove_file(&dest).ok();
            let ver = ver_build.split('-').next().unwrap_or(&ver_build).to_string();
            Ok((ver, String::new()))
        }
        MethodKind::ZcodeDesktop => {
            let html = get_text("https://zcode.z.ai/cn/docs/install", 20)?;
            let (ver, url) = zcode_desktop_link(&html)?;
            (ctx.log)(&format!("下载 ZCode 桌面版 v{ver}…"));
            let dest = stage_dir.join("ZCode-setup.exe");
            download_to_file(&url, &dest, None, &|d, t| (ctx.progress)("正在下载 ZCode 桌面版", download_ratio(d, t) * 90.0, d, t))?;
            exec_nsis(&dest, &install_root, "user", ctx)?;
            fs::remove_file(&dest).ok();
            Ok((ver, String::new()))
        }
        MethodKind::CcswitchZip => {
            let latest_txt = get_text("https://github.com/farion1231/cc-switch/releases/latest/download/latest.json", 20)?;
            let v: Value = serde_json::from_str(&latest_txt).map_err(|e| format!("解析 latest.json 失败：{e}"))?;
            let ver = v.get("version").and_then(|x| x.as_str()).unwrap_or("").trim_start_matches('v').to_string();
            let url = format!("https://github.com/farion1231/cc-switch/releases/download/v{ver}/CC-Switch-v{ver}-Windows-Portable.zip");
            let zip = stage_dir.join("ccswitch.zip");
            download_to_file(&url, &zip, None, &|d, t| (ctx.progress)("正在下载 CC Switch 便携版", download_ratio(d, t) * 90.0, d, t))?;
            (ctx.progress)("正在解压覆盖到目标目录", 93.0, 0, None);
            extract_zip_all(&zip, &install_root, false)?;
            fs::remove_file(&zip).ok();
            let exe = install_root.join("cc-switch.exe");
            ensure_desktop_shortcut(&exe, "CC Switch", ctx.home, ctx.log);
            Ok((ver, exe.to_string_lossy().to_string()))
        }
        MethodKind::VsCodeExt { ext_id } => super::plugins::install_vscode_ext(ctx, ext_id),
        MethodKind::VsExt { item_id, vsix_id, max_vs_major } => super::plugins::install_vs_ext(ctx, item_id, vsix_id, *max_vs_major),
        MethodKind::CodebuddyNative => super::plugins::install_codebuddy_native(ctx),
        MethodKind::OpenCodeDesktop => super::plugins::install_opencode_desktop(ctx),
        MethodKind::QoderCnInno => super::plugins::install_qoder_cn_ide(ctx),
        MethodKind::CodexPlusSetup => install_github_nsis(ctx, app_id, ed, "BigPizzaV3/CodexPlusPlus", &codex_plus_asset_name, "Codex++", &install_root, &stage_dir),
        MethodKind::DshNextSetup => install_dsh_channel(ctx, app_id, ed, true, "DSH NEXT 桌面版", &install_root, &stage_dir),
        MethodKind::DshDesktopSetup => install_dsh_channel(ctx, app_id, ed, false, "DSH Desktop 桌面版", &install_root, &stage_dir),
    }
}

fn finalize_cli_path(install_root: &Path, bin_subdir: &str, ctx: &ExecCtx) -> Result<(), String> {
    let path_dir = if !bin_subdir.is_empty() { install_root.join(bin_subdir) } else { install_root.to_path_buf() };
    if let Err(e) = ensure_user_path(&[path_dir], &[], ctx.log) {
        (ctx.log)(&format!("自动写入 PATH 未成功（可手动将 {} 加入 PATH）：{e}", install_root.display()));
    }
    Ok(())
}
