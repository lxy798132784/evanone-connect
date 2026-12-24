//! 第三方 / 官方供应商接入模板（参考 cc-switch providerPresets 与 Codex++ presets.ts）。
//! 每个模板提供 OpenAI 兼容地址、Anthropic 兼容地址、Codex wire_api、默认模型清单与 Key 获取入口。

use crate::model::ProviderPreset;

#[allow(clippy::too_many_arguments)]
fn p(
    id: &str,
    name: &str,
    category: &str,
    category_label: &str,
    protocol: &str,
    protocol_label: &str,
    wire_api: &str,
    base_openai: &str,
    base_anthropic: &str,
    models_url: &str,
    api_format: &str,
    model_list: &[&str],
    claude_model: &str,
    codex_model: &str,
    gemini_model: &str,
    website_url: &str,
    api_key_url: &str,
    key_placeholder: &str,
    region_tag: &str,
    note: &str,
) -> ProviderPreset {
    ProviderPreset {
        id: id.into(),
        name: name.into(),
        category: category.into(),
        category_label: category_label.into(),
        protocol: protocol.into(),
        protocol_label: protocol_label.into(),
        wire_api: wire_api.into(),
        base_openai: base_openai.into(),
        base_anthropic: base_anthropic.into(),
        models_url: models_url.into(),
        api_format: api_format.into(),
        model_list: model_list.iter().map(|s| s.to_string()).collect(),
        claude_model: claude_model.into(),
        claude_sonnet: claude_model.into(),
        claude_haiku: String::new(),
        claude_opus: String::new(),
        codex_model: codex_model.into(),
        gemini_model: gemini_model.into(),
        website_url: website_url.into(),
        api_key_url: api_key_url.into(),
        key_placeholder: key_placeholder.into(),
        region_tag: region_tag.into(),
        note: note.into(),
    }
}

