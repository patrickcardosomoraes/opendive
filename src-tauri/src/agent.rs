use crate::macos::PlatformController;
use crate::models::{
    AgentAction, AppConfig, ApprovalRequest, SessionEvent,
};
use crate::providers::ModelPlanner;
use crate::safety::{
    audit_text, check_app_blocklist, describe_action, evaluate_action_in_context,
    has_blocked_window_on_screen, scan_for_prompt_injection, AuditLogger, KillSwitch, SafetyVerdict,
};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{oneshot, Mutex};
use uuid::Uuid;

pub type ApprovalMap = Arc<Mutex<HashMap<String, oneshot::Sender<bool>>>>;

/// Every way out of `run_goal` must emit a final event: the window shows the task as running
/// until one arrives.
fn fail(emit: &mut impl FnMut(SessionEvent), err: String) -> String {
    emit(SessionEvent::Error {
        message: err.clone(),
    });
    err
}

pub struct AgentRuntime {
    pub platform: Arc<dyn PlatformController>,
    pub planner: Arc<dyn ModelPlanner>,
    pub audit: AuditLogger,
    pub kill_switch: KillSwitch,
    pub pending_approvals: ApprovalMap,
}

impl AgentRuntime {
    pub fn new(
        platform: Arc<dyn PlatformController>,
        planner: Arc<dyn ModelPlanner>,
        audit: AuditLogger,
        kill_switch: KillSwitch,
        pending_approvals: ApprovalMap,
    ) -> Self {
        Self {
            platform,
            planner,
            audit,
            kill_switch,
            pending_approvals,
        }
    }

    pub async fn run_goal<F>(
        &self,
        config: AppConfig,
        goal: String,
        mut emit: F,
    ) -> Result<String, String>
    where
        F: FnMut(SessionEvent) + Send,
    {
        self.kill_switch.reset();
        let session_id = Uuid::new_v4().to_string();
        let provider_name = config
            .providers
            .iter()
            .find(|p| p.id == config.active_provider_id)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| config.active_provider_id.clone());

        emit(SessionEvent::Started {
            session_id,
            goal: goal.clone(),
            mode: config.mode,
            provider_name: provider_name.clone(),
        });

        let mut history: Vec<String> = Vec::new();
        let max_steps = config.safety.max_steps_per_task.clamp(1, 40);

