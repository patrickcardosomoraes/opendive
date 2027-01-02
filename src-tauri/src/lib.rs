pub mod agent;
pub mod agents;
pub mod behind_bar;
pub mod config;
pub mod install;
pub mod macos;
pub mod models;
pub mod providers;
pub mod placement;
pub mod quick;
pub mod recipe;
pub mod truth;
pub mod safety;
pub mod sheet;
pub mod shortcuts;
pub mod teach;

use agent::repeat::{Answers, Choice, Receipt, Rehearsal};
use agent::{AgentRuntime, ApprovalMap, Steering};
use agents::{AgentCard, Agents, House, Job, Knock};
use behind_bar::BehindBar;
use config::ConfigStore;
use macos::{create_platform_controller, PlatformController};
use models::{
    AppConfig, AuditEntry, CliBridgeStatus, OverlayAnnotation, PermissionStatus, ScreenContext,
    SessionEvent,
};
use providers::catalog::{self, ModelList};
use recipe::{Recipe, RecipeStore};
use sheet::{Block, Sheet};
use providers::cli_bridges::detect_all_cli_bridges;
use providers::claude_session::ClaudePool;
use providers::MultiLlmRouter;
use safety::{AuditLogger, KillSwitch};
use std::collections::HashMap;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::Mutex;

const STOP_SHORTCUT: &str = "CommandOrControl+Shift+Escape";

/// Older lines leave the conversation: they would only make every answer slower.
const REMEMBERED_TURNS: usize = 12;

pub struct AppState {
    pub conversation: Arc<Mutex<Vec<models::Turn>>>,
    pub steering: Steering,
    pub claude: ClaudePool,
    pub jev: Arc<providers::jev::Jev>,
    pub config_store: ConfigStore,
    pub platform: Arc<dyn PlatformController>,
    pub audit: AuditLogger,
    pub kill_switch: KillSwitch,
    pub pending_approvals: ApprovalMap,
    pub is_running: Arc<Mutex<bool>>,
    pub recipes: RecipeStore,
    pub teaching: Mutex<Option<teach::Teaching>>,
    /// The last one, which is the only one that can be approved, and only once.
    pub rehearsal: Mutex<Option<Rehearsal>>,
    pub repeat_answers: Answers,
    pub last_receipt: Arc<Mutex<Option<Receipt>>>,
    pub repeating: Arc<std::sync::atomic::AtomicBool>,
    pub agents: Arc<Agents>,
}