pub fn presets() -> Vec<ProviderPreset> {
    vec![
        // ---------------- 官方供应商 ----------------
        p(
            "openai", "OpenAI 官方", "official", "官方供应商", "responses", "OpenAI Responses", "responses",
            "https://api.openai.com/v1", "https://api.openai.com", "", "openai",
            &["gpt-5.5", "gpt-5.4", "gpt-5.4-mini"], "", "", "",
            "https://platform.openai.com", "https://platform.openai.com/api-keys", "sk-...", "海外", "OpenAI 原生接口适用于 Codex 等 OpenAI 协议客户端；海外官方接口通常需要开启系统代理。Claude 系客户端请使用支持 Anthropic 协议的中转站模板。",
        ),
        p(
            "anthropic", "Anthropic 官方", "official", "官方供应商", "anthropic", "Anthropic Messages", "responses",
            "https://api.anthropic.com/v1", "https://api.anthropic.com", "https://api.anthropic.com/v1/models", "openai",
            &["claude-sonnet-4-6", "claude-opus-4-6", "claude-haiku-4-5"], "claude-sonnet-4-6", "", "",
            "https://www.anthropic.com", "https://console.anthropic.com/settings/keys", "sk-ant-...", "海外", "Anthropic 官方接口主要面向 Claude Code / Claude 桌面版等 Anthropic 协议客户端；Key 形如 sk-ant-...。",
        ),
        p(
            "google-gemini", "Google Gemini 官方", "official", "官方供应商", "gemini", "Gemini 原生 / OpenAI 兼容", "responses",
            "https://generativelanguage.googleapis.com/v1beta/openai", "https://generativelanguage.googleapis.com", "https://generativelanguage.googleapis.com/v1beta/models", "gemini",
            &["gemini-2.5-pro", "gemini-2.5-flash"], "", "", "",
            "https://ai.google.dev", "https://aistudio.google.com/apikey", "AIza...", "海外", "已配置 Gemini 原生模型拉取（/v1beta/models）与 Gemini CLI 基础地址，特别适合 Gemini CLI；OpenAI 兼容地址供其他 OpenAI 客户端使用。",
        ),
        p(
            "xai", "xAI Grok 官方", "official", "官方供应商", "responses", "OpenAI Responses", "responses",
            "https://api.x.ai/v1", "https://api.x.ai", "", "openai",
            &["grok-4", "grok-4-fast"], "", "", "",
            "https://x.ai/grok", "https://console.x.ai", "xai-...", "海外", "适合 Grok Build CLI 与支持 OpenAI Responses 的客户端。",
        ),
        p(
            "groq", "Groq 官方", "official", "官方供应商", "chatCompletions", "OpenAI Chat Completions", "chat",
            "https://api.groq.com/openai/v1", "https://api.groq.com/openai/v1", "", "openai",
            &["llama-3.3-70b-versatile", "openai/gpt-oss-120b"], "", "", "",
            "https://groq.com", "https://console.groq.com/keys", "gsk_...", "海外", "Groq 使用 OpenAI Chat Completions 协议（Codex 已设为 wire_api = chat）。",
        ),

        // ---------------- 国内厂商 ----------------
        p(
            "deepseek", "DeepSeek 官方", "cn_official", "国内厂商", "responses", "OpenAI Responses / Anthropic", "responses",
            "https://api.deepseek.com/v1", "https://api.deepseek.com/anthropic", "https://api.deepseek.com/models", "openai",
            &["deepseek-v4-flash", "deepseek-v4-pro"], "deepseek-chat", "", "",
            "https://platform.deepseek.com", "https://platform.deepseek.com/api_keys", "sk-...", "国内", "同时提供 OpenAI 与 Anthropic（/anthropic）双出口；Claude Code 也可直接选用。若账号不支持 Responses，可在高级设置把 Codex 协议改为 chat。",
        ),
        p(
            "kimi", "Kimi / Moonshot（国内）", "cn_official", "国内厂商", "chatCompletions", "Chat / Anthropic 双协议", "chat",
            "https://api.moonshot.cn/v1", "https://api.moonshot.cn/anthropic", "", "openai",
            &["kimi-k2.6", "kimi-for-coding"], "", "", "",
            "https://platform.moonshot.cn", "https://platform.moonshot.cn/console/api-keys", "sk-...", "国内", "OpenAI 走 api.moonshot.cn/v1（Chat Completions），Claude 系走 Anthropic 端点 api.moonshot.cn/anthropic。",
        ),
        p(
            "kimi-coding", "Kimi For Coding 套餐", "cn_official", "国内厂商", "responses", "Responses / Anthropic", "responses",
            "https://api.kimi.com/coding/v1", "https://api.kimi.com/coding", "", "openai",
            &["kimi-for-coding"], "kimi-for-coding", "", "",
            "https://www.kimi.com/code/", "https://www.kimi.com/code/", "sk-...", "国内", "Kimi 编程套餐专用地址，默认模型别名 kimi-for-coding；Claude Code 默认上下文窗口建议保持默认。",
        ),
        p(
            "zhipu-glm", "智谱 GLM（国内）", "cn_official", "国内厂商", "chatCompletions", "Chat Completions / Anthropic", "chat",
            "https://open.bigmodel.cn/api/paas/v4", "https://open.bigmodel.cn/api/anthropic", "", "openai",
            &["glm-4.7", "glm-4.6"], "glm-4.7", "", "",
            "https://open.bigmodel.cn", "https://open.bigmodel.cn/usercenter/apikeys", "", "国内", "智谱开放平台通用接口；若购买的是 GLM Coding Plan，OpenAI 地址也可改为 https://open.bigmodel.cn/api/coding/paas/v4。",
        ),
        p(
            "zai-global", "智谱 Z.ai（国际版）", "cn_official", "国内厂商", "chatCompletions", "Chat Completions / Anthropic", "chat",
            "https://api.z.ai/api/paas/v4", "https://api.z.ai/api/anthropic", "", "openai",
            &["glm-4.7", "glm-4.6"], "glm-4.7", "", "",
            "https://z.ai", "https://z.ai/manage-apikey/apikey-list", "", "海外", "智谱海外平台 Z.ai 接口地址。",
        ),
        p(
            "bailian", "阿里云百炼（通义 Qwen）", "cn_official", "国内厂商", "chatCompletions", "OpenAI 兼容模式", "chat",
            "https://dashscope.aliyuncs.com/compatible-mode/v1", "", "", "openai",
            &["qwen3-coder-plus", "qwen-max"], "", "", "",
            "https://bailian.console.aliyun.com", "https://bailian.console.aliyun.com/#/api-key", "sk-...", "国内", "阿里云百炼兼容模式（Chat Completions）。Claude 系客户端若无 Anthropic 端点，建议通过中转站转换协议。",
        ),
        p(
            "minimax", "MiniMax 官方（国内）", "cn_official", "国内厂商", "chatCompletions", "Chat / Anthropic 双协议", "chat",
            "https://api.minimaxi.com/v1", "https://api.minimaxi.com/anthropic", "", "openai",
            &["MiniMax-M3", "MiniMax-M2.7"], "", "", "",
            "https://platform.minimaxi.com", "https://platform.minimaxi.com/user-center/basic-information/interface-key", "eyJ...", "国内", "MiniMax 国内开放平台；海外账号请把域名改为 api.minimax.io。",
        ),
        p(
            "volcano-ark", "火山引擎 Ark（豆包）", "cn_official", "国内厂商", "chatCompletions", "OpenAI 兼容 / Coding", "chat",
            "https://ark.cn-beijing.volces.com/api/v3", "https://ark.cn-beijing.volces.com/api/compatible", "", "openai",
            &["doubao-seed-1-6-250615", "ark-code-latest"], "", "", "",
            "https://www.volcengine.com/product/ark", "https://console.volcengine.com/ark/region:ark+cn-beijing/apiKey", "", "国内", "火山方舟按模型/推理接入点（ep-...）授权，先点「获取模型列表」查看你账号下真实可用的模型 ID。Coding Plan 可把 OpenAI 地址改为 .../api/coding/v3。",
        ),
        p(
            "stepfun", "阶跃星辰 StepFun", "cn_official", "国内厂商", "chatCompletions", "OpenAI 兼容", "chat",
            "https://api.stepfun.com/v1", "https://api.stepfun.com", "", "openai",
            &["step-3", "step-2-16k"], "", "", "",
            "https://platform.stepfun.com", "https://platform.stepfun.com/interface-key", "", "国内", "阶跃星辰开放平台 OpenAI 兼容接口。",
        ),

        // ---------------- 聚合与中转 ----------------
        p(
            "siliconflow", "硅基流动 SiliconFlow", "aggregator", "聚合与中转", "chatCompletions", "OpenAI 兼容 / Anthropic", "chat",
            "https://api.siliconflow.cn/v1", "https://api.siliconflow.cn", "", "openai",
            &["deepseek-ai/DeepSeek-V3.2", "Qwen/Qwen3-Coder"], "", "", "",
            "https://siliconflow.cn", "https://cloud.siliconflow.cn/account/ak", "sk-...", "国内", "聚合多家开源模型，支持 OpenAI 与 Anthropic 协议；海外站可把域名改为 api.siliconflow.com。",
        ),
        p(
            "openrouter", "OpenRouter 聚合", "aggregator", "聚合与中转", "chatCompletions", "OpenAI 兼容 / Anthropic", "chat",
            "https://openrouter.ai/api/v1", "https://openrouter.ai/api", "https://openrouter.ai/api/v1/models", "openai",
            &["anthropic/claude-sonnet-4.6", "openai/gpt-5.5"], "", "", "",
            "https://openrouter.ai", "https://openrouter.ai/keys", "sk-or-...", "海外", "全球模型聚合网关，模型 ID 通常带厂商前缀（如 anthropic/...）。海外网络建议开启系统代理。",
        ),
        p(
            "modelscope", "ModelScope 魔搭", "aggregator", "聚合与中转", "chatCompletions", "OpenAI 兼容 / Anthropic", "chat",
            "https://api-inference.modelscope.cn/v1", "https://api-inference.modelscope.cn", "", "openai",
            &["Qwen/Qwen3-Coder-30B-A3B-Instruct", "deepseek-ai/DeepSeek-V3.2"], "", "", "",
            "https://modelscope.cn", "https://modelscope.cn/my/myaccesstoken", "ms-...", "国内", "魔搭社区 API-Inference，Key 以 ms- 开头（需先在魔搭绑定阿里云账号）。",
        ),
        p(
            "aihubmix", "AiHubMix 聚合中转", "aggregator", "聚合与中转", "responses", "OpenAI Responses / Anthropic", "responses",
            "https://aihubmix.com/v1", "https://aihubmix.com", "", "openai",
            &["gpt-5.5", "claude-sonnet-4-6"], "", "", "",
            "https://aihubmix.com", "https://aihubmix.com", "sk-...", "海外", "支持 Responses 的中转聚合服务示例；也可参考其格式接入你自己的其他中转站。",
        ),
        p(
            "custom-relay", "自定义中转站（New API 等）", "custom", "自定义", "chatCompletions", "中转站 OpenAI / Anthropic 双出口", "responses",
            "", "", "", "openai",
            &[], "", "", "",
            "", "", "sk-...", "", "填入任意中转站的 OpenAI 兼容地址（例如 https://example.com/v1）；若中转站与 evanone 一样兼容 Anthropic，Anthropic 地址填站点根地址（不带 /v1），可点「按 OpenAI 地址推导」自动填。Codex 默认 wire_api = responses，不支持 Responses 的中转站请改为 chat。",
        ),
        p(
            "custom-openai", "其他 OpenAI 兼容 / 本地模型", "custom", "自定义", "chatCompletions", "OpenAI Chat Completions", "chat",
            "", "", "", "openai",
            &[], "", "", "",
            "", "", "sk-...", "", "适合任意 OpenAI Chat Completions 服务商或本地 Ollama / vLLM / LM Studio（例如 http://127.0.0.1:11434/v1，本地服务 Key 可随便填如 ollama-local）。",
        ),
    ]
}

