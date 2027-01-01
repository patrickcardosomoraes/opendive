pub mod api_anthropic;
pub mod api_gemini;
pub mod api_openai;
pub mod claude_session;
pub mod catalog;
pub mod cli_bridges;
pub mod jev;
pub mod programs;
pub mod prompt;

use crate::config::ConfigStore;
use crate::models::{
    AppConfig, AuthMethod, ModelPlan, ProviderKind, ProviderProfile, ScreenContext, Turn,
};
use claude_session::{ClaudePool, ClaudeSession};
use async_trait::async_trait;
use reqwest::Client;
use std::collections::HashMap;
use tokio::sync::{mpsc::UnboundedSender, Mutex};

/// What the person reads when the AI can't be reached. The technical reason goes to the log only.
pub(crate) fn connection_error(name: &str, err: &reqwest::Error) -> String {
    eprintln!("[opendive] {name}: {err}");
    if err.is_timeout() {
        format!("{name} demorou demais para responder. Tente de novo.")
    } else if err.is_connect() {
        format!("Não consegui falar com {name}. Confira a internet ou, se for uma IA local, se ela está aberta.")
    } else {
        format!("{name} respondeu de um jeito que não entendi. Tente de novo.")
    }
}

const MODEL_REFUSED: &str = "não encontrou o modelo escolhido";

/// The recommended models are not in every plan. When the account does not have one, the next best
/// takes its place, only while the app is open. A model outside this list is never replaced.
fn second_choice(model: &str) -> Option<&'static str> {
    match model {
        "gpt-6.2-sol" => Some("gpt-6.1-terra"),
        "gpt-6.1-terra" => Some("gpt-6-luna"),
        "opus" => Some("sonnet"),
        "claude-opus-5-6" => Some("claude-sonnet-5-6"),
        _ => None,
    }
}

/// Models that an AI refused since the app opened, by provider.
static REFUSED: std::sync::Mutex<Vec<(String, String)>> = std::sync::Mutex::new(Vec::new());

fn is_refused(profile: &ProviderProfile, model: &str) -> bool {
    REFUSED.lock().unwrap().iter().any(|(p, m)| *p == profile.id && m == model)
}

/// Says in plain words what an HTTP refusal means and keeps the service's own reason.
pub(crate) fn refusal(name: &str, status: u16, reason: Option<&str>) -> String {
    let what = match status {
        401 | 403 => format!("{name} não aceitou a chave de API. Confira em Ajustes, IA."),
        402 | 429 => format!("A cota de {name} acabou ou está no limite. Espere um pouco ou escolha outra IA em Ajustes."),
        404 => format!("{name} {MODEL_REFUSED}. Troque o modelo em Ajustes, IA."),
        500..=599 => format!("{name} está com problemas agora. Tente de novo em alguns minutos."),
        _ => format!("{name} recusou o pedido."),
    };
    with_detail(&what, reason)
}

/// The screen folds what comes after "Detalhe:".
pub(crate) fn with_detail(what: &str, detail: Option<&str>) -> String {
    match detail.map(str::trim).filter(|d| !d.is_empty()) {
        Some(d) => format!("{what} Detalhe: {}", d.chars().take(600).collect::<String>()),
        None => what.to_string(),
    }
}

/// The installed programs only write a sentence when the account cannot use a model.
pub(crate) fn is_model_refusal(detail: &str) -> bool {
    detail.lines().map(str::to_lowercase).any(|line| {
        line.contains("model")
            && ["not supported", "not found", "not exist", "not have access", "not available", "invalid model"]
                .iter()
                .any(|reason| line.contains(reason))
    })
}

/// What Jev needs to pick the next button, and where it says why it did not.
pub struct Choosing<'a> {
    pub done: Vec<String>,
    pub why_not: &'a std::sync::Mutex<Option<String>>,
}

/// Everything the model needs for one answer.
pub struct PlanRequest<'a> {
    pub goal: &'a str,
    pub step: u32,
    pub history: &'a [String],
    pub conversation: &'a [Turn],
    pub context: &'a ScreenContext,
    /// The fast model already failed in this task.
    pub needs_main_model: bool,
    /// What was done so far, when this step may be just the choice of the next button.
    pub choosing: Option<Choosing<'a>>,
}

#[async_trait]
pub trait ModelPlanner: Send + Sync {
    /// Sends the growing sentence to `on_say` when the provider can stream.
    async fn plan_next_action(
        &self,
        config: &AppConfig,
        request: PlanRequest<'_>,
        on_say: UnboundedSender<String>,
    ) -> Result<(ModelPlan, String), String>;
}

