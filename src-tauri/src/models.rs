use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentMode {
    /// Only observes screen and draws visual circles/arrows/callouts on the click-through overlay. Zero clicks.
    Guide,
    /// Executes safe actions automatically, pauses for explicit user approval on destructive/external actions.
    Copilot,
    /// Autonomous execution with kill-switch protection (still respects hard blocklist & terminal/payment guards).
    Autopilot,
}

impl Default for AgentMode {
    fn default() -> Self {
        Self::Copilot
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthMethod {
    /// Direct API key (BYOK) for lowest latency and full multimodal control.
    ApiKey,
    /// Uses an official vendor CLI signed in with the user's own subscription (Claude Code, Codex CLI, Gemini CLI).
    SubscriptionCli,
    /// Local OpenAI-compatible inference server (Ollama, LM Studio, MLX).
    LocalServer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Hash)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    // Official Subscription CLI Bridges
    ClaudeCodeCli,
    CodexCli,
    GeminiCli,
    // Direct API Providers (BYOK)
    GeminiApi,
    AnthropicApi,
    OpenAiApi,
    OpenRouterApi,
    // Local Private Models
    OllamaLocal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderProfile {
    pub id: String,
    pub name: String,
    pub kind: ProviderKind,
    pub auth_method: AuthMethod,
    pub model: String,
    pub fast_model: Option<String>,
    pub base_url: Option<String>,
    pub cli_binary: Option<String>,
    pub enabled: bool,
    pub supports_vision: bool,
    pub description: String,
    /// Never serialized to disk directly when using Keychain; held in memory or masked on read.
    #[serde(default)]
    pub has_api_key: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SafetyPolicy {
    pub blocked_apps: Vec<String>,
    pub blocked_title_keywords: Vec<String>,
    pub require_approval_for_shell: bool,
    pub require_approval_for_destructive: bool,
    pub require_approval_for_external_send: bool,
    pub scan_prompt_injection: bool,
    pub max_steps_per_task: u32,
    pub action_delay_ms: u64,
    pub prefer_hybrid_tools: bool,
}

impl Default for SafetyPolicy {
    fn default() -> Self {
        Self {
            blocked_apps: vec![
                "1Password".to_string(),
                "Keychain Access".to_string(),
                "Acesso às Chaves".to_string(),
                "Bitwarden".to_string(),
                "KeePassXC".to_string(),
                "Passwords".to_string(),
                "Senhas".to_string(),
            ],
            blocked_title_keywords: vec![
                "1Password".to_string(),
                "Keychain".to_string(),
                "Acesso às Chaves".to_string(),
                "Internet Banking".to_string(),
                "Nubank".to_string(),
                "Itaú".to_string(),
                "Bradesco".to_string(),
                "Chase".to_string(),
                "Stripe Dashboard".to_string(),
                "Private Browsing".to_string(),
                "Navegação Privada".to_string(),
                "Incognito".to_string(),
                "Anônima".to_string(),
            ],
            require_approval_for_shell: true,
            require_approval_for_destructive: true,
            require_approval_for_external_send: true,
            scan_prompt_injection: true,
            max_steps_per_task: 15,
            action_delay_ms: 250,
            prefer_hybrid_tools: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    pub active_provider_id: String,
    pub fallback_provider_id: Option<String>,
    /// Of older versions. Now each AI says if it has a fast model.
    #[serde(default = "yes")]
    pub smart_routing_enabled: bool,
    /// Which update of the standard models this file has been through.
    #[serde(default)]
    pub models_version: u32,
    pub mode: AgentMode,
    pub global_shortcut: String,
    pub voice_language: String,
    pub providers: Vec<ProviderProfile>,
    pub safety: SafetyPolicy,
    #[serde(default)]
    pub jev: JevSettings,
    /// Tasks go on behind what the person is using, with their mouse and keyboard free.
    #[serde(default = "yes")]
    pub behind: bool,
    /// The little arrow that shows where a task behind is acting.
    #[serde(default = "yes")]
    pub pointer: bool,
}

/// The helper that only picks the next button. Off until the person turns it on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct JevSettings {
    pub enabled: bool,
    /// Read from the Keychain each time. The key itself never comes to the screen.
    pub has_api_key: bool,
}

fn yes() -> bool {
    true
}

const MODELS_VERSION: u32 = 2;

/// The standard pairs (main, fast) of older versions, by provider, and never what the person typed.
const OLD_STANDARDS: [(&str, &str, Option<&str>); 12] = [
    ("claude-code-sub", "sonnet", Some("haiku")),
    ("codex-sub", "gpt-5.4", Some("gpt-5.4-mini")),
    ("codex-sub", "gpt-6.1-terra", Some("gpt-6-luna")),
    ("gemini-sub", "gemini-2.5-pro", Some("gemini-2.5-flash")),
    ("gemini-api", "gemini-2.5-flash", Some("gemini-2.5-flash")),
    ("gemini-api", "gemini-3.5-flash-lite", Some("gemini-3.5-flash-lite")),
    ("anthropic-api", "claude-sonnet-4-5-20250929", Some("claude-haiku-4-5-20251001")),
    ("anthropic-api", "claude-sonnet-5-6", Some("claude-haiku-5-5")),
    ("openai-api", "gpt-4o", Some("gpt-4o-mini")),
    ("openai-api", "gpt-6.1-terra", Some("gpt-6-luna")),
    ("openrouter-api", "anthropic/claude-sonnet-4", Some("google/gemini-2.5-flash")),
    ("openrouter-api", "anthropic/claude-sonnet-5.6", None),
];

/// These stopped answering: they change even in a pair that the person mixed.
const RETIRED: [&str; 8] = [
    "gpt-5.4", "gpt-5.4-mini", "gpt-4o", "gpt-4o-mini", "gemini-2.5-flash", "claude-sonnet-4-5-20250929",
    "claude-haiku-4-5-20251001", "anthropic/claude-sonnet-4",
];

impl AppConfig {
    /// Brings the standard models up to date once. A model the person typed stays, and so does an
    /// old one chosen again afterwards.
    pub fn update_models(&mut self) {
        if self.models_version >= MODELS_VERSION {
            return;
        }
        let standards = default_providers();
        for profile in &mut self.providers {
            let Some(standard) = standards.iter().find(|p| p.id == profile.id) else { continue };
            let is_standard = OLD_STANDARDS
                .iter()
                .any(|(id, main, fast)| profile.id == *id && profile.model == *main && profile.fast_model.as_deref() == *fast);
            if is_standard {
                profile.model = standard.model.clone();
                profile.fast_model = standard.fast_model.clone();
            }
            if RETIRED.contains(&profile.model.as_str()) {
                profile.model = standard.model.clone();
            }
            if profile.fast_model.as_deref().is_some_and(|m| RETIRED.contains(&m)) {
                profile.fast_model = standard.fast_model.clone();
            }
            if !self.smart_routing_enabled {
                profile.fast_model = None;
            }
        }
        self.smart_routing_enabled = true;
        self.models_version = MODELS_VERSION;
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            active_provider_id: "claude-code-sub".to_string(),
            fallback_provider_id: Some("gemini-api".to_string()),
            smart_routing_enabled: true,
            models_version: MODELS_VERSION,
            mode: AgentMode::Copilot,
            global_shortcut: "CommandOrControl+Shift+Space".to_string(),
            voice_language: "pt-BR".to_string(),
            providers: default_providers(),
            safety: SafetyPolicy::default(),
            jev: JevSettings::default(),
            behind: true,
            pointer: true,
        }
    }
}

pub fn default_providers() -> Vec<ProviderProfile> {
    vec![
        ProviderProfile {
            id: "claude-code-sub".to_string(),
            name: "Claude Pro / Max (Claude Code CLI)".to_string(),
            kind: ProviderKind::ClaudeCodeCli,
            auth_method: AuthMethod::SubscriptionCli,
            model: "opus".to_string(),
            fast_model: Some("sonnet".to_string()),
            base_url: None,
            cli_binary: Some("claude".to_string()),
            enabled: true,
            supports_vision: true,
            description: "Usa sua assinatura Claude Pro/Max via CLI oficial da Anthropic (`claude auth login`).".to_string(),
            has_api_key: false,
        },
        ProviderProfile {
            id: "codex-sub".to_string(),
            name: "ChatGPT Plus / Pro (Codex CLI)".to_string(),
            kind: ProviderKind::CodexCli,
            auth_method: AuthMethod::SubscriptionCli,
            model: "gpt-6.2-sol".to_string(),
            fast_model: None,
            base_url: None,
            cli_binary: Some("codex".to_string()),
            enabled: true,
            supports_vision: true,
            description: "Usa sua assinatura ChatGPT Plus/Pro via Codex CLI oficial da OpenAI (`codex login`).".to_string(),
            has_api_key: false,
        },
        ProviderProfile {
            id: "gemini-sub".to_string(),
            name: "Google AI / Gemini (Gemini CLI)".to_string(),
            kind: ProviderKind::GeminiCli,
            auth_method: AuthMethod::SubscriptionCli,
            model: "gemini-2.5-pro".to_string(),
            fast_model: Some("gemini-3-flash-preview".to_string()),
            base_url: None,
            cli_binary: Some("gemini".to_string()),
            enabled: true,
            supports_vision: true,
            description: "Usa sua conta Google / assinatura Gemini via Gemini CLI oficial (`gemini`).".to_string(),
            has_api_key: false,
        },
        ProviderProfile {
            id: "gemini-api".to_string(),
            name: "Google Gemini API (BYOK)".to_string(),
            kind: ProviderKind::GeminiApi,
            auth_method: AuthMethod::ApiKey,
            model: "gemini-helium".to_string(),
            fast_model: None,
            base_url: Some("https://generativelanguage.googleapis.com/v1beta".to_string()),
            cli_binary: None,
            enabled: true,
            supports_vision: true,
            description: "API direta com visão multimodal ultrarrápida e baixíssima latência.".to_string(),
            has_api_key: false,
        },
        ProviderProfile {
            id: "anthropic-api".to_string(),
            name: "Anthropic Claude API (BYOK)".to_string(),
            kind: ProviderKind::AnthropicApi,
            auth_method: AuthMethod::ApiKey,
            model: "claude-opus-5-6".to_string(),
            fast_model: Some("claude-sonnet-5-6".to_string()),
            base_url: Some("https://api.anthropic.com/v1/messages".to_string()),
            cli_binary: None,
            enabled: true,
            supports_vision: true,
            description: "Excelente precisão para Computer Use, raciocínio de interface e AppleScript.".to_string(),
            has_api_key: false,
        },
        ProviderProfile {
            id: "openai-api".to_string(),
            name: "OpenAI API (BYOK)".to_string(),
            kind: ProviderKind::OpenAiApi,
            auth_method: AuthMethod::ApiKey,
            model: "gpt-6.2-sol".to_string(),
            fast_model: None,
            base_url: Some("https://api.openai.com/v1/chat/completions".to_string()),
            cli_binary: None,
            enabled: true,
            supports_vision: true,
            description: "API direta da OpenAI compatível com visão de tela e JSON estruturado.".to_string(),
            has_api_key: false,
        },
        ProviderProfile {
            id: "openrouter-api".to_string(),
            name: "OpenRouter (Multi-modelo)".to_string(),
            kind: ProviderKind::OpenRouterApi,
            auth_method: AuthMethod::ApiKey,
            model: "anthropic/claude-sonnet-5.6".to_string(),
            fast_model: None,
            base_url: Some("https://openrouter.ai/api/v1/chat/completions".to_string()),
            cli_binary: None,
            enabled: true,
            supports_vision: true,
            description: "Uma única chave para alternar entre centenas de modelos multimodais.".to_string(),
            has_api_key: false,
        },
        ProviderProfile {
            id: "ollama-local".to_string(),
            name: "Ollama / MLX Local (100% Privado)".to_string(),
            kind: ProviderKind::OllamaLocal,
            auth_method: AuthMethod::LocalServer,
            model: "qwen2.5vl:7b".to_string(),
            fast_model: Some("qwen2.5vl:3b".to_string()),
            base_url: Some("http://127.0.0.1:11434/v1/chat/completions".to_string()),
            cli_binary: None,
            enabled: true,
            supports_vision: true,
            description: "Roda 100% no seu Mac Apple Silicon sem enviar nenhum pixel para a nuvem.".to_string(),
            has_api_key: false,
        },
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionStatus {
    pub platform: String,
    pub is_native_macos: bool,
    pub screen_recording: bool,
    pub accessibility: bool,
    pub automation_apple_events: bool,
    pub microphone: bool,
    /// False when another app already owns the emergency stop shortcut.
    #[serde(default)]
    pub emergency_shortcut: bool,
    /// Opened from inside the installer, which goes away when it is ejected.
    #[serde(default)]
    pub outside_applications: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CliBridgeStatus {
    pub provider_id: String,
    pub kind: ProviderKind,
    pub binary: String,
    pub installed: bool,
    pub version: Option<String>,
    /// The newest copy on this Mac is too old for the current models.
    pub outdated: bool,
    pub update_command: Option<String>,
    pub login_command: String,
    pub install_hint: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UiElement {
    pub id: String,
    pub role: String,
    pub title: String,
    pub value: Option<String>,
    /// A box or an option, on or off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checked: Option<bool>,
    pub bounds: Rect,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VisibleWindow {
    pub app: String,
    pub title: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebPage {
    /// What can be read, from the part on screen down.
    pub text: String,
    pub loading: bool,
    /// The reading stopped for lack of time, and the page has more than this.
    #[serde(default)]
    pub cut: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ScreenContext {
    pub timestamp: DateTime<Utc>,
    pub active_app: String,
    pub bundle_id: String,
    pub window_title: String,
    pub screen_width: u32,
    pub screen_height: u32,
    pub scale_factor: f64,
    pub elements: Vec<UiElement>,
    /// The page of the tab in front, when the app shows one.
    #[serde(default)]
    pub page: Option<WebPage>,
    /// Every window on screen, front to back. A blocked app can be visible without being in front.
    #[serde(default)]
    pub visible_windows: Vec<VisibleWindow>,
    /// What has the keyboard, only to notice when it changes.
    #[serde(default)]
    pub focus: Option<String>,
    /// The window being worked on, or the panel that came down over it.
    #[serde(default)]
    pub work_frame: Option<Rect>,
    /// This app is behind what the person is using.
    #[serde(default)]
    pub behind: bool,
    pub screenshot_base64: Option<String>,
    pub screenshot_mime: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnnotationShape {
    Circle,
    Box,
    Arrow,
    Callout,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayAnnotation {
    pub id: String,
    pub shape: AnnotationShape,
    pub x: f64,
    pub y: f64,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub label: String,
    pub color: Option<String>,
    pub step_number: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AgentAction {
    Click {
        x: f64,
        y: f64,
        #[serde(default = "default_button")]
        button: String,
        #[serde(default = "default_clicks")]
        clicks: u32,
        target_label: Option<String>,
    },
    TypeText {
        text: String,
        #[serde(default)]
        press_enter: bool,
    },
    PressHotkey {
        keys: Vec<String>,
    },
    Scroll {
        x: f64,
        y: f64,
        #[serde(default)]
        delta_x: i32,
        delta_y: i32,
    },
    OpenApp {
        app_name: String,
    },
    /// Opens a web page. Checked piece by piece, so it does not need the freedom of a script.
    OpenUrl {
        url: String,
        #[serde(default)]
        app_name: Option<String>,
    },
    /// The names of the controls were not enough: send the picture of the screen next time.
    Look,
    #[serde(rename = "run_applescript", alias = "run_apple_script")]
    RunAppleScript {
        script: String,
        #[serde(default)]
        summary: String,
    },
    RunShell {
        command: String,
        #[serde(default)]
        summary: String,
    },
    AnnotateOverlay {
        annotations: Vec<OverlayAnnotation>,
        #[serde(default)]
        message: String,
    },
    ClearOverlay,
    Wait {
        ms: u64,
    },
    AskUser {
        question: String,
    },
    Done {
        summary: String,
    },
}

/// Longest side of the picture sent to the AI. Up to this size one pixel is one point of the
/// screen, so the coordinates the model reads in the picture are the ones to click.
pub fn picture_side(screen_width: u32, screen_height: u32) -> u32 {
    screen_width.max(screen_height).min(1568)
}

fn default_button() -> String {
    "left".to_string()
}

fn default_clicks() -> u32 {
    1
}

/// A short fact, shown big: "24–29 °C", "Santos, domingo 3/1 · 55% de chuva", "Google Clima".
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    pub headline: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub source: String,
}

/// One answer from the model: a sentence for the person and what to do now, in order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ModelPlan {
    pub say: String,
    pub actions: Vec<AgentAction>,
    /// Nothing is left to do after these actions, so there is no need to ask the model again.
    pub done: bool,
    /// The model gives up: it did not find the answer or could not do it.
    pub unsure: bool,
    /// What the person asked to know, to show apart from the sentence.
    pub answer: Option<Answer>,
    /// How to tell the person that these actions worked. Shown only after they did.
    pub result: String,
    /// It asked for something, but nothing that can be done.
    pub unreadable: bool,
}

/// One line of the conversation, kept while the app is open so the next request has context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Turn {
    pub from_user: bool,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalRequest {
    pub request_id: String,
    pub reason: String,
    pub risk_level: String,
    /// Decided from the action itself, never from what the model says about it.
    pub irreversible: bool,
    /// The app, the document and the question of macOS, read from the screen and never from the AI.
    /// Empty when the action does not touch the window in front.
    pub app: String,
    pub object: Option<String>,
    pub asked_on_screen: Option<String>,
    /// The action was allowed, and the app only takes it in front: this asks for the screen.
    #[serde(default)]
    pub needs_screen: bool,
    pub action_summary: String,
    pub action: AgentAction,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditEntry {
    pub id: String,
    pub timestamp: DateTime<Utc>,
    pub provider_id: String,
    pub mode: AgentMode,
    pub active_app: String,
    pub summary: String,
    pub outcome: String,
    pub risk_flag: Option<String>,
    /// How long the step took, in milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timing: Option<StepTiming>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requested_by: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StepTiming {
    /// Reading the screen, with or without a picture.
    pub look_ms: u64,
    /// Waiting for the model. Zero when no model was needed.
    pub think_ms: u64,
    pub act_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SessionEvent {
    Started {
        session_id: String,
        goal: String,
        mode: AgentMode,
        provider_name: String,
        /// The agent that asked, by the name it gives itself. None when it was the person.
        #[serde(skip_serializing_if = "Option::is_none")]
        requested_by: Option<String>,
    },
    Perceived {
        step: u32,
        active_app: String,
        window_title: String,
        elements_count: usize,
        injection_warnings: Vec<String>,
        /// No screenshot was taken because a blocked app is visible on screen.
        picture_withheld: bool,
        /// So the bar can step aside.
        #[serde(skip_serializing_if = "Option::is_none")]
        work_frame: Option<Rect>,
        /// The person has the screen, and this goes on behind it.
        #[serde(default)]
        behind: bool,
    },
    /// Where a task behind is about to act. Nothing is drawn over a window that covers it.
    Pointing {
        x: f64,
        y: f64,
        in_sight: bool,
    },
    /// The task ended in an app that is not in front.
    WorkedBehind {
        app: String,
    },
    /// The model's sentence, sent again each time it grows.
    Saying {
        turn: u32,
        text: String,
    },
    Planned {
        step: u32,
        thought: String,
        action_summary: String,
        action: AgentAction,
        /// Jev picked this button, and not the main AI.
        #[serde(default)]
        by_jev: bool,
    },
    ApprovalNeeded {
        request: ApprovalRequest,
    },
    Executed {
        step: u32,
        action_summary: String,
        output: String,
    },
    /// The action did not work and another way will be tried.
    Failed {
        step: u32,
        message: String,
    },
    OverlayUpdated {
        annotations: Vec<OverlayAnnotation>,
        message: Option<String>,
    },
    Blocked {
        reason: String,
    },
    Stopped {
        reason: String,
    },
    Completed {
        summary: String,
        steps: u32,
        #[serde(skip_serializing_if = "Option::is_none")]
        answer: Option<Answer>,
    },
    Error {
        message: String,
    },
}
