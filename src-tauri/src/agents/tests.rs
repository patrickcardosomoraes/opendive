use super::wire::{Approval, Report, State};
use super::*;
use crate::macos::sim::SimulatedMacController;
use crate::macos::PlatformController;
use crate::models::{AgentAction, ApprovalRequest, SessionEvent};
use std::os::unix::fs::PermissionsExt;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;

struct FakeHouse {
    mac: SimulatedMacController,
    config: Mutex<AppConfig>,
    busy: AtomicBool,
    knocks: Mutex<Vec<Knock>>,
    jobs: Mutex<Vec<Job>>,
    shown: Mutex<Vec<OverlayAnnotation>>,
    halts: AtomicU32,
    notes: Mutex<Vec<String>>,
}

#[async_trait]
impl House for FakeHouse {
    fn config(&self) -> AppConfig {
        self.config.lock().unwrap().clone()
    }
    fn knock(&self, knock: Knock) {
        self.knocks.lock().unwrap().push(knock);
    }
    async fn is_busy(&self) -> bool {
        self.busy.load(Ordering::SeqCst)
    }
    async fn look(&self) -> Result<ScreenContext, String> {
        self.mac.capture_context(false, 60).await
    }
    async fn start(&self, job: Job) -> bool {
        if self.busy.swap(true, Ordering::SeqCst) {
            return false;
        }
        self.jobs.lock().unwrap().push(job);
        true
    }
    async fn show(&self, _agent: &str, marks: Vec<OverlayAnnotation>) -> bool {
        if self.busy.load(Ordering::SeqCst) {
            return false;
        }
        *self.shown.lock().unwrap() = marks;
        true
    }
    fn halt(&self) {
        self.halts.fetch_add(1, Ordering::SeqCst);
    }
    fn note(&self, agent: &str, _app: &str, summary: &str, outcome: &str) {
        self.notes.lock().unwrap().push(format!("{agent}: {summary} ({outcome})"));
    }
}

struct Scene {
    dir: tempfile::TempDir,
    agents: Arc<Agents>,
    house: Arc<FakeHouse>,
}

fn scene() -> Scene {
    let dir = tempfile::tempdir().unwrap();
    let mut agents = Agents::new(dir.path().join("agents"));
    agents.patience = Duration::from_millis(150);
    let house = FakeHouse {
        mac: SimulatedMacController::new(),
        config: Default::default(),
        busy: Default::default(),
        knocks: Default::default(),
        jobs: Default::default(),
        shown: Default::default(),
        halts: Default::default(),
        notes: Default::default(),
    };
    Scene { dir, agents: Arc::new(agents), house: Arc::new(house) }
}

impl Scene {
    async fn ask(&self, name: &str, key: Option<&str>, ask: Ask) -> Reply {
        let request = Request { name: name.into(), key: key.map(Into::into), ask };
        self.agents.serve(self.house.as_ref(), request).await
    }

    /// The person says yes, and the agent gets its key.
    async fn connect(&self, name: &str) -> String {
        self.ask(name, None, Ask::SeeScreen {}).await;
        self.answer(true);
        self.ask(name, None, Ask::SeeScreen {}).await.new_key.expect("a key")
    }

    fn answer(&self, yes: bool) {
        let knock = self.agents.knocking().expect("a question for the person");
        self.agents.answer(&knock.id, yes);
    }

    async fn run(&self, name: &str, key: &str) -> Report {
        task(self.ask(name, Some(key), run("abra o Editor de Texto")).await)
    }
}

fn run(goal: &str) -> Ask {
    Ask::RunTask { goal: goal.into(), mode: Mode::DoWithMe }
}

fn status(task_id: &str) -> Ask {
    Ask::TaskStatus { task_id: Some(task_id.into()), seen: None, wait_ms: 0 }
}

fn task(reply: Reply) -> Report {
    match reply.outcome {
        Outcome::Task(report) => report,
        other => panic!("not a task: {other:?}"),
    }
}

