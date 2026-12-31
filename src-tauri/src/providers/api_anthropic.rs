use super::{connection_error, refusal};
use crate::models::{ModelPlan, ProviderProfile, ScreenContext};
use crate::providers::prompt::parse_model_plan;
use reqwest::Client;
use serde_json::{json, Value};
use std::time::Duration;

pub async fn call_anthropic_api(
    client: &Client,
    profile: &ProviderProfile,
    api_key: &str,
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
    context: &ScreenContext,
) -> Result<ModelPlan, String> {
    let url = profile
        .base_url
        .as_deref()
        .unwrap_or("https://api.anthropic.com/v1/messages");

    let mut content: Vec<Value> = Vec::new();
    if let (Some(b64), Some(mime)) = (&context.screenshot_base64, &context.screenshot_mime) {
        content.push(json!({
            "type": "image",
            "source": {
                "type": "base64",
                "media_type": mime,
                "data": b64
            }
        }));
    }
    content.push(json!({
        "type": "text",
        "text": user_prompt
    }));

    let payload = json!({
        "model": model,
        "max_tokens": 1200,
        "temperature": 0.15,
        "system": system_prompt,
        "messages": [{
            "role": "user",
            "content": content
        }]
    });

    let resp = client
        .post(url)
        .timeout(Duration::from_secs(45))
        .header("x-api-key", api_key)
        .header("anthropic-version", "2023-06-01")
        .json(&payload)
        .send()
        .await
        .map_err(|e| connection_error("Claude", &e))?;

    let status = resp.status();
    let body = resp.json::<Value>().await;
    if !status.is_success() {
        let body = body.unwrap_or_default();
        return Err(refusal("Claude", status.as_u16(), body["error"]["message"].as_str()));
    }
    let body = body.map_err(|e| connection_error("Claude", &e))?;

    let text = body["content"]
        .as_array()
        .and_then(|arr| arr.iter().find_map(|block| block["text"].as_str()))
        .ok_or_else(|| "Claude não respondeu com texto. Tente de novo.".to_string())?;

    parse_model_plan(text)
}