impl AppState {
    /// One thing at a time touches the Mac.
    async fn take_turn(&self) -> Result<(), String> {
        // A task that was just stopped may still be putting its things away.
        for _ in 0..30 {
            let mut running = self.is_running.lock().await;
            if !*running {
                *running = true;
                return Ok(());
            }
            drop(running);
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        Err("Já existe uma tarefa em execução. Pare a atual primeiro.".to_string())
    }

    /// Clicks go through the bar to the app behind it.
    fn mac_behind_bar(&self, app: &AppHandle) -> Arc<dyn PlatformController> {
        let window = app.get_webview_window("main");
        let typing_window = window.clone();
        Arc::new(BehindBar::new(
            self.platform.clone(),
            Arc::new(move |on| {
                let Some(window) = &window else { return };
                window.state::<Sheet>().pass_clicks(on);
                // On Linux (simulator) this call crashes the event loop while the window is hidden.
                #[cfg(not(target_os = "linux"))]
                let _ = window.set_ignore_cursor_events(on);
            }),
            Arc::new(move || {
                let window = typing_window.clone();
                Box::pin(async move {
                    if let Some(window) = window {
                        placement::give_keyboard(window).await;
                    }
                })
            }),
        ))
    }

    fn runtime(&self, mac: Arc<dyn PlatformController>) -> AgentRuntime {
        AgentRuntime::new(
            mac,
            Arc::new(MultiLlmRouter::new(self.config_store.clone(), self.claude.clone(), self.jev.clone())),
            self.audit.clone(),
            self.kill_switch.clone(),
            self.pending_approvals.clone(),
        )
    }
}

/// The button and the emergency shortcut end anything that is running.
async fn stop_everything(app: &AppHandle) {
    let state = app.state::<AppState>();
    state.kill_switch.trip();
    for (_, tx) in state.pending_approvals.lock().await.drain() {
        let _ = tx.send(false);
    }
    // A repetition tells its own end, with the receipt of what was done until there.
    if !state.repeating.load(std::sync::atomic::Ordering::SeqCst) {
        let _ = app.emit("opendive://session-event", SessionEvent::Stopped { reason: "Parei.".to_string() });
    }
}

#[tauri::command]
async fn get_config(state: State<'_, AppState>) -> Result<AppConfig, String> {
    Ok(state.config_store.load())
}

#[tauri::command]
async fn save_config(state: State<'_, AppState>, config: AppConfig) -> Result<AppConfig, String> {
    state.config_store.save(&config)?;
    Ok(state.config_store.load())
}

#[tauri::command]
async fn save_api_key(
    state: State<'_, AppState>,
    provider_id: String,
    api_key: String,
) -> Result<AppConfig, String> {
    state.config_store.set_api_key(&provider_id, &api_key)?;
    Ok(state.config_store.load())
}

/// Whether the saved key of Jev works. Sends only the key.
#[tauri::command]
async fn check_jev_key(state: State<'_, AppState>) -> Result<(), String> {
    let key = state.config_store.get_api_key(providers::jev::KEY).ok_or("Cole a chave do Jev primeiro.")?;
    state.jev.check_key(&key).await
}

#[tauri::command]
async fn check_permissions(
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<PermissionStatus, String> {
    use tauri_plugin_global_shortcut::GlobalShortcutExt;
    let mut status = state.platform.check_permissions().await;
    status.emergency_shortcut = app.global_shortcut().is_registered(STOP_SHORTCUT);
    status.outside_applications = install::runs_outside_applications();
    Ok(status)
}

#[tauri::command]
async fn open_permission_settings(
    state: State<'_, AppState>,
    permission: String,
) -> Result<(), String> {
    state.platform.open_permission_pane(&permission).await
}

#[tauri::command]
fn reopen_app(state: State<'_, AppState>, app: AppHandle) -> Result<(), String> {
    state.platform.reopen_after_exit()?;
    app.exit(0);
    Ok(())
}

/// Copies the app out of the installer and goes on from there.
#[tauri::command]
async fn install_app(app: AppHandle) -> Result<(), String> {
    let installed = tokio::task::spawn_blocking(install::move_to_applications)
        .await
        .map_err(|e| e.to_string())??;
    install::open_after_exit(&installed)?;
    app.exit(0);
    Ok(())
}

#[tauri::command]
async fn detect_cli_bridges() -> Result<Vec<CliBridgeStatus>, String> {
    Ok(detect_all_cli_bridges().await)
}

#[tauri::command]
async fn list_models(state: State<'_, AppState>, provider_id: String) -> Result<ModelList, String> {
    let config = state.config_store.load();
    let profile = config
        .providers
        .iter()
        .find(|p| p.id == provider_id)
        .ok_or("Provedor desconhecido.")?;
    let key = state.config_store.get_api_key(&provider_id);
    Ok(catalog::list(&reqwest::Client::new(), profile, key).await)
}

#[tauri::command]
async fn capture_screen_preview(state: State<'_, AppState>) -> Result<ScreenContext, String> {
    state.platform.capture_context(false, 30).await
}

#[tauri::command]
async fn get_audit_log(
    state: State<'_, AppState>,
    limit: Option<usize>,
) -> Result<Vec<AuditEntry>, String> {
    Ok(state.audit.list_recent(limit.unwrap_or(50)))
}

#[tauri::command]
async fn clear_audit_log(state: State<'_, AppState>) -> Result<(), String> {
    state
        .audit
        .clear()
        .map_err(|e| format!("Falha ao limpar auditoria: {e}"))
}

#[tauri::command]
async fn stop_agent(app: AppHandle) -> Result<(), String> {
    app.state::<AppState>().agents.pause_running();
    stop_everything(&app).await;
    Ok(())
}

/// From here on, what the person does becomes steps, until they finish or give up.
#[tauri::command]
async fn teach_start(state: State<'_, AppState>, app: AppHandle, window: tauri::WebviewWindow) -> Result<(), String> {
    state.take_turn().await?;
    // While the bar has the keyboard, the first click on the other app only wakes its window up.
    placement::give_keyboard(window).await;
    #[cfg(target_os = "macos")]
    macos::native::wake_front_window().await;
    let policy = state.config_store.load().safety;
    let started = teach::start(state.platform.clone(), policy, move |event| {
        let _ = app.emit("opendive://teach-event", event);
    });
    match started {
        Ok(teaching) => {
            *state.teaching.lock().await = Some(teaching);
            Ok(())
        }
        Err(err) => {
            *state.is_running.lock().await = false;
            Err(err)
        }
    }
}

/// The steps for the person to look at. Nothing is saved yet.
#[tauri::command]
async fn teach_finish(state: State<'_, AppState>) -> Result<Recipe, String> {
    let teaching = state.teaching.lock().await.take().ok_or("Nenhuma demonstração em andamento.")?;
    let recipe = teaching.finish().await;
    *state.is_running.lock().await = false;
    recipe
}

#[tauri::command]
async fn teach_cancel(state: State<'_, AppState>) -> Result<(), String> {
    if state.teaching.lock().await.take().is_some() {
        *state.is_running.lock().await = false;
    }
    Ok(())
}

#[tauri::command]
fn list_recipes(state: State<'_, AppState>) -> Vec<Recipe> {
    state.recipes.list()
}

#[tauri::command]
fn save_recipe(state: State<'_, AppState>, mut recipe: Recipe) -> Result<Recipe, String> {
    recipe.check()?;
    state.recipes.save(&recipe)?;
    Ok(recipe)
}

#[tauri::command]
fn delete_recipe(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.recipes.delete(&id)
}

/// Says what would happen, without touching anything.
#[tauri::command]
async fn rehearse_recipe(state: State<'_, AppState>, id: String) -> Result<Rehearsal, String> {
    let recipe = state.recipes.load(&id)?;
    state.take_turn().await?;
    let plan = state.runtime(state.platform.clone()).rehearse(&state.config_store.load(), &recipe).await;
    *state.is_running.lock().await = false;
    let plan = plan?;
    *state.rehearsal.lock().await = Some(plan.clone());
    Ok(plan)
}

/// The person's yes is for one rehearsal: a changed recipe has to be rehearsed again.
#[tauri::command]
async fn repeat_recipe(state: State<'_, AppState>, app: AppHandle, rehearsal_id: String) -> Result<(), String> {
    let plan = {
        let mut last = state.rehearsal.lock().await;
        last.take_if(|p| p.id == rehearsal_id).ok_or("Ensaie de novo antes de repetir.")?
    };
    if state.recipes.load(&plan.recipe.id).ok().as_ref() != Some(&plan.recipe) {
        return Err("A tarefa mudou depois do ensaio. Ensaie de novo antes de repetir.".into());
    }
    state.take_turn().await?;
    state.repeating.store(true, std::sync::atomic::Ordering::SeqCst);
    let runtime = state.runtime(state.mac_behind_bar(&app));
    let config = state.config_store.load();
    let answers = state.repeat_answers.clone();
    let recipes = state.recipes.clone();
    let (running, repeating) = (state.is_running.clone(), state.repeating.clone());
    let last_receipt = state.last_receipt.clone();
    tokio::spawn(async move {
        let window = app.clone();
        let ended = runtime.repeat(&config, plan, &answers, move |event| {
            let _ = window.emit("opendive://repeat-event", event);
        });
        match ended.await {
            Ok(receipt) => {
                if let Err(err) = recipes.save_receipt(&receipt.id, &receipt) {
                    eprintln!("[OpenDive] {err}");
                }
                *last_receipt.lock().await = Some(receipt);
            }
            Err(message) => {
                let _ = app.emit("opendive://repeat-event", serde_json::json!({ "kind": "failed", "message": message }));
            }
        }
        repeating.store(false, std::sync::atomic::Ordering::SeqCst);
        *running.lock().await = false;
    });
    Ok(())
}

#[tauri::command]
async fn answer_repeat(state: State<'_, AppState>, id: String, choice: Choice) -> Result<(), String> {
    if let Some(tx) = state.repeat_answers.lock().await.remove(&id) {
        let _ = tx.send(choice);
    }
    Ok(())
}

/// Only for the last repetition, and only what it wrote.
#[tauri::command]
async fn undo_repeat(state: State<'_, AppState>, app: AppHandle) -> Result<String, String> {
    state.take_turn().await?;
    let mut last = state.last_receipt.lock().await;
    let result = match last.as_mut() {
        Some(receipt) => state.runtime(state.mac_behind_bar(&app)).undo(&state.config_store.load(), receipt).await,
        None => Err("Não há repetição para desfazer.".to_string()),
    };
    *state.is_running.lock().await = false;
    result
}

#[tauri::command]
async fn resolve_approval(
    state: State<'_, AppState>,
    request_id: String,
    approved: bool,
) -> Result<(), String> {
    if let Some(tx) = state.pending_approvals.lock().await.remove(&request_id) {
        let _ = tx.send(approved);
    }
    Ok(())
}

#[tauri::command]
async fn update_overlay(
    app: AppHandle,
    annotations: Vec<OverlayAnnotation>,
    message: Option<String>,
) -> Result<(), String> {
    sync_overlay_window(&app, &annotations, message.as_deref());
    Ok(())
}

#[tauri::command]
async fn clear_overlay(app: AppHandle) -> Result<(), String> {
    sync_overlay_window(&app, &[], None);
    Ok(())
}

#[tauri::command]
async fn start_agent_task(
    state: State<'_, AppState>,
    app: AppHandle,
    goal: String,
    answering: Option<bool>,
) -> Result<(), String> {
    let trimmed = goal.trim().to_string();
    if trimmed.is_empty() {
        return Err("Digite ou fale uma instrução antes de iniciar.".to_string());
    }

    state.take_turn().await?;

    let config = state.config_store.load();
    // The question came from a task of an agent, so the answer goes on with it, under its rules.
    if let Some((job, turns)) = answering.unwrap_or(false).then(|| state.agents.resume(config.clone(), &trimmed)).flatten() {
        launch(&app, job.config.clone(), job.goal.clone(), Arc::new(Mutex::new(turns)), Some(job));
    } else {
        launch(&app, config, trimmed, state.conversation.clone(), None);
    }
    Ok(())
}

/// Runs a request and whatever the person writes meanwhile. Who calls this has the turn already.
fn launch(app: &AppHandle, config: AppConfig, goal: String, conversation: Arc<Mutex<Vec<models::Turn>>>, job: Option<Job>) {
    let state = app.state::<AppState>();
    let steering = state.steering.clone();
    steering.clear();
    let platform = state.mac_behind_bar(app);
    let planner = Arc::new(MultiLlmRouter::new(state.config_store.clone(), state.claude.clone(), state.jev.clone()));
    let audit = state.audit.clone();
    let kill_switch = state.kill_switch.clone();
    let approvals = state.pending_approvals.clone();
    let claude = state.claude.clone();
    let running_flag = state.is_running.clone();
    let agents = state.agents.clone();
    let app_handle = app.clone();

    tauri::async_runtime::spawn(async move {
        let mut goal = goal;
        loop {
            let earlier = conversation.lock().await.clone();
            let runtime = AgentRuntime::new(
                platform.clone(),
                planner.clone(),
                audit.clone(),
                kill_switch.clone(),
                approvals.clone(),
            )
            .in_conversation(earlier, steering.clone())
            .asked_by(job.as_ref().map(|j| j.agent.clone()));
            let result = runtime
                .run_goal(config.clone(), goal.clone(), |ev| {
                    if let SessionEvent::OverlayUpdated {
                        ref annotations,
                        ref message,
                    } = ev
                    {
                        sync_overlay_window(&app_handle, annotations, message.as_deref());
                    }
                    if let SessionEvent::Pointing { x, y, in_sight } = ev {
                        point_at(&app_handle, in_sight.then_some((x, y)));
                        return;
                    }
                    if let Some(job) = &job {
                        agents.tasks.follow(&job.task_id, &ev);
                        if matches!(ev, SessionEvent::ApprovalNeeded { .. }) {
                            bring_bar(&app_handle);
                        }
                    }
                    let _ = app_handle.emit("opendive://session-event", ev);
                })
                .await;

            point_at(&app_handle, None);
            let answer = result.unwrap_or_else(|err| err);
            let mut turns = conversation.lock().await;
            for (from_user, text) in [(true, goal), (false, answer)] {
                turns.push(models::Turn { from_user, text: text.chars().take(600).collect() });
            }
            let extra = turns.len().saturating_sub(REMEMBERED_TURNS);
            turns.drain(..extra);
            let said = turns.clone();
            drop(turns);

            // Written in the last instant of the task: it becomes the next request.
            let mut running = running_flag.lock().await;
            let late = steering.take();
            if late.is_empty() || kill_switch.is_tripped() {
                *running = false;
                if let Some(job) = &job {
                    agents.tasks.finish(&job.task_id, said);
                }
                break;
            }
            goal = late.join("\n");
        }
        // The next request usually comes right after this one.
        providers::prepare(&claude, &config).await;
    });
}

/// A hidden bar cannot ask anything.
fn bring_bar(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        tauri::async_runtime::spawn(placement::appear(window));
    }
}

/// What other programs can reach. Approvals, rules and the history are not in here.
struct OpenApp(AppHandle);

#[async_trait::async_trait]
impl House for OpenApp {
    fn config(&self) -> AppConfig {
        self.0.state::<AppState>().config_store.load()
    }