/// One per task: the open Claude process carries what was already said in it.
pub struct MultiLlmRouter {
    client: Client,
    config_store: ConfigStore,
    claude: ClaudePool,
    sessions: Mutex<HashMap<String, ClaudeSession>>,
    jev: std::sync::Arc<jev::Jev>,
}

fn pick_model<'a>(config: &AppConfig, profile: &'a ProviderProfile, needs_main_model: bool) -> &'a str {
    // Pointing at the right place asks for the better eyes of the main model.
    let fast = !needs_main_model
        && config.mode != crate::models::AgentMode::Guide;
    match profile.fast_model.as_deref() {
        Some(model) if fast => model,
        _ => &profile.model,
    }
}

/// Opens the chosen AI ahead of time, while the person is still typing.
pub async fn prepare(pool: &ClaudePool, config: &AppConfig) {
    let profile = config
        .providers
        .iter()
        .find(|p| p.id == config.active_provider_id);
    let Some(profile) = profile else { return };
    if profile.kind == ProviderKind::CodexCli {
        // Finding the newest copy and what it can do takes a moment the first time.
        if let Ok(bin) = programs::usable(profile.cli_binary.as_deref().unwrap_or("codex")).await {
            programs::unneeded_tools(&bin).await;
        }
    }
    if profile.kind != ProviderKind::ClaudeCodeCli {
        return;
    }
    if let Ok(bin) = programs::usable(profile.cli_binary.as_deref().unwrap_or("claude")).await {
        let system = prompt::build_system_prompt(config.mode, config.safety.prefer_hybrid_tools);
        pool.prepare(&bin, pick_model(config, profile, false), &system);
    }
}

impl MultiLlmRouter {
    pub fn new(config_store: ConfigStore, claude: ClaudePool, jev: std::sync::Arc<jev::Jev>) -> Self {
        Self {
            client: Client::new(),
            config_store,
            claude,
            sessions: Mutex::new(HashMap::new()),
            jev,
        }
    }

    async fn ask_claude(
        &self,
        profile: &ProviderProfile,
        model: &str,
        system_prompt: &str,
        user_prompt: &str,
        context: &ScreenContext,
        on_say: &UnboundedSender<String>,
    ) -> Result<ModelPlan, String> {
        let bin = programs::usable(profile.cli_binary.as_deref().unwrap_or("claude")).await?;
        // Out of the map while it works: an interrupted answer must not be read by the next question.
        let open = self.sessions.lock().await.remove(model);
        let mut session = match open {
            Some(session) => session,
            None => self.claude.take(&bin, model, system_prompt)?,
        };
        let picture = context
            .screenshot_mime
            .as_deref()
            .zip(context.screenshot_base64.as_deref());
        let answer = session.ask(user_prompt, picture, on_say).await?;
        self.sessions.lock().await.insert(model.to_string(), session);
        prompt::parse_model_plan(&answer)
    }

    async fn invoke_profile(
        &self,
        config: &AppConfig,
        profile: &ProviderProfile,
        request: &PlanRequest<'_>,
        on_say: &UnboundedSender<String>,
    ) -> Result<ModelPlan, String> {
        let mut model = pick_model(config, profile, request.needs_main_model);
        loop {
            let next = second_choice(model);
            if let Some(next) = next.filter(|_| is_refused(profile, model)) {
                model = next;
                continue;
            }
            match self.ask_model(config, profile, model, request, on_say).await {
                Err(err) if err.contains(MODEL_REFUSED) && next.is_some() => {
                    REFUSED.lock().unwrap().push((profile.id.clone(), model.to_string()));
                }
                other => return other,
            }
        }
    }

