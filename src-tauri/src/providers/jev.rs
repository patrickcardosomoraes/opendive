//! Jev, from TypeSafe: picks one of the buttons on the screen, and writes nothing.
//!
//! It is a shortcut, never an authority. The main AI plans, writes, answers and says when a task is
//! over. In between, Jev may say which button comes next. When it is not sure, the main AI decides as
//! before, and what it picks goes through the same blocklist, rules and permission as any other click.
//!
//! What leaves the Mac: the request and the names of buttons. Never the picture, the text of the
//! page, the title of the window, links, or what was typed.

use super::{refusal, with_detail};
use crate::models::{AgentAction, ModelPlan, ScreenContext, UiElement};
use reqwest::Client;
use serde_json::{json, Map, Value};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The place of its key in the Keychain, and its name in the history.
pub const KEY: &str = "jev";
pub const NAME: &str = "Jev";

const SERVICE: &str = "https://api.typesafe.ai";
const MODEL: &str = "jev-latest";
/// It is only worth asking while it is much faster than the main AI.
const PATIENCE: Duration = Duration::from_millis(2500);
/// After a refusal (key, credit, limit) nothing is sent for a while.
const REST: Duration = Duration::from_secs(300);

// Higher than the 0.7 of the documentation: a wrong click costs more than asking the main AI, and
// nothing is published about how well it reads Portuguese.
const SURE: f64 = 0.85;
const NOT_OVER: f64 = 0.2;

/// The service takes 255 options. A screen with this many buttons is already a hard choice.
const MOST_BUTTONS: usize = 100;
const LONGEST_NAME: usize = 60;
const LONGEST_REQUEST: usize = 600;

/// Links stay out: their names are often the content of the page, like the subject of an e-mail.
const BUTTONS: [(&str, &str); 8] = [
    ("AXButton", "button"),
    ("AXMenuItem", "menu item"),
    ("AXTabButton", "tab"),
    ("AXMenuButton", "menu"),
    ("AXPopUpButton", "menu"),
    ("AXCheckBox", "checkbox"),
    ("AXRadioButton", "option"),
    // The sidebar of System Settings, the only list whose rows are read with this role.
    ("AXRow", "section"),
];

pub struct Jev {
    client: Client,
    service: String,
    resting: Mutex<Option<Instant>>,
}

impl Jev {
    pub fn new(client: Client) -> Self {
        Self { client, service: SERVICE.into(), resting: Mutex::new(None) }
    }

    /// The next click, or why the main AI has to decide. The reason goes to the history of this Mac,
    /// so it never says what was on screen.
    pub async fn choose(&self, key: &str, request: &str, done: &[String], screen: &ScreenContext) -> Result<ModelPlan, String> {
        if self.resting.lock().unwrap().is_some_and(|since| since.elapsed() < REST) {
            return Err("descansando depois de uma recusa da TypeSafe".into());
        }
        let buttons = buttons_of(screen);
        if buttons.is_empty() {
            return Err("nenhum botão com nome próprio na tela".into());
        }
        let body = question(request, done, &screen.active_app, &buttons)
            .ok_or("o pedido é longo demais, tem dado pessoal, ou há botões demais na tela")?;
        let sent = self
            .client
            .post(format!("{}/v1/systemone", self.service))
            .bearer_auth(key)
            .timeout(PATIENCE)
            .json(&body)
            .send()
            .await;
        let answer = match sent {
            Ok(answer) => answer,
            Err(err) => {
                return Err(if err.is_timeout() {
                    format!("demorou mais de {} s", PATIENCE.as_secs_f32()).replace('.', ",")
                } else {
                    "sem conexão com a TypeSafe".into()
                });
            }
        };
        if !answer.status().is_success() {
            *self.resting.lock().unwrap() = Some(Instant::now());
            return Err(format!("a TypeSafe recusou, com o código {}", answer.status().as_u16()));
        }
        let answer = answer.json().await.map_err(|_| "a resposta veio em outro formato")?;
        let picked = picked(&answer, buttons.len()).ok_or_else(|| doubt(&answer, buttons.len()))?;
        let button = buttons[picked];
        Ok(ModelPlan {
            actions: vec![AgentAction::Click {
                x: button.bounds.x + button.bounds.width / 2.0,
                y: button.bounds.y + button.bounds.height / 2.0,
                button: "left".into(),
                clicks: 1,
                target_label: Some(button.title.trim().to_string()),
            }],
            ..Default::default()
        })
    }