    fn knock(&self, knock: Knock) {
        let _ = self.0.emit("opendive://agent-knock", knock);
        bring_bar(&self.0);
    }

    async fn is_busy(&self) -> bool {
        *self.0.state::<AppState>().is_running.lock().await
    }

    async fn look(&self) -> Result<ScreenContext, String> {
        let mac = self.0.state::<AppState>().platform.clone();
        mac.capture_context(false, 60).await
    }

    async fn start(&self, job: Job) -> bool {
        let state = self.0.state::<AppState>();
        if state.take_turn().await.is_err() {
            return false;
        }
        launch(&self.0, job.config.clone(), job.goal.clone(), Default::default(), Some(job));
        true
    }

    async fn show(&self, agent: &str, marks: Vec<OverlayAnnotation>) -> bool {
        let state = self.0.state::<AppState>();
        if state.take_turn().await.is_err() {
            return false;
        }
        sync_overlay_window(&self.0, &marks, None);
        let places = if marks.len() == 1 { "um lugar".to_string() } else { format!("{} lugares", marks.len()) };
        // A note in the bar says who drew on the screen, with the button to clean it.
        for event in [
            SessionEvent::Started {
                session_id: uuid::Uuid::new_v4().to_string(),
                goal: format!("Mostrar {places} na tela"),
                mode: models::AgentMode::Guide,
                provider_name: agent.to_string(),
                requested_by: Some(agent.to_string()),
            },
            SessionEvent::OverlayUpdated { annotations: marks, message: None },
            SessionEvent::Completed { summary: format!("Marquei {places} na tela."), steps: 0, answer: None },
        ] {
            let _ = self.0.emit("opendive://session-event", event);
        }
        *state.is_running.lock().await = false;
        true
    }