    async fn ask_model(
        &self,
        config: &AppConfig,
        profile: &ProviderProfile,
        model: &str,
        request: &PlanRequest<'_>,
        on_say: &UnboundedSender<String>,
    ) -> Result<ModelPlan, String> {
        let context = request.context;
        let system_prompt = prompt::build_system_prompt(config.mode, config.safety.prefer_hybrid_tools);
        let user_prompt = prompt::build_user_prompt(
            request.goal,
            request.step,
            request.history,
            request.conversation,
            context,
        );

        let plan = match profile.auth_method {
            AuthMethod::SubscriptionCli if profile.kind == ProviderKind::ClaudeCodeCli => {
                self.ask_claude(profile, model, &system_prompt, &user_prompt, context, on_say)
                    .await
            }
            AuthMethod::SubscriptionCli => {
                cli_bridges::call_subscription_cli(
                    profile,
                    model,
                    &system_prompt,
                    &user_prompt,
                    context,
                )
                .await
            }
            AuthMethod::LocalServer => {
                api_openai::call_openai_compatible(
                    &self.client,
                    profile,
                    None,
                    model,
                    &system_prompt,
                    &user_prompt,
                    context,
                )
                .await
            }
            AuthMethod::ApiKey => {
                let api_key = self
                    .config_store
                    .get_api_key(&profile.id)
                    .ok_or_else(|| {
                        format!(
                            "Falta a chave de API de {}. Adicione em Ajustes, IA.",
                            profile.name
                        )
                    })?;

                match profile.kind {
                    ProviderKind::GeminiApi => {
                        api_gemini::call_gemini_api(
                            &self.client,
                            profile,
                            &api_key,
                            model,
                            &system_prompt,
                            &user_prompt,
                            context,
                        )
                        .await
                    }
                    ProviderKind::AnthropicApi => {
                        api_anthropic::call_anthropic_api(
                            &self.client,
                            profile,
                            &api_key,
                            model,
                            &system_prompt,
                            &user_prompt,
                            context,
                        )
                        .await
                    }
                    ProviderKind::OpenAiApi | ProviderKind::OpenRouterApi => {
                        api_openai::call_openai_compatible(
                            &self.client,
                            profile,
                            Some(&api_key),
                            model,
                            &system_prompt,
                            &user_prompt,
                            context,
                        )
                        .await
                    }
                    _ => Err("Tipo de provedor API inválido.".to_string()),
                }
            }
        }?;
        Ok(prompt::to_screen(plan, context))
    }
}

#[async_trait]
impl ModelPlanner for MultiLlmRouter {
    async fn plan_next_action(
        &self,
        config: &AppConfig,
        request: PlanRequest<'_>,
        on_say: UnboundedSender<String>,
    ) -> Result<(ModelPlan, String), String> {
        let find = |id: &str| config.providers.iter().find(|p| p.id == id);
        let primary = find(&config.active_provider_id)
            .ok_or_else(|| "Escolha uma IA em Ajustes, IA.".to_string())?;

        if let Some(choosing) = request.choosing.as_ref().filter(|_| config.jev.enabled) {
            let picked = match self.config_store.get_api_key(jev::KEY) {
                Some(key) => self.jev.choose(&key, request.goal, &choosing.done, request.context).await,
                None => Err("a chave não está nas Chaves do macOS".to_string()),
            };
            match picked {
                Ok(plan) => return Ok((plan, jev::NAME.to_string())),
                Err(why) => *choosing.why_not.lock().unwrap() = Some(why),
            }
        }

        let first_error = match self.invoke_profile(config, primary, &request, &on_say).await {
            Ok(plan) => return Ok((plan, primary.name.clone())),
            Err(err) => err,
        };
        let backup = config
            .fallback_provider_id
            .as_deref()
            .filter(|id| *id != primary.id)
            .and_then(find);
        if let Some(backup) = backup {
            if let Ok(plan) = self.invoke_profile(config, backup, &request, &on_say).await {
                return Ok((plan, format!("{} (reserva)", backup.name)));
            }
        }
        Err(first_error)
    }
}

#[cfg(test)]
mod tests {
    use super::{is_model_refusal, refusal, second_choice, MODEL_REFUSED};

    #[test]
    fn only_recommended_models_have_a_second_choice() {
        assert!(refusal("ChatGPT", 404, None).contains(MODEL_REFUSED));
        assert_eq!(second_choice("gpt-6.2-sol"), Some("gpt-6.1-terra"));
        assert_eq!(second_choice("gpt-6.3-astra"), None);
    }

    #[test]
    fn knows_a_refused_model_from_a_missing_login() {
        assert!(is_model_refusal("ERROR: The 'gpt-5.4' model is not supported when using Codex with a ChatGPT account."));
        assert!(is_model_refusal("There's an issue with the selected model (x). It may not exist or you may not have access to it."));
        assert!(!is_model_refusal("model: gpt-6-luna\nERROR: 401 Unauthorized"));
    }

    #[test]
    fn refusals_say_what_to_do_and_keep_the_reason() {
        let bad_key = refusal("OpenAI", 401, Some("Incorrect API key"));
        assert!(bad_key.contains("chave de API"));
        assert!(bad_key.contains("Incorrect API key"));
        assert!(refusal("Claude", 429, None).contains("cota"));
        assert!(refusal("Gemini", 503, None).contains("alguns minutos"));
    }
}
