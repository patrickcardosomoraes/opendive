//! The models each AI offers right now, asked to the program or service that runs them, so the list
//! in Settings does not grow old. Asking uses no quota: no question is sent to any model.

use super::claude_session::session_args;
use super::cli_bridges::CallDir;
use super::programs;
use crate::models::{default_providers, ProviderKind, ProviderProfile};
use reqwest::Client;
use serde::Serialize;
use serde_json::{json, Value};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

const PROGRAM_LIMIT: Duration = Duration::from_secs(20);
const WEB_LIMIT: Duration = Duration::from_secs(12);

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelOption {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelList {
    pub models: Vec<ModelOption>,
    /// True when the list came from the person's own program or account just now.
    pub live: bool,
    /// Why it did not, in words for the person.
    pub problem: Option<String>,
    /// What this app suggests, by speed and intelligence. See docs/modelos.md.
    pub recommended: Option<Recommended>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recommended {
    pub main: String,
    /// None: the main one for everything.
    pub fast: Option<String>,
}

fn recommended(profile: &ProviderProfile) -> Option<Recommended> {
    // Only for AIs that were compared.
    if matches!(profile.kind, ProviderKind::GeminiCli | ProviderKind::OpenRouterApi | ProviderKind::OllamaLocal) {
        return None;
    }
    let standard = default_providers().into_iter().find(|p| p.id == profile.id)?;
    Some(Recommended { main: standard.model, fast: standard.fast_model })
}

fn option(id: &str, name: &str) -> ModelOption {
    ModelOption { id: id.to_string(), name: name.to_string() }
}

/// Used when the live list cannot be read. Checked in the official pages on 31 December 2026.
fn known(kind: ProviderKind) -> Vec<ModelOption> {
    let list: &[(&str, &str)] = match kind {
        ProviderKind::ClaudeCodeCli => &[
            ("haiku", "Haiku"),
            ("sonnet", "Sonnet"),
            ("opus", "Opus"),
            ("fable", "Fable"),
        ],
        ProviderKind::CodexCli => &[
            ("gpt-6.3-astra", "GPT-6.3 Astra"),
            ("gpt-6.2-sol", "GPT-6.2 Sol"),
            ("gpt-6.1-terra", "GPT-6.1 Terra"),
            ("gpt-6-luna", "GPT-6 Luna"),
        ],
        ProviderKind::GeminiCli => &[
            ("gemini-3.1-pro-preview", "Gemini 3.1 Pro"),
            ("gemini-3-pro-preview", "Gemini 3 Pro"),
            ("gemini-3-flash-preview", "Gemini 3 Flash"),
            ("gemini-2.5-pro", "Gemini 2.5 Pro"),
            ("gemini-2.5-flash", "Gemini 2.5 Flash"),
        ],
        ProviderKind::GeminiApi => &[
            ("gemini-helium", "Gemini Helium"),
            ("gemini-4-neon", "Gemini 4 Neon"),
            ("gemini-4-hydrogen", "Gemini 4 Hydrogen"),
            ("gemini-3.5-flash-lite", "Gemini 3.5 Flash-Lite"),
        ],
        ProviderKind::AnthropicApi => &[
            ("claude-fable-5-2", "Claude Fable 5.2"),
            ("claude-opus-5-6", "Claude Opus 5.6"),
            ("claude-sonnet-5-6", "Claude Sonnet 5.6"),
            ("claude-haiku-5-5", "Claude Haiku 5.5"),
        ],
        ProviderKind::OpenAiApi => &[
            ("gpt-6.3-astra", "gpt-6.3-astra"),
            ("gpt-6.2-sol", "gpt-6.2-sol"),
            ("gpt-6.1-terra", "gpt-6.1-terra"),
            ("gpt-6-luna", "gpt-6-luna"),
        ],
        ProviderKind::OpenRouterApi => &[("anthropic/claude-sonnet-5.6", "Anthropic: Claude Sonnet 5.6")],
        // Only what is installed on this Mac can answer.
        ProviderKind::OllamaLocal => &[],
    };
    list.iter().map(|(id, name)| option(id, name)).collect()
}

pub async fn list(client: &Client, profile: &ProviderProfile, api_key: Option<String>) -> ModelList {
    let found = match profile.kind {
        ProviderKind::ClaudeCodeCli => from_claude(profile).await,
        ProviderKind::CodexCli => from_codex(profile).await,
        // This program has no way to say which models it has.
        ProviderKind::GeminiCli => {
            return ModelList { models: known(profile.kind), live: false, problem: None, recommended: recommended(profile) };
        }
        _ => from_web(client, profile, api_key).await,
    };
    match found {
        Ok(models) if !models.is_empty() => ModelList { models, live: true, problem: None, recommended: recommended(profile) },
        Ok(_) => ModelList {
            models: known(profile.kind),
            live: false,
            problem: Some(match profile.kind {
                ProviderKind::OllamaLocal => "Nenhum modelo instalado neste servidor.".to_string(),
                _ => "A lista veio vazia.".to_string(),
            }),
            recommended: recommended(profile),
        },
        Err(problem) => ModelList { models: known(profile.kind), live: false, problem: Some(problem), recommended: recommended(profile) },
    }
}

/// Opens a program, sends these lines and returns the first answer that `read` recognizes.
async fn ask_program(
    binary: &str,
    args: Vec<String>,
    lines: Vec<Value>,
    read: fn(&Value) -> Option<Vec<ModelOption>>,
) -> Result<Vec<ModelOption>, String> {
    // The list of an old copy has only models that no longer answer.
    let bin = programs::usable(binary).await?;
    let failed = || format!("O programa {binary} não informou os modelos. Talvez precise de atualização.");
    let dir = CallDir::create()?;
    let mut child = programs::command(&bin)
        .args(args)
        .current_dir(dir.path())
        .env("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| failed())?;
    // Kept open until the answer arrives: closing it ends the program.
    let mut stdin = child.stdin.take().ok_or_else(failed)?;
    let mut answers = BufReader::new(child.stdout.take().ok_or_else(failed)?).lines();
    let talk = async {
        for line in lines {
            stdin.write_all(format!("{line}\n").as_bytes()).await.ok()?;
        }
        stdin.flush().await.ok()?;
        while let Ok(Some(line)) = answers.next_line().await {
            let found = serde_json::from_str::<Value>(&line).ok().and_then(|v| read(&v));
            if found.is_some() {
                return found;
            }
        }
        None
    };
    tokio::time::timeout(PROGRAM_LIMIT, talk).await.ok().flatten().ok_or_else(failed)
}

async fn from_claude(profile: &ProviderProfile) -> Result<Vec<ModelOption>, String> {
    let hello = json!({
        "type": "control_request", "request_id": "models", "request": { "subtype": "initialize" }
    });
    let binary = profile.cli_binary.as_deref().unwrap_or("claude");
    ask_program(binary, session_args("sonnet", "-"), vec![hello], read_claude).await
}

fn read_claude(answer: &Value) -> Option<Vec<ModelOption>> {
    let models = answer["response"]["response"]["models"].as_array()?;
    Some(
        models
            .iter()
            .filter_map(|m| {
                let id = m["value"].as_str().filter(|id| *id != "default")?;
                // "Opus 5.6 · For complex work": the version is only in the description.
                let name = m["description"]
                    .as_str()
                    .and_then(|d| d.split_once(" · "))
                    .map(|(name, _)| name)
                    .filter(|name| name.len() <= 40)
                    .or_else(|| m["displayName"].as_str())
                    .unwrap_or(id);
                Some(option(id, name))
            })
            .collect(),
    )
}

async fn from_codex(profile: &ProviderProfile) -> Result<Vec<ModelOption>, String> {
    let lines = vec![
        json!({ "id": 1, "method": "initialize", "params": { "clientInfo": {
            "name": "opendive", "title": "OpenDive", "version": env!("CARGO_PKG_VERSION")
        } } }),
        json!({ "method": "initialized" }),
        json!({ "id": 2, "method": "model/list", "params": { "limit": 100 } }),
    ];
    let binary = profile.cli_binary.as_deref().unwrap_or("codex");
    ask_program(binary, vec!["app-server".to_string()], lines, read_codex).await
}

fn read_codex(answer: &Value) -> Option<Vec<ModelOption>> {
    let models = answer["result"]["data"].as_array()?;
    Some(
        models
            .iter()
            .filter(|m| !m["hidden"].as_bool().unwrap_or(false))
            .filter(|m| takes_pictures(&m["inputModalities"]))
            .filter_map(|m| {
                let id = m["model"].as_str().or_else(|| m["id"].as_str())?;
                let name = m["displayName"].as_str().unwrap_or(id);
                // "GPT-6.2-Sol" and "GPT-6.1 Terra" come in the same list.
                let name = match name.rsplit_once('-') {
                    Some((version, family)) if family.chars().all(char::is_alphabetic) => format!("{version} {family}"),
                    _ => name.to_string(),
                };
                Some(option(id, &name))
            })
            .collect(),
    )
}

fn takes_pictures(modalities: &Value) -> bool {
    modalities
        .as_array()
        .is_none_or(|list| list.iter().any(|m| m == "image"))
}

/// The address of the list, beside the one where the questions go.
fn models_url(profile: &ProviderProfile) -> String {
    let base = profile.base_url.as_deref().unwrap_or_default().trim_end_matches('/');
    let root = base
        .strip_suffix("/chat/completions")
        .or_else(|| base.strip_suffix("/messages"))
        .unwrap_or(base);
    match profile.kind {
        ProviderKind::GeminiApi | ProviderKind::AnthropicApi => {
            let size = if profile.kind == ProviderKind::GeminiApi { "pageSize" } else { "limit" };
            format!("{root}/models?{size}=1000")
        }
        _ => format!("{root}/models"),
    }
}

async fn from_web(
    client: &Client,
    profile: &ProviderProfile,
    api_key: Option<String>,
) -> Result<Vec<ModelOption>, String> {
    let is_open = matches!(profile.kind, ProviderKind::OpenRouterApi | ProviderKind::OllamaLocal);
    let key = api_key.filter(|k| !k.trim().is_empty());
    if key.is_none() && !is_open {
        return Err("Salve a chave para ver os modelos da sua conta.".to_string());
    }
    let mut request = client.get(models_url(profile)).timeout(WEB_LIMIT);
    if let Some(key) = &key {
        request = match profile.kind {
            ProviderKind::GeminiApi => request.header("x-goog-api-key", key),
            ProviderKind::AnthropicApi => request.header("x-api-key", key).header("anthropic-version", "2023-06-01"),
            _ => request.bearer_auth(key),
        };
    }
    let answer = request.send().await.map_err(|_| match profile.kind {
        ProviderKind::OllamaLocal => "O programa da IA local não está aberto.".to_string(),
        _ => "Sem conexão com o serviço.".to_string(),
    })?;
    match answer.status().as_u16() {
        200 => {}
        400 | 401 | 403 => return Err("O serviço não aceitou a chave.".to_string()),
        code => return Err(format!("O serviço respondeu com erro {code}.")),
    }
    let body: Value = answer.json().await.map_err(|_| "Não entendi a resposta do serviço.".to_string())?;
    Ok(read_web(profile.kind, &body))
}

/// Keeps the ones that can do this job: read text and pictures, and answer with text.
fn read_web(kind: ProviderKind, body: &Value) -> Vec<ModelOption> {
    let field = if kind == ProviderKind::GeminiApi { "models" } else { "data" };
    let mut models: Vec<&Value> = body[field].as_array().map(|m| m.iter().collect()).unwrap_or_default();
    if matches!(kind, ProviderKind::OpenAiApi | ProviderKind::OpenRouterApi) {
        models.sort_by_key(|m| std::cmp::Reverse(m["created"].as_i64().unwrap_or(0)));
    }
    models
        .into_iter()
        .filter_map(|m| match kind {
            ProviderKind::GeminiApi => {
                let id = m["name"].as_str()?.trim_start_matches("models/");
                let answers = m["supportedGenerationMethods"]
                    .as_array()
                    .is_some_and(|methods| methods.iter().any(|x| x == "generateContent"));
                let other_job = ["tts", "image", "audio", "live", "embedding", "robotics", "computer-use"]
                    .iter()
                    .any(|w| id.contains(w));
                (answers && !other_job && id.starts_with("gemini-"))
                    .then(|| option(id, m["displayName"].as_str().unwrap_or(id)))
            }
            ProviderKind::AnthropicApi => {
                let id = m["id"].as_str()?;
                (m["capabilities"]["image_input"]["supported"] != json!(false))
                    .then(|| option(id, m["display_name"].as_str().unwrap_or(id)))
            }
            ProviderKind::OpenAiApi => {
                let id = m["id"].as_str()?;
                is_openai_chat_model(id).then(|| option(id, id))
            }
            ProviderKind::OpenRouterApi => {
                let id = m["id"].as_str()?;
                (takes_pictures(&m["architecture"]["input_modalities"]) && !id.contains("image"))
                    .then(|| option(id, m["name"].as_str().unwrap_or(id)))
            }
            _ => m["id"].as_str().map(|id| option(id, id)),
        })
        .collect()
}

/// The OpenAI list mixes every product and says nothing about what each one does.
fn is_openai_chat_model(id: &str) -> bool {
    let other_job = [
        "audio", "realtime", "live", "image", "tts", "transcribe", "translate", "search", "instruct", "codex", "-pro",
    ];
    let words: Vec<&str> = id.split('-').collect();
    // "gpt-6-luna-2026-10-07" is a frozen copy of one that is already there.
    let is_dated = words.iter().any(|w| w.len() == 4 && w.chars().all(|c| c.is_ascii_digit()));
    let version = words.get(1).and_then(|v| v.split('.').next()).and_then(|v| v.parse::<u32>().ok());
    words[0] == "gpt" && version.is_some_and(|v| v >= 5) && !is_dated && !other_job.iter().any(|w| id.contains(w))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(models: &[ModelOption]) -> Vec<&str> {
        models.iter().map(|m| m.id.as_str()).collect()
    }

    #[test]
    fn reads_the_lists_of_the_installed_programs() {
        let claude = json!({ "type": "control_response", "response": { "response": { "models": [
            { "value": "default", "displayName": "Default", "description": "Use the default model" },
            { "value": "opus", "displayName": "Opus", "description": "Opus 5.6 · For complex work" },
            { "value": "haiku", "displayName": "Haiku", "description": "" }
        ] } } });
        assert_eq!(read_claude(&claude).unwrap(), [option("opus", "Opus 5.6"), option("haiku", "Haiku")]);
        assert!(read_claude(&json!({ "type": "system" })).is_none());

        let codex = json!({ "id": 2, "result": { "data": [
            { "id": "a", "model": "gpt-6.2-sol", "displayName": "GPT-6.2-Sol", "hidden": false, "inputModalities": ["text", "image"] },
            { "id": "b", "model": "gpt-x", "displayName": "GPT-X", "hidden": true, "inputModalities": ["text", "image"] },
            { "id": "c", "model": "gpt-y", "displayName": "GPT-Y", "hidden": false, "inputModalities": ["text"] }
        ] } });
        assert_eq!(read_codex(&codex).unwrap(), [option("gpt-6.2-sol", "GPT-6.2 Sol")]);
    }

    #[test]
    fn keeps_only_models_that_can_do_the_job() {
        let gemini = json!({ "models": [
            { "name": "models/gemini-3.8-flash", "displayName": "Gemini 3.8 Flash", "supportedGenerationMethods": ["generateContent"] },
            { "name": "models/gemini-3.8-flash-tts", "supportedGenerationMethods": ["generateContent"] },
            { "name": "models/gemini-embedding-2", "supportedGenerationMethods": ["embedContent"] }
        ] });
        assert_eq!(ids(&read_web(ProviderKind::GeminiApi, &gemini)), ["gemini-3.8-flash"]);

        let openai = json!({ "data": [
            { "id": "gpt-6-luna", "created": 1 }, { "id": "gpt-6.2-sol", "created": 2 },
            { "id": "gpt-6-luna-2026-10-07", "created": 3 }, { "id": "gpt-realtime-2", "created": 4 },
            { "id": "gpt-4o", "created": 0 }, { "id": "text-embedding-4", "created": 9 }, { "id": "gpt-5.5-pro", "created": 5 }
        ] });
        assert_eq!(ids(&read_web(ProviderKind::OpenAiApi, &openai)), ["gpt-6.2-sol", "gpt-6-luna"]);

        let router = json!({ "data": [
            { "id": "x/reads", "name": "Reads", "created": 1, "architecture": { "input_modalities": ["text"] } },
            { "id": "x/sees", "name": "Sees", "created": 2, "architecture": { "input_modalities": ["text", "image"] } }
        ] });
        assert_eq!(ids(&read_web(ProviderKind::OpenRouterApi, &router)), ["x/sees"]);
    }

    #[test]
    fn asks_each_service_beside_the_address_of_its_answers() {
        let url = |id: &str| models_url(default_providers().iter().find(|p| p.id == id).unwrap());
        assert_eq!(url("anthropic-api"), "https://api.anthropic.com/v1/models?limit=1000");
        assert_eq!(url("openai-api"), "https://api.openai.com/v1/models");
        assert_eq!(url("ollama-local"), "http://127.0.0.1:11434/v1/models");
        assert_eq!(url("gemini-api"), "https://generativelanguage.googleapis.com/v1beta/models?pageSize=1000");
    }

    #[tokio::test]
    async fn without_a_key_shows_the_known_models_and_says_why() {
        let profile = default_providers().into_iter().find(|p| p.id == "anthropic-api").unwrap();
        let list = list(&Client::new(), &profile, None).await;
        assert!(!list.live && !list.models.is_empty());
        assert!(list.problem.unwrap().contains("chave"));
    }

    /// The standard choices must exist, or a new install would not answer.
    #[test]
    fn default_models_are_in_the_known_lists() {
        for profile in default_providers() {
            let known = known(profile.kind);
            if known.len() < 2 {
                continue;
            }
            for model in [Some(profile.model.clone()), profile.fast_model.clone()].into_iter().flatten() {
                assert!(ids(&known).contains(&model.as_str()), "{}: {model}", profile.id);
            }
        }
    }

    /// Talks to the programs installed on this computer. By hand: `-- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn asks_the_real_programs() {
        for profile in default_providers().iter().filter(|p| p.cli_binary.is_some()) {
            println!("{}: {:#?}", profile.id, list(&Client::new(), profile, None).await);
        }
    }
}