    fn halt(&self) {
        let app = self.0.clone();
        app.state::<AppState>().kill_switch.trip();
        tauri::async_runtime::spawn(async move { stop_everything(&app).await });
    }

    fn note(&self, agent: &str, app: &str, summary: &str, outcome: &str) {
        let audit = self.0.state::<AppState>().audit.clone().asked_by(agent.to_string());
        audit.record(agent, models::AgentMode::Guide, app, summary, outcome, None, None);
    }
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct AgentsView {
    agents: Vec<AgentCard>,
    knock: Option<Knock>,
    /// The program that the agents run to get here. None while the app is not in its final place.
    program: Option<String>,
}

#[tauri::command]
fn get_agents(state: State<'_, AppState>) -> AgentsView {
    let program = std::env::current_exe().ok().map(|exe| exe.with_file_name("opendive-mcp"))
        .filter(|p| p.is_file() && !install::runs_outside_applications());
    AgentsView {
        agents: state.agents.list(),
        knock: state.agents.knocking(),
        program: program.map(|p| p.to_string_lossy().into_owned()),
    }
}

/// Only the window of OpenDive calls this, when the person presses a button.
#[tauri::command]
fn answer_agent(state: State<'_, AppState>, id: String, yes: bool) {
    state.agents.answer(&id, yes);
}

#[tauri::command]
fn disconnect_agent(state: State<'_, AppState>, id: String) {
    state.agents.disconnect(&id);
}

/// A message written while a task is running: a correction, a detail or a change of mind.
/// Returns false when the task ended in the meantime, so the window starts a new one with it.
#[tauri::command]
async fn steer_agent(state: State<'_, AppState>, text: String) -> Result<bool, String> {
    let text: String = text.trim().chars().take(2000).collect();
    // Held while the message is handed over, so the task cannot end in between and lose it.
    let running = state.is_running.lock().await;
    if text.is_empty() || !*running || state.kill_switch.is_tripped() {
        return Ok(false);
    }
    state.steering.say(text);
    Ok(true)
}

/// The person has something half written: no click or key may take the keyboard away from them.
#[tauri::command]
fn set_composing(state: State<'_, AppState>, on: bool) {
    state.steering.set_composing(on);
}

#[tauri::command]
async fn new_conversation(state: State<'_, AppState>) -> Result<(), String> {
    state.conversation.lock().await.clear();
    Ok(())
}

/// The bar has the focus: gets the AI program ready while the person types.
#[tauri::command]
async fn prepare_ai(state: State<'_, AppState>) -> Result<(), String> {
    if !*state.is_running.lock().await {
        providers::prepare(&state.claude, &state.config_store.load()).await;
    }
    Ok(())
}

/// Size and position together. Set one at a time, the bar would jump while it grows.
#[tauri::command]
fn place_bar(app: AppHandle, x: Option<f64>, y: Option<f64>, width: f64, height: f64, glide: bool) -> Result<(), String> {
    let Some(window) = app.get_webview_window("main") else { return Ok(()) };
    app.run_on_main_thread(move || placement::place(&window, x.zip(y), (width, height), glide))
        .map_err(|e| e.to_string())
}

/// Brings forward the app where the last task worked.
#[tauri::command]
async fn show_last_app(state: State<'_, AppState>) -> Result<(), String> {
    state.platform.show_last_app().await
}

/// Answers when the person releases the bar, with how far it went. Nothing when it was only a click.
#[tauri::command]
async fn drag_bar(window: tauri::WebviewWindow) -> Result<Option<(f64, f64)>, String> {
    placement::drag(&window).await.map_err(|e| e.to_string())
}

/// The page says what it drew on the window. Answers whether there is glass behind it: without glass,
/// the page uses a fill that is easy to read by itself.
#[tauri::command]
async fn draw_blocks(app: AppHandle, sheet: State<'_, Sheet>, blocks: Option<Vec<Block>>) -> Result<bool, String> {
    sheet.draw(blocks.clone());
    #[cfg(target_os = "macos")]
    {
        let Some(window) = app.get_webview_window("main") else { return Ok(false) };
        let (tx, rx) = tokio::sync::oneshot::channel();
        app.run_on_main_thread(move || {
            let panes: Vec<_> =
                blocks.unwrap_or_default().iter().map(|b| (b.x, b.y, b.width, b.height, b.radius)).collect();
            let laid = window.ns_window().map(|ns| unsafe { macos::glass::lay(ns, &panes) });
            let _ = tx.send(laid.unwrap_or(false));
        })
        .map_err(|e| e.to_string())?;
        return rx.await.map_err(|e| e.to_string());
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (app, blocks);
        Ok(false)
    }
}

/// The glass follows the look of the window, so a look chosen in the settings has to reach macOS too.
#[tauri::command]
fn set_look(window: tauri::WebviewWindow, look: String) -> Result<(), String> {
    let theme = match look.as_str() {
        "light" => Some(tauri::Theme::Light),
        "dark" => Some(tauri::Theme::Dark),
        _ => None,
    };
    window.set_theme(theme).map_err(|e| e.to_string())
}

/// Where the arrow comes from, seen from the button: from below, as if it came from the bar.
const ARROW_ENTRY: (f64, f64) = (64.0, 84.0);

/// Moves the little arrow of OpenDive to where a task behind is about to act, and takes it away with None.
/// The mouse of the person is another one, and stays where it is.
fn point_at(app: &AppHandle, at: Option<(f64, f64)>) {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    static TURN: AtomicU64 = AtomicU64::new(0);
    // Where the tip is now, while it is on screen.
    static PLACE: Mutex<Option<(f64, f64)>> = Mutex::new(None);
    let turn = TURN.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    let Some(to) = at else {
        if PLACE.lock().unwrap().take().is_some() {
            arrow::fade(&app);
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_millis(700)).await;
                if TURN.load(Ordering::SeqCst) == turn {
                    arrow::hide(&app);
                }
            });
        }
        return;
    };
    let from = PLACE.lock().unwrap().unwrap_or((to.0 + ARROW_ENTRY.0, to.1 + ARROW_ENTRY.1));
    tauri::async_runtime::spawn(async move {
        let start = Instant::now();
        loop {
            if TURN.load(Ordering::SeqCst) != turn {
                return;
            }
            let (now, there) = slide(from, to, start.elapsed().as_secs_f64() / 0.33);
            *PLACE.lock().unwrap() = Some(now);
            arrow::place(&app, now);
            if there {
                return arrow::press(&app, turn);
            }
            tokio::time::sleep(Duration::from_millis(16)).await;
        }
    });
}