        for step in 1..=max_steps {
            if self.kill_switch.is_tripped() {
                let reason = "Você parou a tarefa.".to_string();
                emit(SessionEvent::Stopped {
                    reason: reason.clone(),
                });
                return Ok(reason);
            }

            if !self.platform.can_see_screen() {
                let reason = "Ainda não consigo ver a tela. Libere a Gravação de Tela para o OpenDive no macOS e reabra o app.";
                return Err(fail(&mut emit, reason.to_string()));
            }

            // Look at names and controls first, without a picture, to apply the privacy blocklist.
            // Then look again with the picture and check once more: the front app may have changed
            // in between, and nothing may reach the model before the second check.
            let mut context = match self.platform.capture_context(false, 45).await {
                Ok(ctx) => ctx,
                Err(err) => return Err(fail(&mut emit, err)),
            };
            let mut block_reason = check_app_blocklist(&context, &config.safety);
            if block_reason.is_none() && !has_blocked_window_on_screen(&context, &config.safety) {
                context = match self.platform.capture_context(true, 45).await {
                    Ok(ctx) => ctx,
                    Err(err) => return Err(fail(&mut emit, err)),
                };
                block_reason = check_app_blocklist(&context, &config.safety);
                if has_blocked_window_on_screen(&context, &config.safety) {
                    context.screenshot_base64 = None;
                    context.screenshot_mime = None;
                }
            }
            if let Some(block_reason) = block_reason {
                self.audit.record(
                    &provider_name,
                    config.mode,
                    &context.active_app,
                    &block_reason,
                    "blocked_privacy",
                    Some("privacy_blocklist".to_string()),
                );
                emit(SessionEvent::Blocked {
                    reason: block_reason.clone(),
                });
                return Ok(block_reason);
            }
            let picture_withheld = has_blocked_window_on_screen(&context, &config.safety);
            let injection_warnings = if config.safety.scan_prompt_injection {
                scan_for_prompt_injection(&context)
            } else {
                Vec::new()
            };

            emit(SessionEvent::Perceived {
                step,
                active_app: context.active_app.clone(),
                window_title: context.window_title.clone(),
                elements_count: context.elements.len(),
                injection_warnings: injection_warnings.clone(),
                picture_withheld,
            });

            if self.kill_switch.is_tripped() {
                let reason = "Você parou a tarefa.".to_string();
                emit(SessionEvent::Stopped {
                    reason: reason.clone(),
                });
                return Ok(reason);
            }

            let plan_res = tokio::select! {
                _ = self.kill_switch.cancelled() => {
                    let reason = "Você parou a tarefa.".to_string();
                    emit(SessionEvent::Stopped {
                        reason: reason.clone(),
                    });
                    return Ok(reason);
                }
                res = self.planner.plan_next_action(&config, &goal, step, &history, &context) => res,
            };

            let (plan, used_provider) = match plan_res {
                Ok(res) => res,
                Err(err) => {
                    self.audit.record(
                        &provider_name,
                        config.mode,
                        &context.active_app,
                        &err,
                        "provider_error",
                        None,
                    );
                    emit(SessionEvent::Error {
                        message: err.clone(),
                    });
                    return Err(err);
                }
            };

            let action_summary = describe_action(&plan.action);
            let audit_summary = audit_text(&plan.action);
            emit(SessionEvent::Planned {
                step,
                thought: plan.thought.clone(),
                action_summary: action_summary.clone(),
                action: plan.action.clone(),
            });

            // Evaluate safety policy before touching the OS
            let verdict = evaluate_action_in_context(&plan.action, config.mode, &config.safety, &context, !injection_warnings.is_empty());
            match verdict {
                SafetyVerdict::Block { reason } => {
                    self.audit.record(
                        &used_provider,
                        config.mode,
                        &context.active_app,
                        &audit_summary,
                        "blocked_safety",
                        Some(reason.clone()),
                    );
                    emit(SessionEvent::Blocked {
                        reason: reason.clone(),
                    });
                    return Ok(reason);
                }
                SafetyVerdict::RequireApproval { risk_level, reason } => {
                    let request_id = Uuid::new_v4().to_string();
                    let (tx, rx) = oneshot::channel();
                    self.pending_approvals
                        .lock()
                        .await
                        .insert(request_id.clone(), tx);

                    emit(SessionEvent::ApprovalNeeded {
                        request: ApprovalRequest {
                            request_id: request_id.clone(),
                            reason: reason.clone(),
                            risk_level,
                            action_summary: action_summary.clone(),
                            action: plan.action.clone(),
                        },
                    });

                    let approved = rx.await.unwrap_or(false);
                    if !approved || self.kill_switch.is_tripped() {
                        let stop_msg = format!("Você não autorizou: {action_summary}");
                        self.audit.record(
                            &used_provider,
                            config.mode,
                            &context.active_app,
                            &audit_summary,
                            "rejected_by_user",
                            Some(reason),
                        );
                        emit(SessionEvent::Stopped {
                            reason: stop_msg.clone(),
                        });
                        return Ok(stop_msg);
                    }
                }
                SafetyVerdict::Allow => {}
            }

            // Handle terminal and overlay-specific actions cleanly
            match &plan.action {
                AgentAction::Done { summary } => {
                    self.audit.record(
                        &used_provider,
                        config.mode,
                        &context.active_app,
                        summary,
                        "completed",
                        None,
                    );
                    emit(SessionEvent::Completed {
                        summary: summary.clone(),
                        steps: step,
                    });
                    return Ok(summary.clone());
                }
                AgentAction::AskUser { question } => {
                    self.audit.record(
                        &used_provider,
                        config.mode,
                        &context.active_app,
                        question,
                        "awaiting_user_input",
                        None,
                    );
                    emit(SessionEvent::Completed {
                        summary: question.clone(),
                        steps: step,
                    });
                    return Ok(question.clone());
                }
                AgentAction::AnnotateOverlay {
                    annotations,
                    message,
                } => {
                    emit(SessionEvent::OverlayUpdated {
                        annotations: annotations.clone(),
                        message: Some(message.clone()),
                    });
                    self.audit.record(
                        &used_provider,
                        config.mode,
                        &context.active_app,
                        &audit_summary,
                        "overlay_drawn",
                        None,
                    );
                    emit(SessionEvent::Executed {
                        step,
                        action_summary: action_summary.clone(),
                        output: message.clone(),
                    });
                    // In Guide Mode, drawing visual guidance completes the turn so user can follow along
                    if config.mode == crate::models::AgentMode::Guide {
                        emit(SessionEvent::Completed {
                            summary: message.clone(),
                            steps: step,
                        });
                        return Ok(message.clone());
                    }
                    history.push(format!("Step {step}: {action_summary} -> OK"));
                }
                AgentAction::ClearOverlay => {
                    emit(SessionEvent::OverlayUpdated {
                        annotations: Vec::new(),
                        message: None,
                    });
                    emit(SessionEvent::Executed {
                        step,
                        action_summary: action_summary.clone(),
                        output: "Overlay limpo.".to_string(),
                    });
                    history.push(format!("Step {step}: Overlay cleared"));
                }
                other => {
                    if self.kill_switch.is_tripped() {
                        let reason = "Você parou antes de eu agir.".to_string();
                        emit(SessionEvent::Stopped {
                            reason: reason.clone(),
                        });
                        return Ok(reason);
                    }
                    // Dropping the future also ends the command it was running.
                    let result = tokio::select! {
                        _ = self.kill_switch.cancelled() => {
                            let reason = "Você parou no meio da ação.".to_string();
                            self.audit.record(
                                &used_provider,
                                config.mode,
                                &context.active_app,
                                &audit_summary,
                                "stopped_by_user",
                                None,
                            );
                            emit(SessionEvent::Stopped {
                                reason: reason.clone(),
                            });
                            return Ok(reason);
                        }
                        res = self.platform.execute_action(other) => res,
                    };
                    let output = match result {
                        Ok(output) => output,
                        Err(err) => {
                            self.audit.record(
                                &used_provider,
                                config.mode,
                                &context.active_app,
                                &audit_summary,
                                "action_error",
                                None,
                            );
                            return Err(fail(&mut emit, err));
                        }
                    };
                    let risk_flag = if injection_warnings.is_empty() {
                        None
                    } else {
                        Some("prompt_injection_warning_present".to_string())
                    };
                    self.audit.record(
                        &used_provider,
                        config.mode,
                        &context.active_app,
                        &audit_summary,
                        "executed",
                        risk_flag,
                    );
                    emit(SessionEvent::Executed {
                        step,
                        action_summary: action_summary.clone(),
                        output: output.clone(),
                    });
                    history.push(format!("Step {step}: {action_summary} -> {output}"));
                }
            }

            if config.safety.action_delay_ms > 0 {
                tokio::time::sleep(Duration::from_millis(config.safety.action_delay_ms.min(3000)))
                    .await;
            }
        }

