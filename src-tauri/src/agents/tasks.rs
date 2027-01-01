//! The last tasks that came from outside, as their agents see them.

use super::wire::{Approval, Mode, Report, State};
use crate::models::{AgentAction, Answer, SessionEvent, Turn};
use std::time::Duration;
use tokio::sync::watch;
use uuid::Uuid;

/// Enough for an agent to come back for a result.
const KEPT: usize = 8;

#[derive(Debug, Clone)]
struct Task {
    agent_id: String,
    report: Report,
    /// How it ended, until the app really lets go of it.
    ending: Option<State>,
    turns: Vec<Turn>,
}

pub struct Resumed {
    pub task_id: String,
    pub agent_id: String,
    pub mode: Mode,
    pub turns: Vec<Turn>,
}

pub struct Tasks {
    all: watch::Sender<Vec<Task>>,
}

impl Default for Tasks {
    fn default() -> Self {
        Self { all: watch::Sender::new(Vec::new()) }
    }
}

fn with_answer(summary: &str, answer: Option<&Answer>) -> String {
    let Some(answer) = answer else { return summary.to_string() };
    let source = if answer.source.is_empty() { String::new() } else { format!("Fonte: {}", answer.source) };
    let parts = [summary, &answer.headline, &answer.detail, &source];
    parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join("\n")
}

impl Tasks {
    pub fn add(&self, agent_id: &str, mode: Mode) -> String {
        let id = Uuid::new_v4().to_string();
        let report = Report {
            task_id: id.clone(),
            state: State::Working,
            mode,
            steps: 0,
            doing: "Começando".into(),
            approvals: Vec::new(),
            result: None,
            version: 1,
        };
        self.all.send_modify(|all| {
            all.push(Task { agent_id: agent_id.into(), report, ending: None, turns: Vec::new() });
            let extra = all.len().saturating_sub(KEPT);
            all.drain(..extra);
        });
        id
    }

    pub fn forget(&self, id: &str) {
        self.all.send_modify(|all| all.retain(|t| t.report.task_id != id));
    }

    fn change(&self, id: &str, change: impl FnOnce(&mut Task)) {
        self.all.send_modify(|all| {
            if let Some(task) = all.iter_mut().find(|t| t.report.task_id == id) {
                change(task);
                task.report.version += 1;
            }
        });
    }

    /// Keeps up with what the window also sees.
    pub fn follow(&self, id: &str, event: &SessionEvent) {
        if matches!(event, SessionEvent::Saying { .. } | SessionEvent::OverlayUpdated { .. }) {
            return;
        }
        self.change(id, |task| {
            let report = &mut task.report;
            if report.state == State::WaitingForPerson {
                // Anything but the action itself means that it did not happen.
                let did = matches!(event, SessionEvent::Executed { .. } | SessionEvent::Failed { .. });
                report.approvals.push(if did { Approval::Authorized } else { Approval::NotAuthorized });
                report.state = State::Working;
            }
            match event {
                SessionEvent::Started { .. } => (task.ending, report.doing) = (None, "Começando".into()),
                SessionEvent::Perceived { .. } => report.doing = "Pensando".into(),
                SessionEvent::Planned { action_summary, action, .. } => {
                    report.doing = action_summary.clone();
                    if matches!(action, AgentAction::AskUser { .. }) {
                        task.ending = Some(State::AskedPerson);
                    }
                }
                SessionEvent::ApprovalNeeded { .. } => {
                    report.state = State::WaitingForPerson;
                    report.doing = "Esperando a pessoa autorizar".into();
                }
                SessionEvent::Executed { step, .. } => report.steps = *step,
                SessionEvent::Completed { summary, answer, .. } => {
                    let asks = task.ending == Some(State::AskedPerson) || summary.trim_end().ends_with('?');
                    task.ending = Some(if asks { State::AskedPerson } else { State::Done });
                    report.result = Some(with_answer(summary, answer.as_ref()));
                }
                // The reason names the app, and that is not for them.
                SessionEvent::Blocked { reason } => {
                    let private = reason.starts_with("Não olhei");
                    task.ending = Some(if private { State::Protected } else { State::Failed });
                    report.result = Some(if private { super::PROTECTED.into() } else { reason.clone() });
                }
                SessionEvent::Stopped { reason } => {
                    task.ending = Some(State::Stopped);
                    report.result = Some(reason.clone());
                }
                SessionEvent::Error { message } => {
                    task.ending = Some(State::Failed);
                    report.result = Some(message.lines().next().unwrap_or_default().into());
                }
                _ => {}
            }
        });
    }

    /// The app let go of it. What was said stays, in case the person still has a question to answer.
    pub fn finish(&self, id: &str, turns: Vec<Turn>) {
        self.change(id, |task| {
            task.report.state = task.ending.unwrap_or(State::Failed);
            task.report.doing = String::new();
            task.turns = turns;
        });
    }

    /// The person is answering the question of the last task: it goes on as the same one.
    pub fn resume(&self) -> Option<Resumed> {
        let last = self.all.borrow().last().filter(|t| t.report.state == State::AskedPerson).cloned()?;
        self.change(&last.report.task_id, |task| {
            task.ending = None;
            task.report.state = State::Working;
            task.report.result = None;
        });
        Some(Resumed { task_id: last.report.task_id, agent_id: last.agent_id, mode: last.report.mode, turns: last.turns })
    }

    pub fn is_running(&self, agent_id: &str, id: Option<&str>) -> bool {
        let mine = |t: &Task| t.agent_id == agent_id && id.is_none_or(|id| t.report.task_id == id);
        self.all.borrow().iter().any(|t| mine(t) && !t.report.state.is_over())
    }

    pub fn running_agent(&self) -> Option<String> {
        self.all.borrow().iter().find(|t| !t.report.state.is_over()).map(|t| t.agent_id.clone())
    }

    /// The task with this id, or the last one of this agent. Waits for a change after `seen`, or for the
    /// end when nothing was seen yet.
    pub async fn report(&self, agent_id: &str, id: Option<&str>, seen: Option<u64>, wait: Duration) -> Option<Report> {
        let mut all = self.all.subscribe();
        let find = |all: &Vec<Task>| {
            all.iter().rfind(|t| t.agent_id == agent_id && id.is_none_or(|id| t.report.task_id == id)).map(|t| t.report.clone())
        };
        let ready = |all: &Vec<Task>| {
            find(all).is_none_or(|r| r.state.is_over() || seen.is_some_and(|seen| r.version != seen))
        };
        let _ = tokio::time::timeout(wait, all.wait_for(ready)).await;
        let report = find(&all.borrow());
        report
    }
}