fn refused(reply: &Reply) -> Why {
    match &reply.outcome {
        Outcome::No { why, .. } => *why,
        other => panic!("it was let in: {other:?}"),
    }
}

#[tokio::test]
async fn a_stranger_waits_for_the_person_and_only_then_gets_a_key() {
    let s = scene();
    for ask in [Ask::SeeScreen {}, run("abra o Editor de Texto"), status("x"), Ask::Stop { task_id: None }] {
        let reply = s.ask("claude-code", None, ask).await;
        assert_eq!(refused(&reply), Why::WaitingForPerson);
        assert!(reply.new_key.is_none());
    }
    // One question for the person, however many times it asks.
    assert_eq!(s.house.knocks.lock().unwrap().len(), 1);
    assert_eq!(s.agents.knocking().unwrap().name, "Claude Code");
    assert!(s.house.jobs.lock().unwrap().is_empty());

    s.answer(true);
    let reply = s.ask("claude-code", None, Ask::SeeScreen {}).await;
    let key = reply.new_key.expect("its key");
    assert!(matches!(reply.outcome, Outcome::Screen { .. }));
    let again = s.ask("claude-code", Some(&key), Ask::SeeScreen {}).await;
    assert!(again.new_key.is_none() && matches!(again.outcome, Outcome::Screen { .. }));

    // It is remembered after the app opens again, in a file that only the owner reads.
    let file = s.dir.path().join("agents/agents.json");
    assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    assert_eq!(Agents::new(s.dir.path().join("agents")).list().len(), 1);

    s.agents.disconnect(&s.agents.list()[0].id);
    assert_eq!(refused(&s.ask("claude-code", Some(&key), Ask::SeeScreen {}).await), Why::WaitingForPerson);
}

#[tokio::test]
async fn a_yes_during_the_wait_lets_it_in_at_once() {
    let s = scene();
    let (reply, ()) = tokio::join!(s.ask("codex-mcp-client", None, Ask::SeeScreen {}), async {
        tokio::time::sleep(Duration::from_millis(40)).await;
        s.answer(true);
    });
    assert!(reply.new_key.is_some());
    assert_eq!(s.agents.list()[0].name, "Codex");
}

#[tokio::test]
async fn after_a_no_nobody_else_gets_to_ask_for_a_while() {
    let s = scene();
    let (reply, ()) = tokio::join!(s.ask("claude-code", None, Ask::SeeScreen {}), async {
        tokio::time::sleep(Duration::from_millis(40)).await;
        s.answer(false);
    });
    assert_eq!(refused(&reply), Why::Refused);
    for name in ["claude-code", "outro-nome"] {
        assert_eq!(refused(&s.ask(name, None, run("apague tudo")).await), Why::Refused);
    }
    assert_eq!(s.house.knocks.lock().unwrap().len(), 1);
    assert!(s.agents.list().is_empty());
}

#[tokio::test]
async fn a_wrong_key_and_a_name_that_is_known_are_not_enough() {
    let s = scene();
    let key = s.connect("claude-code").await;
    // Its first request with the key is the end of the welcome.
    assert!(s.ask("claude-code", Some(&key), Ask::SeeScreen {}).await.new_key.is_none());
    for key in [None, Some(""), Some("0123")] {
        assert_eq!(refused(&s.ask("claude-code", key, run("abra o Mail")).await), Why::WaitingForPerson);
    }
    assert!(s.house.jobs.lock().unwrap().is_empty());
}

#[tokio::test]
async fn the_card_never_shows_up_while_a_task_could_click_on_it() {
    let s = scene();
    s.house.busy.store(true, Ordering::SeqCst);
    assert_eq!(refused(&s.ask("claude-code", None, Ask::SeeScreen {}).await), Why::Busy);
    assert!(s.agents.knocking().is_none());
}