/// On the Mac, macOS draws the arrow: see macos/arrow.rs.
#[cfg(target_os = "macos")]
mod arrow {
    use crate::macos::arrow;
    use tauri::AppHandle;

    pub fn place(app: &AppHandle, (x, y): (f64, f64)) {
        let _ = app.run_on_main_thread(move || arrow::place(x, y));
    }
    pub fn press(app: &AppHandle, _turn: u64) {
        let _ = app.run_on_main_thread(arrow::press);
    }
    pub fn fade(app: &AppHandle) {
        let _ = app.run_on_main_thread(arrow::fade);
    }
    pub fn hide(app: &AppHandle) {
        let _ = app.run_on_main_thread(arrow::hide);
    }
}

/// Elsewhere, a page draws it, in the window of the drawings.
#[cfg(not(target_os = "macos"))]
mod arrow {
    use tauri::{AppHandle, Emitter, Manager};

    const BOX: f64 = 120.0;
    const TIP: f64 = 46.0;

    pub fn place(app: &AppHandle, (x, y): (f64, f64)) {
        let Some(overlay) = app.get_webview_window("overlay") else { return };
        if !overlay.is_visible().unwrap_or(false) {
            let _ = overlay.set_size(tauri::LogicalSize::new(BOX, BOX));
            let _ = overlay.show();
            let _ = overlay.set_ignore_cursor_events(true);
            let _ = app.emit("opendive://pointer", serde_json::json!({ "x": TIP, "y": TIP, "turn": 0 }));
        }
        let _ = overlay.set_position(tauri::LogicalPosition::new(x - TIP, y - TIP));
    }
    pub fn press(app: &AppHandle, turn: u64) {
        let _ = app.emit("opendive://pointer", serde_json::json!({ "x": TIP, "y": TIP, "turn": turn }));
    }
    pub fn fade(app: &AppHandle) {
        let _ = app.emit("opendive://pointer", serde_json::Value::Null);
    }
    pub fn hide(app: &AppHandle) {
        if let Some(overlay) = app.get_webview_window("overlay").filter(|_| !super::MARKED.load(std::sync::atomic::Ordering::SeqCst)) {
            let _ = overlay.hide();
        }
    }
}

