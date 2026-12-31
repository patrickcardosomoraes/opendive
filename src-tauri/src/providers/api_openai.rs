use crate::models::{AuthMethod, ModelPlan, ProviderKind, ProviderProfile, ScreenContext};
use crate::providers::prompt::parse_model_plan;
use reqwest::Client;
use serde_json::{json, Value};
use std::time::Duration;

/// Unified OpenAI-compatible client supporting OpenAI API, OpenRouter, Ollama, LM Studio, and MLX servers.
pub async fn call_openai_compatible(
    client: &Client,
    profile: &ProviderProfile,
    api_key: Option<&str>,
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
    context: &ScreenContext,
) -> Result<ModelPlan, String> {
    let default_url = match profile.kind {
        ProviderKind::OpenRouterApi => "https://openrouter.ai/api/v1/chat/completions",
        ProviderKind::OllamaLocal => "http://127.0.0.1:11434/v1/chat/completions",
        _ => "https://api.openai.com/v1/chat/completions",
    };
    let url = profile.base_url.as_deref().unwrap_or(default_url);

    let user_content: Value =
        if let (Some(b64), Some(mime)) = (&context.screenshot_base64, &context.screenshot_mime) {
            if profile.supports_vision {
                json!([
                    { "type": "text", "text": user_prompt },
                    {
                        "type": "image_url",
                        "image_url": {
                            "url": format!("data:{mime};base64,{b64}"),
                            "detail": "auto"
                        }
                    }
                ])
            } else {
                json!(user_prompt)
            }
        } else {
            json!(user_prompt)
        };

    let mut payload = json!({
        "model": model,
        "temperature": 0.15,
        "messages": [
            { "role": "system", "content": system_prompt },
            { "role": "user", "content": user_content }
        ]
    });

    if profile.auth_method != AuthMethod::LocalServer {
        payload["response_format"] = json!({ "type": "json_object" });
    }

    let mut req = client
        .post(url)
        .timeout(Duration::from_secs(60))
        .json(&payload);

    if let Some(key) = api_key.filter(|k| !k.trim().is_empty()) {
        req = req.bearer_auth(key);
    }

    if profile.kind == ProviderKind::OpenRouterApi {
        req = req
            .header("HTTP-Referer", "https://opendive.dev")
            .header("X-Title", "OpenDive Desktop Agent");
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("Erro de conexão com {}: {e}", profile.name))?;

    let status = resp.status();
    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("Erro ao decodificar resposta de {}: {e}", profile.name))?;

    if !status.is_success() {
        let msg = body["error"]["message"]
            .as_str()
            .or_else(|| body["error"].as_str())
            .unwrap_or("Erro na API compatível com OpenAI");
        return Err(format!("{} ({status}): {msg}", profile.name));
    }

    let text = body["choices"][0]["message"]["content"]
        .as_str()
        .ok_or_else(|| format!("{} não retornou texto na resposta.", profile.name))?;

    parse_model_plan(text)
}