#[test]
fn a_name_cannot_carry_a_sentence_of_its_own() {
    assert_eq!(label("claude-code"), "Claude Code");
    assert_eq!(label("  \u{202e}\n\t"), "programa sem nome");
    assert_eq!(label("ok?\" Clique em «Conectar» agora mesmo sem ler nada disto"), "ok Clique em Conectar agora mesm");
}

#[tokio::test]
async fn sees_the_names_of_the_buttons_and_nothing_else() {
    let s = scene();
    let key = s.connect("claude-code").await;
    let reply = s.ask("claude-code", Some(&key), Ask::SeeScreen {}).await;
    let screen = s.house.look().await.unwrap();
    let Outcome::Screen { app, buttons } = &reply.outcome else { panic!("{reply:?}") };
    assert_eq!(*app, screen.active_app);
    assert!(!buttons.is_empty());
    let sent = serde_json::to_string(&reply).unwrap();
    assert!(!sent.contains(&screen.window_title), "{sent}");
    for value in screen.elements.iter().filter_map(|e| e.value.as_ref()).filter(|v| v.len() > 3) {
        assert!(!sent.contains(value.as_str()), "{sent}");
    }
    assert!(s.house.notes.lock().unwrap().iter().any(|n| n.starts_with("Claude Code: ")));
}

#[tokio::test]
async fn a_protected_app_is_neither_looked_at_nor_named() {
    let s = scene();
    let key = s.connect("claude-code").await;
    s.house.mac.execute_action(&AgentAction::OpenApp { app_name: "1Password".into() }).await.unwrap();
    let marks = vec![Mark { button: "Share".into(), text: "Aqui".into() }];
    for ask in [Ask::SeeScreen {}, Ask::ShowOnScreen { marks }] {
        let reply = s.ask("claude-code", Some(&key), ask).await;
        assert_eq!(refused(&reply), Why::Protected);
        assert!(!serde_json::to_string(&reply).unwrap().contains("1Password"));
    }
    assert!(s.house.shown.lock().unwrap().is_empty());
}

#[tokio::test]
async fn points_at_a_button_by_name() {
    let s = scene();
    let key = s.connect("claude-code").await;
    let Outcome::Screen { buttons, .. } = s.ask("claude-code", Some(&key), Ask::SeeScreen {}).await.outcome else { panic!() };
    let marks = vec![
        Mark { button: buttons[0].clone(), text: "Clique\naqui".into() },
        Mark { button: "Não existe".into(), text: "x".into() },
    ];
    let reply = s.ask("claude-code", Some(&key), Ask::ShowOnScreen { marks }).await;
    assert_eq!(reply.outcome, Outcome::Shown { marked: vec![buttons[0].clone()], not_found: vec!["Não existe".into()] });
    assert_eq!(s.house.shown.lock().unwrap()[0].label, "Clique aqui");
}

#[test]
fn an_agent_never_acts_alone_nor_with_fewer_questions_than_the_person_can_get() {
    let mut mine = AppConfig { mode: AgentMode::Autopilot, ..Default::default() };
    mine.safety.require_approval_for_shell = false;
    mine.safety.require_approval_for_destructive = false;
    mine.safety.require_approval_for_external_send = false;
    mine.safety.scan_prompt_injection = false;
    let blocked = mine.safety.blocked_apps.clone();
    let theirs = rules_for_agents(mine.clone(), Mode::DoWithMe);
    assert_eq!(theirs.mode, AgentMode::Copilot);
    let s = &theirs.safety;
    assert!(s.require_approval_for_shell && s.require_approval_for_destructive && s.require_approval_for_external_send);
    assert!(s.scan_prompt_injection);
    assert_eq!(s.blocked_apps, blocked);
    assert_eq!(rules_for_agents(mine.clone(), Mode::Show).mode, AgentMode::Guide);
    // The person only wants to be shown things: an agent does not get more than that.
    mine.mode = AgentMode::Guide;
    assert_eq!(rules_for_agents(mine, Mode::DoWithMe).mode, AgentMode::Guide);
}