/// Fast at first and gentle at the end. Says when it got there.
fn slide(from: (f64, f64), to: (f64, f64), part: f64) -> ((f64, f64), bool) {
    if part >= 1.0 {
        return (to, true);
    }
    let eased = 1.0 - (1.0 - part.max(0.0)).powi(3);
    ((from.0 + (to.0 - from.0) * eased, from.1 + (to.1 - from.1) * eased), false)
}

/// Marks drawn by the mode that only shows are on screen.
static MARKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn sync_overlay_window(
    app: &AppHandle,
    annotations: &[OverlayAnnotation],
    message: Option<&str>,
) {
    MARKED.store(!annotations.is_empty() || message.is_some(), std::sync::atomic::Ordering::SeqCst);
    let mut logical_w: Option<f64> = None;
    let mut logical_h: Option<f64> = None;

    if let Some(overlay) = app.get_webview_window("overlay") {
        // On Linux (simulator) this call crashes the event loop while the window is hidden.
        #[cfg(not(target_os = "linux"))]
        let _ = overlay.set_ignore_cursor_events(true);
        if annotations.is_empty() && message.is_none() {
            let _ = overlay.hide();
        } else {
            if let Ok(Some(monitor)) = overlay.current_monitor() {
                let scale = monitor.scale_factor().max(1.0);
                let sz = monitor.size().to_logical::<f64>(scale);
                let pos = monitor.position().to_logical::<f64>(scale);
                logical_w = Some(sz.width);
                logical_h = Some(sz.height);
                let _ = overlay.set_position(tauri::Position::Logical(pos));
                let _ = overlay.set_size(tauri::Size::Logical(sz));
            }
            let _ = overlay.show();
            let _ = overlay.set_ignore_cursor_events(true);
        }
    }

    let _ = app.emit(
        "opendive://overlay-sync",
        serde_json::json!({
            "annotations": annotations,
            "message": message,
            "sourceWidth": logical_w,
            "sourceHeight": logical_h,
        }),
    );
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let config_store = ConfigStore::default_store();
    let platform = create_platform_controller();
    let audit = AuditLogger::new(AuditLogger::default_path());
    let kill_switch = KillSwitch::new();
    let pending_approvals: ApprovalMap = Arc::new(Mutex::new(HashMap::new()));

    let state = AppState {
        conversation: Arc::new(Mutex::new(Vec::new())),
        steering: Steering::default(),
        claude: ClaudePool::default(),
        jev: Arc::new(providers::jev::Jev::new(Default::default())),
        config_store,
        platform,
        audit,
        kill_switch,
        pending_approvals,
        is_running: Arc::new(Mutex::new(false)),
        recipes: RecipeStore::default_store(),
        teaching: Mutex::new(None),
        rehearsal: Mutex::new(None),
        repeat_answers: Answers::default(),
        last_receipt: Default::default(),
        repeating: Default::default(),
        agents: Arc::new(Agents::new(agents::wire::folder())),
    };

    tauri::Builder::default()
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state == tauri_plugin_global_shortcut::ShortcutState::Pressed {
                        let key_str = shortcut.into_string().to_lowercase();
                        if key_str.contains("escape") {
                            // At once, without waiting for anything else.
                            let state = app.state::<AppState>();
                            state.kill_switch.trip();
                            state.agents.pause_running();
                            let app = app.clone();
                            tauri::async_runtime::spawn(async move { stop_everything(&app).await });
                        } else if let Some(main_win) = app.get_webview_window("main") {
                            placement::show(&main_win);
                            let _ = main_win.emit("opendive://focus-command-bar", ());
                        }
                    }
                })
                .build(),
        )
        .manage(state)
        .manage(Sheet::default())
        .setup(|app| {
            #[cfg(target_os = "macos")]
            if let Some(ns) = app.get_webview_window("main").and_then(|w| w.ns_window().ok()) {
                // SAFETY: setup runs on the main thread, and tao does not observe the window by key.
                unsafe { macos::panel::float(ns) };
            }
            placement::watch(app.handle().clone());
            let (agents, house) = (app.state::<AppState>().agents.clone(), Arc::new(OpenApp(app.handle().clone())));
            tauri::async_runtime::spawn(async move {
                let folder = agents::wire::folder();
                let opened = async {
                    let listener = agents::socket::listen(&folder).await?;
                    agents::socket::open_door(listener, &folder, agents, house).await
                };
                // The app works as always without it: only the other agents stay out.
                if let Err(err) = opened.await {
                    eprintln!("[OpenDive] Outros agentes não conseguem se ligar: {err}");
                }
            });
            #[cfg(target_os = "macos")]
            placement::watch_mouse(app.handle().clone());
            // Configure transparent overlay window to always be click-through
            #[cfg(not(target_os = "linux"))]
            if let Some(overlay) = app.get_webview_window("overlay") {
                let _ = overlay.set_ignore_cursor_events(true);
            }
            #[cfg(target_os = "macos")]
            macos::arrow::prepare();

            // Register global summon (Cmd+Shift+Space) and global emergency kill-switch (Cmd+Shift+Esc)
            #[cfg(desktop)]
            {
                use tauri_plugin_global_shortcut::GlobalShortcutExt;
                let _ = app
                    .global_shortcut()
                    .register("CommandOrControl+Shift+Space");
                let _ = app
                    .global_shortcut()
                    .register(STOP_SHORTCUT);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_config,
            save_config,
            save_api_key,
            check_jev_key,
            check_permissions,
            reopen_app,
            install_app,
            steer_agent,
            set_composing,
            new_conversation,
            prepare_ai,
            place_bar,
            drag_bar,
            show_last_app,
            draw_blocks,
            set_look,
            open_permission_settings,
            detect_cli_bridges,
            list_models,
            capture_screen_preview,
            get_audit_log,
            clear_audit_log,
            start_agent_task,
            stop_agent,
            resolve_approval,
            update_overlay,
            clear_overlay,
            teach_start,
            teach_finish,
            teach_cancel,
            list_recipes,
            save_recipe,
            delete_recipe,
            rehearse_recipe,
            repeat_recipe,
            answer_repeat,
            undo_repeat,
            get_agents,
            answer_agent,
            disconnect_agent,
        ])
        .build(tauri::generate_context!())
        .expect("error while running OpenDive")
        .run(|_app, _event| {
            // The bar can be hidden; clicking the Dock icon brings it back.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = _event {
                if let Some(main_win) = _app.get_webview_window("main") {
                    placement::show(&main_win);
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::slide;

    #[test]
    fn the_arrow_slides_and_stops_on_the_button() {
        let (from, to) = ((100.0, 200.0), (40.0, 80.0));
        assert_eq!(slide(from, to, 0.0), (from, false));
        let (half, there) = slide(from, to, 0.5);
        assert!(!there && half.0 < 60.0 && half.0 > 40.0 && half.1 < 120.0 && half.1 > 80.0);
        assert_eq!(slide(from, to, 1.0), (to, true));
        assert_eq!(slide(from, to, 7.0), (to, true));
    }
}
