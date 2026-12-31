pub mod api_anthropic;
pub mod api_gemini;
pub mod api_openai;
pub mod cli_bridges;
pub mod prompt;

use crate::config::ConfigStore;
use crate::models::{
    AgentMode, AppConfig, AuthMethod, ModelPlan, ProviderKind, ProviderProfile, ScreenContext,
};
use async_trait::async_trait;
use reqwest::Client;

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

/// Says in plain words what an HTTP refusal means and keeps the service's own reason.
pub(crate) fn refusal(name: &str, status: u16, reason: Option<&str>) -> String {
    let what = match status {
        401 | 403 => format!("{name} não aceitou a chave de API. Confira em Ajustes, IA."),
        402 | 429 => format!("A cota de {name} acabou ou está no limite. Espere um pouco ou escolha outra IA em Ajustes."),
        404 => format!("{name} não encontrou o modelo escolhido. Troque o modelo em Ajustes, IA."),
        500..=599 => format!("{name} está com problemas agora. Tente de novo em alguns minutos."),
        _ => format!("{name} recusou o pedido."),
    };
    match reason.map(str::trim).filter(|r| !r.is_empty()) {
        Some(r) => format!("{what} Detalhe: {}", r.chars().take(200).collect::<String>()),
        None => what,
    }
}

#[async_trait]
pub trait ModelPlanner: Send + Sync {
    async fn plan_next_action(
        &self,
        config: &AppConfig,
        goal: &str,
        step: u32,
        history: &[String],
        context: &ScreenContext,
    ) -> Result<(ModelPlan, String), String>;
}

pub struct MultiLlmRouter {
    client: Client,
    config_store: ConfigStore,
}

impl MultiLlmRouter {
    pub fn new(config_store: ConfigStore) -> Self {
        Self {
            client: Client::new(),
            config_store,
        }
    }

    async fn invoke_profile(
        &self,
        profile: &ProviderProfile,
        mode: AgentMode,
        prefer_hybrid: bool,
        use_fast_model: bool,
        goal: &str,
        step: u32,
        history: &[String],
        context: &ScreenContext,
    ) -> Result<ModelPlan, String> {
        let model = if use_fast_model {
            profile.fast_model.as_deref().unwrap_or(&profile.model)
        } else {
            &profile.model
        };

        let system_prompt = prompt::build_system_prompt(mode, prefer_hybrid);
        let user_prompt = prompt::build_user_prompt(goal, step, history, context, None);

        match profile.auth_method {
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
        }
    }
}

#[async_trait]
impl ModelPlanner for MultiLlmRouter {
    async fn plan_next_action(
        &self,
        config: &AppConfig,
        goal: &str,
        step: u32,
        history: &[String],
        context: &ScreenContext,
    ) -> Result<(ModelPlan, String), String> {
        let primary = config
            .providers
            .iter()
            .find(|p| p.id == config.active_provider_id)
            .ok_or_else(|| "Provedor ativo não encontrado.".to_string())?;

        // Smart routing: use fast model on straightforward continuation steps when enabled
        let use_fast = config.smart_routing_enabled && step > 1 && context.elements.len() <= 35;

        match self
            .invoke_profile(
                primary,
                config.mode,
                config.safety.prefer_hybrid_tools,
                use_fast,
                goal,
                step,
                history,
                context,
            )
            .await
        {
            Ok(plan) => Ok((plan, primary.name.clone())),
            Err(primary_err) => {
                if let Some(ref fb_id) = config.fallback_provider_id {
                    if fb_id != &primary.id {
                        if let Some(fb) = config.providers.iter().find(|p| &p.id == fb_id) {
                            if let Ok(plan) = self
                                .invoke_profile(
                                    fb,
                                    config.mode,
                                    config.safety.prefer_hybrid_tools,
                                    false,
                                    goal,
                                    step,
                                    history,
                                    context,
                                )
                                .await
                            {
                                return Ok((plan, format!("{} (fallback)", fb.name)));
                            }
                        }
                    }
                }
                Err(primary_err)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::refusal;

    #[test]
    fn refusals_say_what_to_do_and_keep_the_reason() {
        let bad_key = refusal("OpenAI", 401, Some("Incorrect API key"));
        assert!(bad_key.contains("chave de API"));
        assert!(bad_key.contains("Incorrect API key"));
        assert!(refusal("Claude", 429, None).contains("cota"));
        assert!(refusal("Gemini", 503, None).contains("alguns minutos"));
    }
}
