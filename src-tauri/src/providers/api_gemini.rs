use super::{connection_error, refusal};
use crate::models::{ModelPlan, ProviderProfile, ScreenContext};
use crate::providers::prompt::parse_model_plan;
use reqwest::Client;
use serde_json::{json, Value};
use std::time::Duration;

pub async fn call_gemini_api(
    client: &Client,
    profile: &ProviderProfile,
    api_key: &str,
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
    context: &ScreenContext,
) -> Result<ModelPlan, String> {
    let base = profile
        .base_url
        .as_deref()
        .unwrap_or("https://generativelanguage.googleapis.com/v1beta")
        .trim_end_matches('/');

    let url = format!("{base}/models/{model}:generateContent");

    let mut parts: Vec<Value> = vec![json!({ "text": user_prompt })];
    if let (Some(b64), Some(mime)) = (&context.screenshot_base64, &context.screenshot_mime) {
        parts.push(json!({
            "inline_data": {
                "mime_type": mime,
                "data": b64
            }
        }));
    }

    let mut payload = json!({
        "system_instruction": {
            "parts": [{ "text": system_prompt }]
        },
        "contents": [{
            "role": "user",
            "parts": parts
        }],
        "generationConfig": {
            "responseMimeType": "application/json"
        }
    });

    // Choosing the next click needs no long reflection. Version 2 has another setting for it.
    if !model.starts_with("gemini-2") {
        payload["generationConfig"]["thinkingConfig"] = json!({ "thinkingLevel": "low" });
    }

    let resp = client
        .post(&url)
        .timeout(Duration::from_secs(45))
        // In the URL, the key would show up in network error messages and in the history.
        .header("x-goog-api-key", api_key)
        .json(&payload)
        .send()
        .await
        .map_err(|e| connection_error("Gemini", &e))?;

    let status = resp.status();
    let body = resp.json::<Value>().await;
    if !status.is_success() {
        let body = body.unwrap_or_default();
        return Err(refusal("Gemini", status.as_u16(), body["error"]["message"].as_str()));
    }
    let body = body.map_err(|e| connection_error("Gemini", &e))?;

    let text = body["candidates"][0]["content"]["parts"][0]["text"]
        .as_str()
        .ok_or_else(|| "Gemini não respondeu com texto. Tente de novo.".to_string())?;

    parse_model_plan(text)
}
