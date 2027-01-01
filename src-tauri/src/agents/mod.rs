//! Other programs asking OpenDive for things: the orbe, Claude Code, Codex.
//! They come in through a socket of this Mac, and what they can ask is the whole of [`wire::Ask`].
//! Approvals, rules, the blocklist and the emergency stop stay on this side.

pub mod socket;
pub mod tasks;
pub mod wire;

use crate::models::{AgentMode, AnnotationShape, AppConfig, OverlayAnnotation, ScreenContext, Turn};
use crate::providers::jev::buttons_of;
use crate::safety::check_app_blocklist;
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tasks::Tasks;
use tokio::sync::Notify;
use uuid::Uuid;
use wire::{Ask, Mark, Mode, Outcome, Reply, Request, Why};

/// An agent waits this long for an answer. Clients give up on a tool after a minute.
const PATIENCE: Duration = Duration::from_secs(45);
/// After a no, no other program gets to ask the person for a while, whatever name it uses.
const QUIET_AFTER_NO: Duration = Duration::from_secs(5 * 60);
/// The person said yes after the program had stopped waiting: it can still come back for its key.
const KEY_WAITS: Duration = Duration::from_secs(10 * 60);
const LONGEST_GOAL: usize = 2000;
const LONGEST_TEXT: usize = 80;
const MOST_MARKS: usize = 6;
const MOST_BUTTONS: usize = 60;

const NO_GOAL: &str = "Diga o que fazer, em até 2000 caracteres.";
const BUSY: &str = "O OpenDive está ocupado com outra tarefa. Espere ela terminar e peça de novo.";
const PROTECTED: &str = "O app que está na frente é protegido. O OpenDive não olha para ele.";

/// What the open app does for the agents. Nothing here approves, and nothing here changes a rule.
#[async_trait]
pub trait House: Send + Sync {
    fn config(&self) -> AppConfig;
    /// Puts the question in front of the person. Their answer comes back through [`Agents::answer`].
    fn knock(&self, knock: Knock);
    async fn is_busy(&self) -> bool;
    async fn look(&self) -> Result<ScreenContext, String>;
    /// Starts the task and comes back at once. False when something else is running.
    async fn start(&self, job: Job) -> bool;
    /// False when something else is running.
    async fn show(&self, agent: &str, marks: Vec<OverlayAnnotation>) -> bool;
    fn halt(&self);
    fn note(&self, agent: &str, app: &str, summary: &str, outcome: &str);
}

#[derive(Debug, Clone)]
pub struct Job {
    pub task_id: String,
    pub agent: String,
    pub goal: String,
    pub config: AppConfig,
}

/// A question for the person: a new agent, or one that had its task stopped by them.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Knock {
    pub id: String,
    pub name: String,
    /// It is connected already, and the person stopped its last task.
    pub again: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Agent {
    id: String,
    name: String,
    key: String,
    since: DateTime<Utc>,
    last_seen: Option<DateTime<Utc>>,
    /// Stopped by the person: waits for a yes before the next request.
    #[serde(default)]
    paused: bool,
}

/// What the settings show. The key never goes to the window.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentCard {
    pub id: String,
    pub name: String,
    pub since: DateTime<Utc>,
    pub last_seen: Option<DateTime<Utc>>,
    pub paused: bool,
}

#[derive(Default)]
struct Door {
    agents: Vec<Agent>,
    knock: Option<Knock>,
    quiet_since: Option<Instant>,
    /// The name of who just got a yes, and when.
    welcome: Option<(String, Instant)>,
}

pub struct Agents {
    folder: PathBuf,
    door: Mutex<Door>,
    answered: Notify,
    pub tasks: Tasks,
    patience: Duration,
}

/// Who is asking, already past the door.
struct Guest {
    id: String,
    name: String,
    new_key: Option<String>,
}

fn no(why: Why, message: impl Into<String>) -> Outcome {
    Outcome::No { why, message: message.into() }
}

/// The name goes into sentences for the person to read: letters, digits and little else.
fn label(name: &str) -> String {
    match name.trim().to_lowercase().as_str() {
        "claude-code" => return "Claude Code".into(),
        "codex-mcp-client" | "codex" => return "Codex".into(),
        "orbe" => return "orbe".into(),
        _ => {}
    }
    let plain: String = name.chars().map(|c| if c.is_alphanumeric() || "-_.".contains(c) { c } else { ' ' }).collect();
    let short: String = plain.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(32).collect();
    if short.trim().is_empty() { "programa sem nome".into() } else { short.trim().to_string() }
}

