pub mod agent;
pub mod behind_bar;
pub mod config;
pub mod install;
pub mod macos;
pub mod models;
pub mod providers;
pub mod placement;
pub mod quick;
pub mod truth;
pub mod safety;
pub mod sheet;
pub mod shortcuts;

use agent::{AgentRuntime, ApprovalMap, Steering};
use behind_bar::BehindBar;
use config::ConfigStore;
use macos::{create_platform_controller, PlatformController};
use models::{
    AppConfig, AuditEntry, CliBridgeStatus, OverlayAnnotation, PermissionStatus, ScreenContext,
    SessionEvent,
};
use providers::catalog::{self, ModelList};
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
async fn stop_agent(state: State<'_, AppState>, app: AppHandle) -> Result<(), String> {
    state.kill_switch.trip();
    let mut map = state.pending_approvals.lock().await;
    for (_, tx) in map.drain() {
        let _ = tx.send(false);
    }
    let _ = app.emit(
        "opendive://session-event",
        SessionEvent::Stopped {
            reason: "Parei.".to_string(),
        },
    );
    Ok(())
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
) -> Result<(), String> {
    let trimmed = goal.trim().to_string();
    if trimmed.is_empty() {
        return Err("Digite ou fale uma instrução antes de iniciar.".to_string());
    }

    // A task that was just stopped may still be putting its things away.
    let mut waited = 0;
    loop {
        let mut running = state.is_running.lock().await;
        if !*running {
            *running = true;
            break;
        }
        drop(running);
        if waited >= 30 {
            return Err("Já existe uma tarefa em execução. Pare a atual primeiro.".to_string());
        }
        waited += 1;
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }

    let config = state.config_store.load();
    let conversation = state.conversation.clone();
    let steering = state.steering.clone();
    steering.clear();
    let window = app.get_webview_window("main");
    let typing_window = window.clone();
    let platform = Arc::new(BehindBar::new(
        state.platform.clone(),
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
    ));
    let planner = Arc::new(MultiLlmRouter::new(state.config_store.clone(), state.claude.clone(), state.jev.clone()));
    let audit = state.audit.clone();
    let kill_switch = state.kill_switch.clone();
    let approvals = state.pending_approvals.clone();
    let claude = state.claude.clone();
    let running_flag = state.is_running.clone();
    let app_handle = app.clone();

    tokio::spawn(async move {
        let mut goal = trimmed;
        loop {
            let earlier = conversation.lock().await.clone();
            let runtime = AgentRuntime::new(
                platform.clone(),
                planner.clone(),
                audit.clone(),
                kill_switch.clone(),
                approvals.clone(),
            )
            .in_conversation(earlier, steering.clone());
            let result = runtime
                .run_goal(config.clone(), goal.clone(), |ev| {
                    if let SessionEvent::OverlayUpdated {
                        ref annotations,
                        ref message,
                    } = ev
                    {
                        sync_overlay_window(&app_handle, annotations, message.as_deref());
                    }
                    let _ = app_handle.emit("opendive://session-event", ev);
                })
                .await;

            let answer = result.unwrap_or_else(|err| err);
            let mut turns = conversation.lock().await;
            for (from_user, text) in [(true, goal), (false, answer)] {
                turns.push(models::Turn { from_user, text: text.chars().take(600).collect() });
            }
            let extra = turns.len().saturating_sub(REMEMBERED_TURNS);
            turns.drain(..extra);
            drop(turns);

            // Written in the last instant of the task: it becomes the next request.
            let mut running = running_flag.lock().await;
            let late = steering.take();
            if late.is_empty() || kill_switch.is_tripped() {
                *running = false;
                break;
            }
            goal = late.join("\n");
        }
        // The next request usually comes right after this one.
        providers::prepare(&claude, &config).await;
    });

    Ok(())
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

fn sync_overlay_window(
    app: &AppHandle,
    annotations: &[OverlayAnnotation],
    message: Option<&str>,
) {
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
    };

    tauri::Builder::default()
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state == tauri_plugin_global_shortcut::ShortcutState::Pressed {
                        let key_str = shortcut.into_string().to_lowercase();
                        if key_str.contains("escape") {
                            let state = app.state::<AppState>();
                            state.kill_switch.trip();
                            let pending = state.pending_approvals.clone();
                            tauri::async_runtime::spawn(async move {
                                let mut map = pending.lock().await;
                                for (_, tx) in map.drain() {
                                    let _ = tx.send(false);
                                }
                            });
                            let _ = app.emit(
                                "opendive://session-event",
                                SessionEvent::Stopped {
                                    reason: "Parei.".to_string(),
                                },
                            );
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
            #[cfg(target_os = "macos")]
            placement::watch_mouse(app.handle().clone());
            // Configure transparent overlay window to always be click-through
            #[cfg(not(target_os = "linux"))]
            if let Some(overlay) = app.get_webview_window("overlay") {
                let _ = overlay.set_ignore_cursor_events(true);
            }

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
