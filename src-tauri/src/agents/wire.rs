//! What `opendive-mcp` and the open app say to each other: one line of JSON each way.
//! There is no way to say "approve", to change a rule or to ask for the history.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Only the person who is logged in can open what is in here.
pub fn folder() -> PathBuf {
    dirs::data_local_dir().unwrap_or_else(|| PathBuf::from(".")).join("opendive").join("agents")
}

pub const SOCKET: &str = "app.sock";
pub const LONGEST_LINE: u64 = 64 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    /// What the program calls itself. A label, not a proof.
    pub name: String,
    /// Created by the app when the person says yes to this agent.
    pub key: Option<String>,
    pub ask: Ask,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
pub enum Ask {
    SeeScreen {},
    ShowOnScreen { marks: Vec<Mark> },
    RunTask { goal: String, mode: Mode },
    /// Answers at once, or as soon as something changes after `seen`, or when `wait_ms` is over.
    TaskStatus { task_id: Option<String>, seen: Option<u64>, wait_ms: u64 },
    Stop { task_id: Option<String> },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mark {
    pub button: String,
    pub text: String,
}

/// Acting alone is only for the person to choose, so it has no name here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Show,
    DoWithMe,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Reply {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_key: Option<String>,
    pub outcome: Outcome,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Outcome {
    Screen { app: String, buttons: Vec<String> },
    Shown { marked: Vec<String>, not_found: Vec<String> },
    Task(Report),
    No { why: Why, message: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// A question about this agent is on the screen of the person. Asking again later is fine.
    WaitingForPerson,
    Refused,
    Busy,
    Protected,
    Unknown,
    Invalid,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub task_id: String,
    pub state: State,
    pub mode: Mode,
    pub steps: u32,
    /// The current step.
    pub doing: String,
    /// The answer of the person to each approval, in order.
    pub approvals: Vec<Approval>,
    pub result: Option<String>,
    /// Grows with each change, to wait for the next one.
    pub version: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Working,
    WaitingForPerson,
    /// It ended with a question, which the person answers in OpenDive.
    AskedPerson,
    Done,
    Stopped,
    /// A protected app was in front.
    Protected,
    Failed,
}

impl State {
    pub fn is_over(self) -> bool {
        !matches!(self, State::Working | State::WaitingForPerson)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Approval {
    Authorized,
    NotAuthorized,
}
