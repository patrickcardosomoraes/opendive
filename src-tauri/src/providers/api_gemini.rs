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

    let url = format!("{base}/models/{model}:generateContent?key={api_key}");

    let mut parts: Vec<Value> = vec![json!({ "text": user_prompt })];
    if let (Some(b64), Some(mime)) = (&context.screenshot_base64, &context.screenshot_mime) {
        parts.push(json!({
            "inline_data": {
                "mime_type": mime,
                "data": b64
            }
        }));
    }

    let payload = json!({
        "system_instruction": {
            "parts": [{ "text": system_prompt }]
        },
        "contents": [{
            "role": "user",
            "parts": parts
        }],
        "generationConfig": {
            "temperature": 0.15,
            "responseMimeType": "application/json"
        }
    });

    let resp = client
        .post(&url)
        .timeout(Duration::from_secs(45))
        .json(&payload)
        .send()
        .await
        .map_err(|e| format!("Erro de rede na API Gemini: {e}"))?;

    let status = resp.status();
    let body: Value = resp
        .json()
        .await
        .map_err(|e| format!("Erro ao decodificar resposta Gemini: {e}"))?;

    if !status.is_success() {
        let msg = body["error"]["message"]
            .as_str()
            .unwrap_or("Erro desconhecido da API Gemini");
        return Err(format!("Gemini API ({status}): {msg}"));
    }

    let text = body["candidates"][0]["content"]["parts"][0]["text"]
        .as_str()
        .ok_or_else(|| "Gemini não retornou conteúdo de texto.".to_string())?;

    parse_model_plan(text)
}