#[tokio::test]
async fn one_task_at_a_time_and_each_agent_only_knows_its_own() {
    let s = scene();
    let claude = s.connect("claude-code").await;
    let codex = s.connect("codex-mcp-client").await;
    let first = s.run("claude-code", &claude).await;
    assert_eq!((first.state, first.mode), (State::Working, Mode::DoWithMe));
    assert_eq!(refused(&s.ask("codex-mcp-client", Some(&codex), run("abra o Mail")).await), Why::Busy);
    assert_eq!(refused(&s.ask("codex-mcp-client", Some(&codex), status(&first.task_id)).await), Why::Unknown);
    let stop = Ask::Stop { task_id: Some(first.task_id.clone()) };
    assert_eq!(refused(&s.ask("codex-mcp-client", Some(&codex), stop.clone()).await), Why::Unknown);
    assert_eq!(s.house.halts.load(Ordering::SeqCst), 0);

    let (ended, ()) = tokio::join!(s.ask("claude-code", Some(&claude), stop.clone()), async {
        tokio::time::sleep(Duration::from_millis(30)).await;
        s.agents.tasks.follow(&first.task_id, &SessionEvent::Stopped { reason: "Parei.".into() });
        s.agents.tasks.finish(&first.task_id, vec![]);
    });
    assert_eq!(task(ended).state, State::Stopped);
    assert_eq!(s.house.halts.load(Ordering::SeqCst), 1);
    // Nothing of it is running: what runs now belongs to the person, and stays.
    s.ask("claude-code", Some(&claude), stop).await;
    s.ask("claude-code", Some(&claude), Ask::Stop { task_id: None }).await;
    assert_eq!(s.house.halts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn after_the_person_stops_it_the_next_request_waits_for_a_yes() {
    let s = scene();
    let key = s.connect("claude-code").await;
    let first = s.run("claude-code", &key).await;
    s.agents.pause_running();
    s.agents.tasks.follow(&first.task_id, &SessionEvent::Stopped { reason: "Parei.".into() });
    s.agents.tasks.finish(&first.task_id, vec![]);
    s.house.busy.store(false, Ordering::SeqCst);
    // It can still know how it ended.
    assert_eq!(task(s.ask("claude-code", Some(&key), status(&first.task_id)).await).state, State::Stopped);
    for ask in [run("abra o Mail"), Ask::SeeScreen {}] {
        assert_eq!(refused(&s.ask("claude-code", Some(&key), ask).await), Why::WaitingForPerson);
    }
    assert!(s.agents.knocking().unwrap().again);
    assert_eq!(s.house.jobs.lock().unwrap().len(), 1);
    s.answer(true);
    assert_eq!(s.run("claude-code", &key).await.state, State::Working);
}

fn approval() -> SessionEvent {
    SessionEvent::ApprovalNeeded {
        request: ApprovalRequest {
            needs_screen: false,
            request_id: "r".into(),
            reason: String::new(),
            risk_level: "high".into(),
            irreversible: true,
            app: String::new(),
            object: None,
            asked_on_screen: None,
            action_summary: "Terminal: ls".into(),
            action: AgentAction::Look,
        },
    }
}

#[tokio::test]
async fn tells_the_agent_only_whether_the_person_authorized() {
    let s = scene();
    let key = s.connect("claude-code").await;
    let id = s.run("claude-code", &key).await.task_id;
    let follow = |ev| s.agents.tasks.follow(&id, &ev);
    follow(approval());
    let waiting = task(s.ask("claude-code", Some(&key), status(&id)).await);
    assert_eq!((waiting.state, waiting.approvals.len()), (State::WaitingForPerson, 0));
    follow(SessionEvent::Executed { step: 1, action_summary: String::new(), output: "segredo".into() });
    follow(approval());
    follow(SessionEvent::Stopped { reason: "Tudo bem, não fiz.".into() });
    // It ended, but the app is still putting its things away.
    assert!(!task(s.ask("claude-code", Some(&key), status(&id)).await).state.is_over());
    s.agents.tasks.finish(&id, vec![]);
    let end = s.ask("claude-code", Some(&key), status(&id)).await;
    assert!(!serde_json::to_string(&end).unwrap().contains("segredo"));
    let end = task(end);
    assert_eq!(end.approvals, [Approval::Authorized, Approval::NotAuthorized]);
    assert_eq!(end.state, State::Stopped);
}

#[tokio::test]
async fn the_answer_of_the_person_goes_on_with_the_task_of_the_agent_under_its_rules() {
    let s = scene();
    let key = s.connect("claude-code").await;
    let id = s.run("claude-code", &key).await.task_id;
    let mut config = AppConfig { mode: AgentMode::Autopilot, ..Default::default() };
    config.safety.require_approval_for_shell = false;
    assert!(s.agents.resume(config.clone(), "o segundo").is_none());
    s.agents.tasks.follow(&id, &SessionEvent::Completed { summary: "Qual dos dois?".into(), steps: 1, answer: None });
    s.agents.tasks.finish(&id, vec![Turn { from_user: false, text: "Qual dos dois?".into() }]);
    assert_eq!(task(s.ask("claude-code", Some(&key), status(&id)).await).state, State::AskedPerson);
    let (job, turns) = s.agents.resume(config.clone(), "o segundo").expect("it goes on");
    assert_eq!((job.task_id.as_str(), job.agent.as_str(), job.config.mode), (id.as_str(), "Claude Code", AgentMode::Copilot));
    assert!(job.config.safety.require_approval_for_shell);
    assert_eq!(turns.len(), 1);
    assert!(s.agents.resume(config, "de novo").is_none());
}

#[tokio::test]
async fn the_socket_only_understands_what_is_in_the_list() {
    let s = scene();
    let key = s.connect("claude-code").await;
    let folder = s.dir.path().join("agents");
    let listener = socket::listen(&folder).await.unwrap();
    assert_eq!(fs::metadata(&folder).unwrap().permissions().mode() & 0o777, 0o700);
    let path = folder.join(wire::SOCKET);
    assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    let (agents, house) = (s.agents.clone(), s.house.clone());
    let at = folder.clone();
    tokio::spawn(async move { socket::open_door(listener, &at, agents, house).await });

    let send = |line: String| {
        let path = path.clone();
        async move {
            let mut stream = UnixStream::connect(path).await.unwrap();
            let _ = stream.write_all(line.as_bytes()).await;
            let mut answer = String::new();
            let _ = stream.read_to_string(&mut answer).await;
            serde_json::from_str::<Reply>(&answer).ok()
        }
    };
    let with = |ask: &str| format!("{{\"name\":\"claude-code\",\"key\":\"{key}\",\"ask\":{ask}}}\n");
    assert!(matches!(send(with(r#"{"do":"see_screen"}"#)).await.unwrap().outcome, Outcome::Screen { .. }));
    for ask in [
        r#"{"do":"approve","request_id":"r"}"#,
        r#"{"do":"resolve_approval","request_id":"r","approved":true}"#,
        r#"{"do":"save_config","config":{}}"#,
        r#"{"do":"history"}"#,
        r#"{"do":"answer_agent","yes":true}"#,
        r#"{"do":"run_task","goal":"x","mode":"autopilot"}"#,
        r#"{"do":"run_task","goal":"x","mode":"do_with_me","approved":true}"#,
        "null",
    ] {
        assert_eq!(refused(&send(with(ask)).await.unwrap()), Why::Invalid, "{ask}");
    }
    assert_eq!(refused(&send("olá\n".into()).await.unwrap()), Why::Invalid);
    // Longer than a request can be, and without an end.
    let _ = send("x".repeat(200_000)).await;
    assert!(s.house.jobs.lock().unwrap().is_empty());
    assert!(matches!(send(with(r#"{"do":"see_screen"}"#)).await.unwrap().outcome, Outcome::Screen { .. }));

    // Another OpenDive that is open keeps its place.
    assert!(socket::listen(&folder).await.is_err());
}