        let msg = format!(
            "Limite de {} passos atingido com segurança. Você pode continuar dando uma nova instrução.",
            max_steps
        );
        emit(SessionEvent::Completed {
            summary: msg.clone(),
            steps: max_steps,
        });
        Ok(msg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::macos::sim::SimulatedMacController;
    use crate::models::{AgentMode, AnnotationShape, ModelPlan, OverlayAnnotation, ScreenContext};
    use async_trait::async_trait;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct ScriptedPlanner {
        plans: Vec<ModelPlan>,
        idx: AtomicUsize,
    }

    #[async_trait]
    impl ModelPlanner for ScriptedPlanner {
        async fn plan_next_action(
            &self,
            _config: &AppConfig,
            _goal: &str,
            _step: u32,
            _history: &[String],
            _context: &ScreenContext,
        ) -> Result<(ModelPlan, String), String> {
            let i = self.idx.fetch_add(1, Ordering::SeqCst);
            let plan = self.plans.get(i).cloned().unwrap_or(ModelPlan {
                thought: "Finalizado".into(),
                confidence: 1.0,
                action: AgentAction::Done {
                    summary: "Concluído".into(),
                },
            });
            Ok((plan, "MockLLM".into()))
        }
    }

    #[tokio::test]
    async fn blocks_immediately_when_sensitive_app_is_active() {
        let dir = tempfile::tempdir().unwrap();
        let sim = Arc::new(SimulatedMacController::new());
        sim.set_active_window("1Password", "Cofre Pessoal");

        let planner = Arc::new(ScriptedPlanner {
            plans: vec![],
            idx: AtomicUsize::new(0),
        });
        let runtime = AgentRuntime::new(
            sim.clone(),
            planner,
            AuditLogger::new(dir.path().join("audit.jsonl")),
            KillSwitch::new(),
            Arc::new(Mutex::new(HashMap::new())),
        );

        let mut events = Vec::new();
        let res = runtime
            .run_goal(AppConfig::default(), "Exportar arquivo".into(), |ev| events.push(ev))
            .await
            .unwrap();

        assert!(res.contains("lista de bloqueio"));
        assert!(events.iter().any(|e| matches!(e, SessionEvent::Blocked { .. })));
        assert!(sim.executed_actions().is_empty());
    }

    fn planner(actions: Vec<AgentAction>) -> Arc<ScriptedPlanner> {
        Arc::new(ScriptedPlanner {
            plans: actions
                .into_iter()
                .map(|action| ModelPlan { thought: "Teste".into(), confidence: 1.0, action })
                .collect(),
            idx: AtomicUsize::new(0),
        })
    }

    fn quick_config() -> AppConfig {
        let mut cfg = AppConfig::default();
        cfg.safety.action_delay_ms = 0;
        cfg
    }

    #[tokio::test]
    async fn takes_no_picture_while_a_blocked_app_is_visible_behind() {
        let dir = tempfile::tempdir().unwrap();
        let sim = Arc::new(SimulatedMacController::new());
        sim.set_background_window("1Password", "Cofre");
        let runtime = AgentRuntime::new(
            sim.clone(),
            planner(vec![]),
            AuditLogger::new(dir.path().join("audit.jsonl")),
            KillSwitch::new(),
            Arc::new(Mutex::new(HashMap::new())),
        );
        let mut withheld = false;
        runtime
            .run_goal(quick_config(), "Oi".into(), |ev| {
                withheld |= matches!(ev, SessionEvent::Perceived { picture_withheld: true, .. });
            })
            .await
            .unwrap();
        assert!(withheld);
        assert_eq!(sim.screenshots_taken(), 0);
    }

    #[tokio::test]
    async fn does_not_start_a_task_without_seeing_the_screen() {
        let dir = tempfile::tempdir().unwrap();
        let sim = Arc::new(SimulatedMacController::with_screen_access(false));
        let runtime = AgentRuntime::new(
            sim.clone(),
            planner(vec![AgentAction::OpenApp { app_name: "Notes".into() }]),
            AuditLogger::new(dir.path().join("audit.jsonl")),
            KillSwitch::new(),
            Arc::new(Mutex::new(HashMap::new())),
        );
        let mut last = None;
        assert!(runtime.run_goal(quick_config(), "Oi".into(), |ev| last = Some(ev)).await.is_err());
        assert!(matches!(last, Some(SessionEvent::Error { message }) if message.contains("Gravação de Tela")));
        assert!(sim.executed_actions().is_empty());
    }

    #[tokio::test]
    async fn show_mode_never_runs_or_offers_a_command() {
        let dir = tempfile::tempdir().unwrap();
        let sim = Arc::new(SimulatedMacController::new());
        let runtime = AgentRuntime::new(
            sim.clone(),
            planner(vec![AgentAction::RunShell { command: "ls".into(), summary: "Listar".into() }]),
            AuditLogger::new(dir.path().join("audit.jsonl")),
            KillSwitch::new(),
            Arc::new(Mutex::new(HashMap::new())),
        );
        let mut cfg = quick_config();
        cfg.mode = AgentMode::Guide;
        let mut asked = false;
        let mut blocked = false;
        runtime
            .run_goal(cfg, "Oi".into(), |ev| {
                asked |= matches!(ev, SessionEvent::ApprovalNeeded { .. });
                blocked |= matches!(ev, SessionEvent::Blocked { .. });
            })
            .await
            .unwrap();
        assert!(blocked && !asked);
        assert!(sim.executed_actions().is_empty());
    }

    /// Behaves like the simulator, but every action fails or hangs.
    struct BrokenMac {
        sim: SimulatedMacController,
        hang: bool,
    }

    #[async_trait]
    impl PlatformController for BrokenMac {
        async fn check_permissions(&self) -> crate::models::PermissionStatus {
            self.sim.check_permissions().await
        }
        async fn open_permission_pane(&self, p: &str) -> Result<(), String> {
            self.sim.open_permission_pane(p).await
        }
        async fn capture_context(&self, s: bool, m: usize) -> Result<ScreenContext, String> {
            self.sim.capture_context(s, m).await
        }
        async fn execute_action(&self, _: &AgentAction) -> Result<String, String> {
            if self.hang {
                std::future::pending::<()>().await;
            }
            Err("Permissão de Acessibilidade pendente".into())
        }
    }

    #[tokio::test]
    async fn failed_action_ends_the_task_with_an_error_event() {
        let dir = tempfile::tempdir().unwrap();
        let audit = AuditLogger::new(dir.path().join("audit.jsonl"));
        let runtime = AgentRuntime::new(
            Arc::new(BrokenMac { sim: SimulatedMacController::new(), hang: false }),
            planner(vec![AgentAction::OpenApp { app_name: "Notes".into() }]),
            audit.clone(),
            KillSwitch::new(),
            Arc::new(Mutex::new(HashMap::new())),
        );
        let mut last = None;
        assert!(runtime.run_goal(quick_config(), "Oi".into(), |ev| last = Some(ev)).await.is_err());
        assert!(matches!(last, Some(SessionEvent::Error { message }) if message.contains("Acessibilidade")));
        assert_eq!(audit.list_recent(1)[0].outcome, "action_error");
    }

    #[tokio::test]
    async fn emergency_stop_interrupts_an_action_already_running() {
        let dir = tempfile::tempdir().unwrap();
        let kill = KillSwitch::new();
        let runtime = AgentRuntime::new(
            Arc::new(BrokenMac { sim: SimulatedMacController::new(), hang: true }),
            planner(vec![AgentAction::OpenApp { app_name: "Notes".into() }]),
            AuditLogger::new(dir.path().join("audit.jsonl")),
            kill.clone(),
            Arc::new(Mutex::new(HashMap::new())),
        );
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(60)).await;
            kill.trip();
        });
        let mut stopped = false;
        let run = runtime.run_goal(quick_config(), "Oi".into(), |ev| {
            stopped |= matches!(ev, SessionEvent::Stopped { .. });
        });
        tokio::time::timeout(Duration::from_secs(2), run).await.expect("não parou").unwrap();
        assert!(stopped);
    }

    #[tokio::test]
    async fn guide_mode_draws_overlay_without_clicking() {
        let dir = tempfile::tempdir().unwrap();
        let sim = Arc::new(SimulatedMacController::new());
        let planner = Arc::new(ScriptedPlanner {
            plans: vec![ModelPlan {
                thought: "Vou circular o botão Export PNG".into(),
                confidence: 0.98,
                action: AgentAction::AnnotateOverlay {
                    annotations: vec![OverlayAnnotation {
                        id: "ann-1".into(),
                        shape: AnnotationShape::Circle,
                        x: 1210.0,
                        y: 690.0,
                        width: Some(184.0),
                        height: Some(36.0),
                        label: "Clique em Export PNG".into(),
                        color: Some("#10b981".into()),
                        step_number: Some(1),
                    }],
                    message: "Destaquei o botão Export PNG na sua tela.".into(),
                },
            }],
            idx: AtomicUsize::new(0),
        });

        let mut cfg = AppConfig::default();
        cfg.mode = AgentMode::Guide;
        cfg.safety.action_delay_ms = 0;

        let runtime = AgentRuntime::new(
            sim.clone(),
            planner,
            AuditLogger::new(dir.path().join("audit.jsonl")),
            KillSwitch::new(),
            Arc::new(Mutex::new(HashMap::new())),
        );

        let mut saw_overlay = false;
        runtime
            .run_goal(cfg, "Onde fica o botão Export?".into(), |ev| {
                if matches!(ev, SessionEvent::OverlayUpdated { .. }) {
                    saw_overlay = true;
                }
            })
            .await
            .unwrap();

        assert!(saw_overlay);
        assert!(sim.executed_actions().is_empty());
    }

    #[tokio::test]
    async fn pauses_and_executes_when_user_approves_shell_command() {
        let dir = tempfile::tempdir().unwrap();
        let sim = Arc::new(SimulatedMacController::new());
        let approvals: ApprovalMap = Arc::new(Mutex::new(HashMap::new()));

        let planner = Arc::new(ScriptedPlanner {
            plans: vec![
                ModelPlan {
                    thought: "Rodar comando no terminal".into(),
                    confidence: 0.91,
                    action: AgentAction::RunShell {
                        command: "ls ~/Desktop".into(),
                        summary: "Listar Desktop".into(),
                    },
                },
                ModelPlan {
                    thought: "Pronto".into(),
                    confidence: 1.0,
                    action: AgentAction::Done {
                        summary: "Listei os arquivos".into(),
                    },
                },
            ],
            idx: AtomicUsize::new(0),
        });

        let mut cfg = AppConfig::default();
        cfg.mode = AgentMode::Copilot;
        cfg.safety.action_delay_ms = 0;

        let runtime = AgentRuntime::new(
            sim.clone(),
            planner,
            AuditLogger::new(dir.path().join("audit.jsonl")),
            KillSwitch::new(),
            approvals.clone(),
        );

        let approvals_bg = approvals.clone();
        let task = tokio::spawn(async move {
            runtime
                .run_goal(cfg, "Liste minha mesa".into(), move |ev| {
                    if let SessionEvent::ApprovalNeeded { request } = ev {
                        let map = approvals_bg.clone();
                        tokio::spawn(async move {
                            if let Some(tx) = map.lock().await.remove(&request.request_id) {
                                let _ = tx.send(true);
                            }
                        });
                    }
                })
                .await
        });

        let summary = task.await.unwrap().unwrap();
        assert_eq!(summary, "Listei os arquivos");
        assert_eq!(sim.executed_actions().len(), 1);
    }
}
