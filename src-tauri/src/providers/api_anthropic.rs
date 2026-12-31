use super::{connection_error, refusal};
use crate::models::{ModelPlan, ProviderProfile, ScreenContext};
use crate::providers::prompt::parse_model_plan;
use reqwest::Client;
use serde_json::{json, Value};
use std::time::Duration;

/// From version 4.6 on. Older ones refuse the whole request.
fn accepts_effort(model: &str) -> bool {
    let mut version = model.split('-').filter_map(|part| part.parse::<u32>().ok()).filter(|n| *n < 100);
    let version = (version.next().unwrap_or(0), version.next().unwrap_or(0));
    version >= (4, 6)
}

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

    let mut payload = json!({
        "model": model,
        // The model thinks inside this limit too.
        "max_tokens": 8000,
        "system": system_prompt,
        "messages": [{
            "role": "user",
            "content": content
        }]
    });

    // Choosing the next click needs no long reflection.
    if accepts_effort(model) {
        payload["output_config"] = json!({ "effort": "low" });
    }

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

#[cfg(test)]
mod tests {
    use super::accepts_effort;

    #[test]
    fn asks_for_low_effort_only_where_it_exists() {
        for model in ["claude-haiku-5-5", "claude-sonnet-5", "claude-opus-4-8", "claude-sonnet-4-6"] {
            assert!(accepts_effort(model), "{model}");
        }
        for model in ["claude-haiku-4-5", "claude-sonnet-4-5-20250929", "outro"] {
            assert!(!accepts_effort(model), "{model}");
        }
    }
}