    /// Asks for the list of models, which costs nothing and says whether the key works.
    pub async fn check_key(&self, key: &str) -> Result<(), String> {
        let answer = self
            .client
            .get(format!("{}/v1/models", self.service))
            .bearer_auth(key)
            .timeout(Duration::from_secs(10))
            .send()
            .await
            .map_err(|err| super::connection_error("o Jev", &err))?;
        *self.resting.lock().unwrap() = None;
        match answer.status() {
            status if status.is_success() => Ok(()),
            status if matches!(status.as_u16(), 401 | 403) => {
                Err(with_detail("O Jev não aceitou esta chave. Copie de novo no site da TypeSafe.", None))
            }
            status => Err(refusal("O Jev", status.as_u16(), None)),
        }
    }
}

/// What was done so far, without anything that was written.
pub fn told(action: &AgentAction) -> String {
    match action {
        AgentAction::Click { target_label: Some(name), .. } if can_leave(name) => format!("clicked {}", short(name)),
        AgentAction::Click { .. } => "clicked something".into(),
        AgentAction::OpenApp { app_name } => format!("opened the app {app_name}"),
        AgentAction::OpenUrl { .. } => "opened a page".into(),
        AgentAction::TypeText { .. } => "wrote a text".into(),
        AgentAction::PressHotkey { .. } => "used a shortcut".into(),
        AgentAction::Scroll { .. } => "scrolled".into(),
        _ => "did another step".into(),
    }
}

fn short(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(LONGEST_NAME).collect()
}

/// Buttons named after a person's data, such as an address or a card, are not sent.
fn can_leave(text: &str) -> bool {
    let digits = text.chars().filter(char::is_ascii_digit).count();
    !text.contains('@') && digits < 6
}

/// Only buttons with a name of their own: between two equal ones, the picture decides.
pub(crate) fn buttons_of(screen: &ScreenContext) -> Vec<&UiElement> {
    let named = |e: &&UiElement| {
        let name = e.title.trim();
        !name.is_empty() && name.chars().count() <= LONGEST_NAME && can_leave(name)
            // "Maria Silva, Conta Apple": the first row is the name of the person.
            && !(e.role == "AXRow" && name.contains(','))
            && BUTTONS.iter().any(|(role, _)| *role == e.role)
    };
    let all: Vec<&UiElement> = screen.elements.iter().filter(named).collect();
    let is_unique = |e: &&UiElement| all.iter().filter(|o| short(&o.title).eq_ignore_ascii_case(&short(&e.title))).count() == 1;
    all.iter().copied().filter(is_unique).collect()
}

fn question(request: &str, done: &[String], app: &str, buttons: &[&UiElement]) -> Option<Value> {
    // The request goes to a second company, so one with a long number or an address stays here.
    if buttons.is_empty() || buttons.len() > MOST_BUTTONS || !can_leave(request) || request.chars().count() > LONGEST_REQUEST {
        return None;
    }
    let options: Map<String, Value> = buttons
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let kind = BUTTONS.iter().find(|(role, _)| *role == b.role).map_or("button", |(_, kind)| kind);
            (format!("b{i}"), json!(format!("The {kind} named \"{}\"", short(&b.title).replace('"', "'"))))
        })
        .collect();
    let names: Vec<String> = buttons.iter().map(|b| short(&b.title)).collect();
    Some(json!({
        "model": MODEL,
        "state": { "request": request, "app_in_front": app, "already_done": done, "buttons": names },
        "questions": {
            "fits": {
                "type": "noul",
                "instructions": "Is clicking one of `buttons` clearly the very next step to carry out `request`, given `already_done`? The request may be in Portuguese."
            },
            "over": {
                "type": "noul",
                "instructions": "Does `already_done` already carry out everything that `request` asks for?"
            },
            "next": {
                "type": "choice",
                "instructions": "Which button has to be clicked next to carry out `request`, given `already_done`?",
                "criteria": options
            }
        }
    }))
}