/// One line, without control characters.
fn plain(text: &str, longest: usize) -> String {
    let text: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(longest).collect()
}

/// An agent never gets more than the person chose, and never acts alone. Every kind of question to the
/// person is on, also when they turned it off for their own requests.
pub fn rules_for_agents(mut config: AppConfig, asked: Mode) -> AppConfig {
    config.mode = match (config.mode, asked) {
        (AgentMode::Guide, _) | (_, Mode::Show) => AgentMode::Guide,
        _ => AgentMode::Copilot,
    };
    config.safety.require_approval_for_shell = true;
    config.safety.require_approval_for_destructive = true;
    config.safety.require_approval_for_external_send = true;
    config.safety.scan_prompt_injection = true;
    config
}

impl Agents {
    pub fn new(folder: PathBuf) -> Self {
        let agents = fs::read_to_string(folder.join("agents.json"))
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        Self {
            folder,
            door: Mutex::new(Door { agents, ..Default::default() }),
            answered: Notify::new(),
            tasks: Tasks::default(),
            patience: PATIENCE,
        }
    }

    fn save(&self, door: &Door) {
        if let Err(err) = self.write(door) {
            eprintln!("[OpenDive] Não consegui guardar os agentes: {err}");
        }
    }

    fn write(&self, door: &Door) -> std::io::Result<()> {
        socket::private_folder(&self.folder)?;
        let fresh = self.folder.join("agents.json.new");
        let _ = fs::remove_file(&fresh);
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut file = fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&fresh)?;
        file.write_all(serde_json::to_string_pretty(&door.agents)?.as_bytes())?;
        fs::rename(fresh, self.folder.join("agents.json"))
    }

    pub fn list(&self) -> Vec<AgentCard> {
        let door = self.door.lock().unwrap();
        let card = |a: &Agent| AgentCard {
            id: a.id.clone(),
            name: a.name.clone(),
            since: a.since,
            last_seen: a.last_seen,
            paused: a.paused,
        };
        door.agents.iter().map(card).collect()
    }

    pub fn knocking(&self) -> Option<Knock> {
        self.door.lock().unwrap().knock.clone()
    }

    /// The answer of the person, given in the window of OpenDive.
    pub fn answer(&self, knock_id: &str, yes: bool) {
        let mut door = self.door.lock().unwrap();
        let Some(knock) = door.knock.take_if(|k| k.id == knock_id) else { return };
        if !yes {
            door.quiet_since = Some(Instant::now());
        } else if knock.again {
            for agent in door.agents.iter_mut().filter(|a| a.name == knock.name) {
                agent.paused = false;
            }
        } else {
            door.agents.retain(|a| a.name != knock.name);
            door.agents.push(Agent {
                id: Uuid::new_v4().to_string(),
                name: knock.name.clone(),
                key: format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple()),
                since: Utc::now(),
                last_seen: None,
                paused: false,
            });
            door.welcome = Some((knock.name, Instant::now()));
            door.quiet_since = None;
        }
        self.save(&door);
        drop(door);
        self.answered.notify_waiters();
    }

    /// Its next request is that of a stranger.
    pub fn disconnect(&self, id: &str) {
        let mut door = self.door.lock().unwrap();
        let gone = door.agents.iter().find(|a| a.id == id).map(|a| a.name.clone());
        door.agents.retain(|a| a.id != id);
        door.welcome.take_if(|(name, _)| Some(&*name) == gone.as_ref());
        self.save(&door);
    }

    /// The person is answering what a task of an agent asked. It goes on under the same name and rules.
    pub fn resume(&self, config: AppConfig, goal: &str) -> Option<(Job, Vec<Turn>)> {
        let old = self.tasks.resume()?;
        let door = self.door.lock().unwrap();
        // Disconnected in the meantime: what the person writes is theirs alone.
        let Some(agent) = door.agents.iter().find(|a| a.id == old.agent_id).map(|a| a.name.clone()) else {
            self.tasks.forget(&old.task_id);
            return None;
        };
        Some((Job { task_id: old.task_id, agent, goal: goal.into(), config: rules_for_agents(config, old.mode) }, old.turns))
    }

    /// The person stopped what this agent was doing.
    pub fn pause_running(&self) {
        let Some(agent) = self.tasks.running_agent() else { return };
        let mut door = self.door.lock().unwrap();
        for a in door.agents.iter_mut().filter(|a| a.id == agent) {
            a.paused = true;
        }
        self.save(&door);
    }

    /// Lets a known agent in. Otherwise asks the person, and waits for the answer.
    async fn enter(&self, house: &dyn House, name: &str, key: Option<&str>, acts: bool) -> Result<Guest, Outcome> {
        let said = label(name);
        let deadline = tokio::time::Instant::now() + self.patience;
        let mut asked = false;
        loop {
            let answered = self.answered.notified();
            tokio::pin!(answered);
            // From here on, no answer is missed.
            answered.as_mut().enable();
            let busy = house.is_busy().await;
            let knock = {
                let mut door = self.door.lock().unwrap();
                let welcome = door.welcome.as_ref().is_some_and(|(n, at)| *n == said && at.elapsed() < KEY_WAITS);
                let known = door.agents.iter_mut().find(|a| key == Some(a.key.as_str()) || (welcome && a.name == said));
                let (who, again) = match known {
                    Some(agent) if !agent.paused || !acts => {
                        agent.last_seen = Some(Utc::now());
                        let new_key = (key != Some(agent.key.as_str())).then(|| agent.key.clone());
                        let guest = Guest { id: agent.id.clone(), name: agent.name.clone(), new_key };
                        // It has its key: from now on the name alone opens nothing.
                        if guest.new_key.is_none() {
                            door.welcome.take_if(|(name, _)| *name == guest.name);
                        }
                        self.save(&door);
                        return Ok(guest);
                    }
                    Some(agent) => (agent.name.clone(), true),
                    None => (said.clone(), false),
                };
                match &door.knock {
                    Some(open) if open.name == who && open.again == again => None,
                    Some(_) => return Err(no(Why::Busy, "O OpenDive já está esperando a pessoa responder sobre outro programa.")),
                    None if asked || door.quiet_since.is_some_and(|at| at.elapsed() < QUIET_AFTER_NO) => {
                        return Err(no(Why::Refused, "A pessoa não autorizou. Não insista: ela pode mudar de ideia quando quiser."));
                    }
                    // While a task runs, nothing that it does may fall on the card.
                    None if busy => return Err(no(Why::Busy, BUSY)),
                    None => {
                        let knock = Knock { id: Uuid::new_v4().to_string(), name: who, again };
                        door.knock = Some(knock.clone());
                        Some(knock)
                    }
                }
            };
            asked = true;
            if let Some(knock) = knock {
                house.knock(knock);
            }
            if tokio::time::timeout_at(deadline, answered).await.is_err() {
                return Err(no(
                    Why::WaitingForPerson,
                    "O OpenDive perguntou à pessoa se este programa pode usar o Mac. Peça para ela responder na barra do OpenDive e chame de novo.",
                ));
            }
        }
    }

    pub async fn serve(&self, house: &dyn House, request: Request) -> Reply {
        let acts = !matches!(request.ask, Ask::TaskStatus { .. } | Ask::Stop { .. });
        let guest = match self.enter(house, &request.name, request.key.as_deref(), acts).await {
            Ok(guest) => guest,
            Err(outcome) => return Reply { new_key: None, outcome },
        };
        let outcome = match request.ask {
            Ask::SeeScreen {} => self.see_screen(house, &guest).await,
            Ask::ShowOnScreen { marks } => self.show_on_screen(house, &guest, marks).await,
            Ask::RunTask { goal, mode } => self.run_task(house, &guest, &goal, mode).await,
            Ask::TaskStatus { task_id, seen, wait_ms } => {
                let wait = Duration::from_millis(wait_ms).min(self.patience);
                self.status(&guest, task_id.as_deref(), seen, wait).await
            }
            Ask::Stop { task_id } => self.stop(house, &guest, task_id.as_deref()).await,
        };
        Reply { new_key: guest.new_key, outcome }
    }

    /// The app in front and the names of its buttons. No picture, title, text or value.
    async fn see_screen(&self, house: &dyn House, guest: &Guest) -> Outcome {
        let screen = match self.allowed_screen(house, guest).await {
            Ok(screen) => screen,
            Err(no) => return no,
        };
        let buttons = buttons_of(&screen).iter().take(MOST_BUTTONS).map(|b| plain(&b.title, LONGEST_TEXT)).collect();
        house.note(&guest.name, &screen.active_app, "Viu os nomes dos botões", "executed");
        Outcome::Screen { app: screen.active_app, buttons }
    }

    async fn allowed_screen(&self, house: &dyn House, guest: &Guest) -> Result<ScreenContext, Outcome> {
        let screen = house.look().await.map_err(|err| no(Why::Failed, err))?;
        if let Some(reason) = check_app_blocklist(&screen, &house.config().safety) {
            house.note(&guest.name, &screen.active_app, &reason, "blocked_privacy");
            return Err(no(Why::Protected, PROTECTED));
        }
        Ok(screen)
    }

    /// By the names that `see_screen` gives: an agent never sends coordinates.
    async fn show_on_screen(&self, house: &dyn House, guest: &Guest, marks: Vec<Mark>) -> Outcome {
        if marks.is_empty() || marks.len() > MOST_MARKS {
            return no(Why::Invalid, format!("Mande de 1 a {MOST_MARKS} marcações."));
        }
        let screen = match self.allowed_screen(house, guest).await {
            Ok(screen) => screen,
            Err(no) => return no,
        };
        let buttons = buttons_of(&screen);
        let (mut drawn, mut marked, mut not_found) = (Vec::new(), Vec::new(), Vec::new());
        for mark in marks {
            let wanted = plain(&mark.button, LONGEST_TEXT);
            let Some(found) = buttons.iter().find(|b| plain(&b.title, LONGEST_TEXT).eq_ignore_ascii_case(&wanted)) else {
                not_found.push(wanted);
                continue;
            };
            drawn.push(OverlayAnnotation {
                id: format!("mcp-{}", drawn.len() + 1),
                shape: AnnotationShape::Box,
                x: found.bounds.x,
                y: found.bounds.y,
                width: Some(found.bounds.width),
                height: Some(found.bounds.height),
                label: plain(&mark.text, LONGEST_TEXT),
                color: None,
                step_number: None,
            });
            marked.push(wanted);
        }
        if drawn.len() > 1 {
            drawn.iter_mut().zip(1..).for_each(|(mark, number)| mark.step_number = Some(number));
        }
        if !drawn.is_empty() && !house.show(&guest.name, drawn).await {
            return no(Why::Busy, BUSY);
        }
        if !marked.is_empty() {
            house.note(&guest.name, &screen.active_app, &format!("Marcou na tela: {}", marked.join(", ")), "overlay_drawn");
        }
        Outcome::Shown { marked, not_found }
    }

    async fn run_task(&self, house: &dyn House, guest: &Guest, goal: &str, mode: Mode) -> Outcome {
        let goal = goal.trim();
        if goal.is_empty() || goal.chars().count() > LONGEST_GOAL {
            return no(Why::Invalid, NO_GOAL);
        }
        let config = rules_for_agents(house.config(), mode);
        let mode = if config.mode == AgentMode::Guide { Mode::Show } else { Mode::DoWithMe };
        let task_id = self.tasks.add(&guest.id, mode);
        let job = Job { task_id: task_id.clone(), agent: guest.name.clone(), goal: goal.into(), config };
        if !house.start(job).await {
            self.tasks.forget(&task_id);
            return no(Why::Busy, BUSY);
        }
        self.status(guest, Some(&task_id), None, Duration::ZERO).await
    }

    /// Only the tasks that this agent asked for.
    async fn status(&self, guest: &Guest, task_id: Option<&str>, seen: Option<u64>, wait: Duration) -> Outcome {
        match self.tasks.report(&guest.id, task_id, seen, wait).await {
            Some(report) => Outcome::Task(report),
            None => no(Why::Unknown, "Não há tarefa deste programa com esse número."),
        }
    }

    async fn stop(&self, house: &dyn House, guest: &Guest, task_id: Option<&str>) -> Outcome {
        // Never the task of the person, nor that of another agent.
        if self.tasks.is_running(&guest.id, task_id) {
            house.halt();
        }
        self.status(guest, task_id, None, Duration::from_secs(3)).await
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
