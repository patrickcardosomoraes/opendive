pub mod agent;
pub mod config;
pub mod macos;
pub mod models;
pub mod providers;
pub mod safety;

use agent::{AgentRuntime, ApprovalMap};
use config::ConfigStore;
use macos::{create_platform_controller, PlatformController};
use models::{
    AppConfig, AuditEntry, CliBridgeStatus, OverlayAnnotation, PermissionStatus, ScreenContext,
    SessionEvent,
};
use providers::cli_bridges::detect_all_cli_bridges;
use providers::MultiLlmRouter;
use safety::{AuditLogger, KillSwitch};
use std::collections::HashMap;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::Mutex;

const STOP_SHORTCUT: &str = "CommandOrControl+Shift+Escape";

pub struct AppState {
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

#[tauri::command]
async fn check_permissions(
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<PermissionStatus, String> {
    use tauri_plugin_global_shortcut::GlobalShortcutExt;
    let mut status = state.platform.check_permissions().await;
    status.emergency_shortcut = app.global_shortcut().is_registered(STOP_SHORTCUT);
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

#[tauri::command]
async fn detect_cli_bridges() -> Result<Vec<CliBridgeStatus>, String> {
    Ok(detect_all_cli_bridges().await)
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
            reason: "Você parou a tarefa.".to_string(),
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

    {
        let mut running = state.is_running.lock().await;
        if *running {
            return Err("Já existe uma tarefa em execução. Pare a atual primeiro.".to_string());
        }
        *running = true;
    }

    let config = state.config_store.load();
    let runtime = AgentRuntime::new(
        state.platform.clone(),
        Arc::new(MultiLlmRouter::new(state.config_store.clone())),
        state.audit.clone(),
        state.kill_switch.clone(),
        state.pending_approvals.clone(),
    );
    let running_flag = state.is_running.clone();
    let app_handle = app.clone();

    tokio::spawn(async move {
        let _ = runtime
            .run_goal(config, trimmed, |ev| {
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

        let mut flag = running_flag.lock().await;
        *flag = false;
    });

    Ok(())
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
                                    reason: "Você parou a tarefa.".to_string(),
                                },
                            );
                        } else if let Some(main_win) = app.get_webview_window("main") {
                            let _ = main_win.show();
                            let _ = main_win.unminimize();
                            let _ = main_win.set_focus();
                            let _ = main_win.emit("opendive://focus-command-bar", ());
                        }
                    }
                })
                .build(),
        )
        .manage(state)
        .setup(|app| {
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
            check_permissions,
            reopen_app,
            open_permission_settings,
            detect_cli_bridges,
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
                    let _ = main_win.show();
                    let _ = main_win.set_focus();
                }
            }
        });
}