/// How sure it was of each thing, in numbers only.
fn doubt(answer: &Value, buttons: usize) -> String {
    let answers = &answer["answers"];
    let percent = |v: &Value| v.as_f64().map_or("?".to_string(), |v| format!("{:.0}%", v * 100.0));
    let best = answers["next"]["choice"].as_str().map_or(Value::Null, |c| answers["next"]["probabilities"][c].clone());
    format!(
        "sem certeza entre {buttons} botões: {} de que um deles serve, {} no melhor, {} de que já acabou",
        percent(&answers["fits"]["noul"]), percent(&best), percent(&answers["over"]["noul"]),
    )
}

/// The place of the button in the list, only when every answer agrees that it is the next step.
fn picked(answer: &Value, buttons: usize) -> Option<usize> {
    let answers = &answer["answers"];
    let next = &answers["next"];
    let choice = next["choice"].as_str()?;
    let sure = answers["fits"]["noul"].as_f64()? >= SURE
        && answers["over"]["noul"].as_f64()? <= NOT_OVER
        && next["probabilities"][choice].as_f64()? >= SURE;
    let place: usize = choice.strip_prefix('b')?.parse().ok()?;
    (sure && place < buttons).then_some(place)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Rect, WebPage};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    fn screen(named: &[(&str, &str)]) -> ScreenContext {
        ScreenContext {
            active_app: "Notas".into(),
            window_title: "Extrato de dezembro".into(),
            page: Some(WebPage { text: "Saldo R$ 12.345,00".into(), loading: false, cut: false }),
            screenshot_base64: Some("FOTO".into()),
            elements: named
                .iter()
                .enumerate()
                .map(|(i, (role, title))| UiElement {
                    id: format!("ax-{i}"),
                    role: role.to_string(),
                    title: title.to_string(),
                    value: Some("valor digitado".into()),
                    checked: None,
                    bounds: Rect { x: 100.0 * i as f64, y: 20.0, width: 80.0, height: 20.0 },
                })
                .collect(),
            ..Default::default()
        }
    }

    fn answer(fits: f64, over: f64, choice: &str, sure: f64) -> Value {
        json!({ "answers": {
            "fits": { "type": "noul", "noul": fits },
            "over": { "type": "noul", "noul": over },
            "next": { "type": "choice", "choice": choice, "confidence": sure, "probabilities": { choice: sure } }
        }})
    }

    /// Answers one request with this and gives back what it received.
    async fn service(status: u16, body: Value) -> (Jev, tokio::task::JoinHandle<String>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let service = format!("http://{}", listener.local_addr().unwrap());
        let got = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut heard = Vec::new();
            loop {
                let mut piece = [0; 4096];
                let n = socket.read(&mut piece).await.unwrap();
                heard.extend_from_slice(&piece[..n]);
                let text = String::from_utf8_lossy(&heard).to_string();
                let Some((head, sent)) = text.split_once("\r\n\r\n") else { continue };
                let size = head.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length: ").and_then(|v| v.parse::<usize>().ok())).unwrap_or(0);
                if n == 0 || sent.len() >= size {
                    break;
                }
            }
            let body = body.to_string();
            let reply = format!("HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
            socket.write_all(reply.as_bytes()).await.unwrap();
            String::from_utf8_lossy(&heard).to_string()
        });
        (Jev { client: Client::builder().no_proxy().build().unwrap(), service, resting: Mutex::new(None) }, got)
    }

    #[test]
    fn only_the_request_and_the_names_of_buttons_leave_the_mac() {
        let screen = screen(&[
            ("AXButton", "Compartilhar"),
            ("AXButton", "Falar com ana@exemplo.com"),
            ("AXButton", "Conta 1234567"),
            ("AXButton", "Mais"),
            ("AXButton", "mais"),
            ("AXLink", "Resultado do exame"),
            ("AXStaticText", "Texto da nota"),
            ("AXTextField", "Senha"),
            ("AXCheckBox", "Mostrar arquivadas"),
            ("AXRow", "Maria Silva, Conta Apple"),
            ("AXRow", "Geral"),
        ]);
        let buttons = buttons_of(&screen);
        let done = [AgentAction::TypeText { text: "segredo".into(), press_enter: true }, AgentAction::OpenUrl { url: "https://banco.exemplo/abc".into(), app_name: None }];
        let done: Vec<String> = done.iter().map(told).collect();
        let sent = question("compartilhe esta nota", &done, &screen.active_app, &buttons).unwrap().to_string();
        assert_eq!(buttons.iter().map(|b| b.title.as_str()).collect::<Vec<_>>(), ["Compartilhar", "Mostrar arquivadas", "Geral"]);
        for private in ["FOTO", "Saldo", "Extrato", "valor digitado", "ana@", "1234567", "exame", "Texto da nota", "Senha", "segredo", "banco", "Maria"] {
            assert!(!sent.contains(private), "{private} went out: {sent}");
        }
        assert!(question("mande para ana@exemplo.com", &[], "Mail", &buttons).is_none());
        assert!(question("compartilhe", &[], "Notas", &[]).is_none());
    }

    #[test]
    fn a_doubt_of_any_kind_goes_back_to_the_main_ai() {
        assert_eq!(picked(&answer(0.95, 0.05, "b1", 0.93), 3), Some(1));
        assert_eq!(picked(&answer(0.6, 0.05, "b1", 0.93), 3), None, "none of them fits");
        assert_eq!(picked(&answer(0.95, 0.7, "b1", 0.93), 3), None, "the task may be over");
        assert_eq!(picked(&answer(0.95, 0.05, "b1", 0.55), 3), None, "between two");
        assert_eq!(picked(&answer(0.95, 0.05, "b9", 0.93), 3), None, "not on the screen");
        assert_eq!(picked(&json!({ "answers": {} }), 3), None);
    }

    #[tokio::test]
    async fn clicks_the_button_it_was_sure_about() {
        let (jev, got) = service(200, answer(0.97, 0.02, "b1", 0.96)).await;
        let plan = jev.choose("chave-de-teste", "exporte em PDF", &["clicked Arquivo".into()], &screen(&[("AXMenuItem", "Imprimir"), ("AXMenuItem", "Exportar como PDF")])).await.unwrap();
        assert!(matches!(&plan.actions[..], [AgentAction::Click { x, target_label: Some(name), .. }] if *x == 140.0 && name == "Exportar como PDF"));
        assert!(!plan.done, "only the main AI says that a task is over");
        let sent = got.await.unwrap();
        assert!(sent.starts_with("POST /v1/systemone") && sent.to_lowercase().contains("authorization: bearer chave-de-teste"));
        assert!(!sent.to_lowercase().contains("danger-zone"));
    }

    #[tokio::test]
    async fn after_a_refusal_it_rests_and_the_key_check_says_why() {
        let (jev, got) = service(401, json!({})).await;
        let screen = screen(&[("AXButton", "Abrir")]);
        assert!(jev.choose("errada", "abra", &[], &screen).await.unwrap_err().contains("401"));
        got.await.unwrap();
        assert!(jev.resting.lock().unwrap().is_some());
        // Nothing is listening any more: this only passes because nothing is sent.
        assert!(jev.choose("errada", "abra", &[], &screen).await.unwrap_err().contains("descansando"));
        // A doubt is told in numbers, without the names of the buttons.
        let (unsure, _) = service(200, answer(0.6, 0.05, "b0", 0.7)).await;
        let why = unsure.choose("certa", "abra", &[], &screen).await.unwrap_err();
        assert_eq!(why, "sem certeza entre 1 botões: 60% de que um deles serve, 70% no melhor, 5% de que já acabou");
        let (jev, _) = service(401, json!({})).await;
        assert!(jev.check_key("errada").await.unwrap_err().contains("não aceitou esta chave"));
        let (jev, _) = service(200, json!({ "data": [] })).await;
        assert!(jev.check_key("certa").await.is_ok());
    }
}