#[tauri::command]
pub fn list_provider_presets() -> Vec<ProviderPreset> {
    presets()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_are_valid_and_unique() {
        let list = presets();
        assert!(list.len() >= 18);
        let mut ids: Vec<&str> = list.iter().map(|x| x.id.as_str()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), list.len(), "preset ids must be unique");
        for p in &list {
            assert!(!p.category.is_empty());
            assert!(p.website_url.is_empty() || p.website_url.starts_with("https://"), "{} website_url misaligned: {}", p.id, p.website_url);
            assert!(!p.claude_model.starts_with("http"), "{} claude_model looks like url: {}", p.id, p.claude_model);
            assert!(!p.codex_model.starts_with("http"), "{} codex_model looks like url: {}", p.id, p.codex_model);
            assert!(!p.gemini_model.starts_with("http"), "{} gemini_model looks like url: {}", p.id, p.gemini_model);
            assert!(!p.api_key_url.starts_with("sk-") && !p.key_placeholder.starts_with("https://"), "{} key fields misaligned", p.id);
            assert!(matches!(p.wire_api.as_str(), "responses" | "chat"));
            if p.id.starts_with("custom-") {
                continue;
            }
            assert!(p.base_openai.starts_with("https://"), "{} missing https base_openai", p.id);
            if !p.base_anthropic.is_empty() {
                assert!(p.base_anthropic.starts_with("https://"));
            }
        }
    }
}
