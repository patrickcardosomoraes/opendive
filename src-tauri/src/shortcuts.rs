//! Everyday tasks with one way of doing them. They run without asking the AI, under the same
//! safety rules as everything else, and their end is read on the screen before it is told.
//! What does not go as expected is handed to the AI, with what already ran.

use crate::models::{AgentAction, ModelPlan, ScreenContext, Turn};
use regex::Regex;
use std::sync::OnceLock;

macro_rules! pattern {
    ($text:expr) => {{
        static FOUND: OnceLock<Regex> = OnceLock::new();
        FOUND.get_or_init(|| Regex::new($text).unwrap())
    }};
}

/// What has to be on screen for the task to count as done.
#[derive(Debug, Clone, PartialEq)]
pub enum Proof {
    /// The display of the Calculator says this number.
    Number(String),
    /// A document has this text.
    Written(String),
    /// Still to do: close the document in front and answer the panel that asks about saving.
    /// With a name, only while that is the document in front.
    CloseUnsaved { named: Option<String> },
}

#[derive(Debug, Clone)]
pub struct Shortcut {
    /// The end of the bundle id of the only app where its keys may be pressed.
    pub app: &'static str,
    pub plan: ModelPlan,
    pub proof: Proof,
}

/// The buttons that throw away what was not saved, in the languages of the panel.
const DISCARD: [&str; 7] =
    ["apagar", "excluir", "não salvar", "descartar", "delete", "don't save", "discard"];

fn open(app: &str) -> AgentAction {
    AgentAction::OpenApp { app_name: app.to_string() }
}

fn keys(keys: &[&str]) -> AgentAction {
    AgentAction::PressHotkey { keys: keys.iter().map(|k| k.to_string()).collect() }
}

fn write(text: &str, press_enter: bool) -> AgentAction {
    AgentAction::TypeText { text: text.to_string(), press_enter }
}

fn with_dots(number: i128) -> String {
    let digits = number.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(digit);
    }
    if number < 0 { format!("-{out}") } else { out }
}

struct Sum {
    a: i128,
    sign: char,
    b: i128,
    result: i128,
    on_the_calculator: bool,
}

/// "Quanto é 128x47", "abra a Calculadora e calcule 1.250 + 300". Whole numbers with an exact
/// result: anything else has more than one way to be read or rounded.
fn sum(goal: &str) -> Option<Sum> {
    let found = pattern!(concat!(
        r"(?i)^(abr(?:a|e|ir)\s+a\s+calculadora\s+e\s+)?(?:(?:me\s+)?(?:diga|diz|fala|fale)\s+)?",
        r"(?:quanto\s+(?:é|e|dá|da|são)|calcul(?:e|a|ar)|faça|faz|resolva)\s+(?:a\s+conta\s+(?:de\s+)?)?",
        r"(\d{1,3}(?:\.\d{3})+|\d{1,12})\s*(x|×|\*|vezes|\+|mais|-|−|menos|/|÷|dividido\s+por)\s*(\d{1,3}(?:\.\d{3})+|\d{1,12})",
        r"(\s+n?a\s+calculadora)?\s*[?.!=]*$"
    ))
    .captures(goal.trim())?;
    let number = |i: usize| found[i].replace('.', "").parse::<i128>().ok();
    let (a, b) = (number(2)?, number(4)?);
    let (sign, result) = match found[3].to_lowercase().as_str() {
        "x" | "×" | "*" | "vezes" => ('×', a * b),
        "+" | "mais" => ('+', a + b),
        "-" | "−" | "menos" => ('-', a - b),
        _ if b != 0 && a % b == 0 => ('÷', a / b),
        _ => return None,
    };
    // Longer than this, the Calculator rounds it.
    if result.abs() >= 1_000_000_000_000 {
        return None;
    }
    Some(Sum { a, sign, b, result, on_the_calculator: found.get(1).is_some() || found.get(5).is_some() })
}

/// The answer to a plain sum, with nothing to open.
pub fn plain_sum(goal: &str) -> Option<ModelPlan> {
    let sum = sum(goal).filter(|s| !s.on_the_calculator)?;
    Some(ModelPlan {
        say: format!("{} {} {} = {}", with_dots(sum.a), sum.sign, with_dots(sum.b), with_dots(sum.result)),
        done: true,
        ..Default::default()
    })
}

fn on_the_calculator(goal: &str) -> Option<Shortcut> {
    let Sum { a, sign, b, result, .. } = sum(goal).filter(|s| s.on_the_calculator)?;
    let typed = match sign {
        '×' => '*',
        '÷' => '/',
        other => other,
    };
    Some(Shortcut {
        app: "calculator",
        plan: ModelPlan {
            say: "Vou fazer a conta na Calculadora.".to_string(),
            actions: vec![open("Calculator"), write(&format!("{a}{typed}{b}"), true)],
            done: true,
            result: format!("A Calculadora mostra {}.", with_dots(result)),
            ..Default::default()
        },
        proof: Proof::Number(result.unsigned_abs().to_string()),
    })
}

/// "Abra o Editor de Texto e escreva num documento novo: ...". Only when it is clear where the
/// text starts and ends: in quotes, or after a colon and with no other order after it.
fn new_document(goal: &str) -> Option<Shortcut> {
    let found = pattern!(concat!(
        r"(?is)^abr(?:a|e|ir)\s+(?:o\s+)?(?:editor\s+de\s+texto|textedit)\s*(?:,|\be\b)\s*",
        r"(?:(?:crie|abra)\s+um\s+(?:novo\s+documento|documento\s+novo)\s+e\s+)?",
        r"(?:escrev(?:a|e|er)|digit(?:e|a|ar))(?:\s+(?:num|em\s+um)\s+(?:novo\s+documento|documento\s+novo))?",
        r"\s*(:)?\s*(.+)$"
    ))
    .captures(goal.trim())?;
    let rest = pattern!(r"(?is)[\s.,;]*(?:\be\s+)?\b(?:não\s+salve(?:\s+(?:nada|o\s+documento))?|sem\s+salvar)[\s.!]*$");
    let body = &found[2];
    let without_order = rest.replace(body, "").to_string();
    let quoted = pattern!(r#"(?s)^["“”'‘«]([^"“”«»]+)["“”'’»]\s*[.!]?$"#);
    let text = if let Some(inside) = quoted.captures(without_order.trim()) {
        inside[1].to_string()
    } else {
        found.get(1)?;
        let has_order = pattern!(
            r"(?i)\b(?:depois|em\s+seguida|salv(?:e|ar)|envi(?:e|ar)|mand(?:e|ar)|fech(?:e|ar)|imprim(?:a|ir)|cop(?:ie|iar))\b"
        );
        if has_order.is_match(&without_order) || without_order.contains(['"', '“', '«']) {
            return None;
        }
        // The full stop of the sentence belongs to the text, and was there before the order.
        let dot = if without_order.len() < body.len() && body[without_order.len()..].starts_with('.') { "." } else { "" };
        format!("{}{dot}", without_order.trim())
    };
    let letters = text.chars().filter(|c| c.is_alphanumeric()).count();
    if letters < 2 || text.chars().count() > 2000 {
        return None;
    }
    Some(Shortcut {
        app: "textedit",
        plan: ModelPlan {
            say: "Vou escrever num documento novo do Editor de Texto.".to_string(),
            actions: vec![open("TextEdit"), keys(&["cmd", "n"]), write(&text, false)],
            done: true,
            result: "Escrevi num documento novo do Editor de Texto. Ele ainda não foi salvo.".to_string(),
            ..Default::default()
        },
        proof: Proof::Written(text),
    })
}

fn close_unsaved(goal: &str, conversation: &[Turn]) -> Option<Shortcut> {
    // "Feche sem salvar o documento X" says the same as "feche o documento X sem salvar".
    let goal = pattern!(r"(?i)^(fech(?:e|a|ar))\s+sem\s+salvar\s+(.+?)[.!]?$").replace(goal.trim(), "$1 $2 sem salvar");
    let found = pattern!(concat!(
        r"(?i)^fech(?:e|a|ar)\s+(?:(?:o|a|esse|essa|este|esta)\s+(?:documento|arquivo|janela)(?:\s+(?:novo|nova|de\s+teste|em\s+branco))?",
        r#"(?:\s+(?:que\s+está\s+)?abert[oa])?\s+(?:["“'‘]?([^"“”'‘’]{1,60}?)["”'’]?\s+)??)?"#,
        r"(?:(?:n|d)?o\s+(editor\s+de\s+texto|textedit)\s+)?sem\s+salvar[.!]?$"
    ))
    .captures(&goal)?;
    let named = found.get(1).map(|name| name.as_str().trim().to_string());
    // Without the name of the app, it is the last one that the person asked to open or write in.
    // Questions in between do not change that, and the yes that comes later names the document.
    let last_app = conversation
        .iter()
        .rev()
        .filter(|t| t.from_user)
        .take(6)
        .map(|t| t.text.trim().to_lowercase())
        .find(|text| ["abr", "escrev"].iter().any(|verb| text.starts_with(verb)))
        .unwrap_or_default();
    if found.get(2).is_none() && !last_app.contains("editor de texto") && !last_app.contains("textedit") {
        return None;
    }
    Some(Shortcut {
        app: "textedit",
        plan: ModelPlan {
            say: "Vou fechar o documento do Editor de Texto sem salvar.".to_string(),
            actions: vec![open("TextEdit")],
            done: true,
            ..Default::default()
        },
        proof: Proof::CloseUnsaved { named },
    })
}

pub fn shortcut(goal: &str, conversation: &[Turn]) -> Option<Shortcut> {
    on_the_calculator(goal).or_else(|| new_document(goal)).or_else(|| close_unsaved(goal, conversation))
}

/// Letters and digits only: macOS changes quotes, and hides marks around numbers.
fn bare(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

impl Proof {
    pub fn is_on(&self, screen: &ScreenContext) -> bool {
        let texts = |roles: &'static [&'static str]| {
            screen
                .elements
                .iter()
                .filter(move |e| roles.contains(&e.role.as_str()))
                .flat_map(|e| [Some(e.title.as_str()), e.value.as_deref()])
                .flatten()
                .map(bare)
        };
        match self {
            // Never a button: the key "6" is always on screen.
            Proof::Number(number) => texts(&["AXStaticText", "AXTextField", "AXTextArea"]).any(|t| t == *number),
            // Long values arrive cut.
            Proof::Written(text) => {
                let start: String = bare(text).chars().take(100).collect();
                texts(&["AXTextArea", "AXTextField"]).any(|t| t.starts_with(&start))
            }
            Proof::CloseUnsaved { .. } => false,
        }
    }
}

/// "sem titulo.txt" for "Sem Título": the way a person says the name of a document.
pub fn is_same_document(said: &str, title: &str) -> bool {
    let plain = |t: &str| {
        let t = t.trim().to_lowercase();
        let t = t.trim_end_matches(".txt").trim_end_matches(".rtf");
        t.chars()
            .filter(|c| c.is_alphanumeric())
            .map(|c| match c {
                'á' | 'à' | 'â' | 'ã' => 'a',
                'é' | 'ê' => 'e',
                'í' => 'i',
                'ó' | 'ô' | 'õ' => 'o',
                'ú' => 'u',
                'ç' => 'c',
                other => other,
            })
            .collect::<String>()
    };
    // The number that the Mac gives to a new document: "Sem Título 2" is still what a person calls
    // "Sem Título", and the card says the whole name. A number that was said has to be that one.
    let untitled = |t: &str| {
        let number = t.strip_prefix("semtitulo").or_else(|| t.strip_prefix("untitled"))?;
        number.chars().all(|c| c.is_ascii_digit()).then(|| number.to_string())
    };
    let (said, title) = (plain(said), plain(title));
    let same_new = match (untitled(&said), untitled(&title)) {
        (Some(said), Some(title)) => said.is_empty() || said == title,
        _ => false,
    };
    !said.is_empty() && (said == title || same_new)
}

pub fn discards(label: &str) -> bool {
    DISCARD.contains(&label.trim().replace('\u{2019}', "'").to_lowercase().as_str())
}

/// The keys that answer the same panel in the same way.
pub fn presses_discard(keys: &[String]) -> bool {
    let has = |names: &[&str]| keys.iter().any(|k| names.contains(&k.to_lowercase().as_str()));
    has(&["cmd", "command"]) && has(&["backspace", "delete", "d"])
}

/// The click that closes without saving, when the panel is open.
pub fn discard_button(screen: &ScreenContext) -> Option<AgentAction> {
    question_on_screen(screen)?;
    let button = screen.elements.iter().find(|e| e.role == "AXButton" && discards(&e.title))?;
    Some(AgentAction::Click {
        x: button.bounds.x + button.bounds.width / 2.0,
        y: button.bounds.y + button.bounds.height / 2.0,
        button: "left".to_string(),
        clicks: 1,
        target_label: Some(button.title.clone()),
    })
}

/// What a panel of macOS asks: "Deseja manter o novo documento “Sem Título”?".
pub fn question_on_screen(screen: &ScreenContext) -> Option<String> {
    let has_choice = screen.elements.iter().any(|e| e.role == "AXButton" && discards(&e.title));
    let asks = |e: &&crate::models::UiElement| e.role == "AXStaticText" && e.title.trim_end().ends_with('?');
    screen.elements.iter().filter(|_| has_choice).find(asks).map(|e| e.title.trim().to_string())
}

/// The document or page in front, as its window names it.
pub fn object_on_screen(screen: &ScreenContext) -> Option<String> {
    // A panel has a title of its own ("Salvar"), and says between quotes which document it is about.
    if let Some(asked) = question_on_screen(screen) {
        return pattern!(r#"[“"«]\s*([^”"»]+?)\s*[”"»]"#).captures(&asked).map(|found| found[1].to_string());
    }
    let title = crate::truth::without_browser(&screen.window_title);
    let title = pattern!(r"(?i)\s+[—–-]\s+(?:editad[oa]|edited)$").replace(&title, "").to_string();
    (!title.is_empty() && !title.eq_ignore_ascii_case(&screen.active_app)).then_some(title)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_a_plain_sum_and_uses_the_calculator_only_when_asked() {
        for (goal, say) in [
            ("Quanto é 128x47?", "128 × 47 = 6.016"),
            ("calcule 1.250 + 300", "1.250 + 300 = 1.550"),
            ("quanto dá 10 menos 25", "10 - 25 = -15"),
            ("quanto é 144 dividido por 12", "144 ÷ 12 = 12"),
        ] {
            assert_eq!(plain_sum(goal).expect(goal).say, say);
            assert!(shortcut(goal, &[]).is_none());
        }
        for goal in ["Abra a Calculadora e calcule 128x47", "Quanto é 128 x 47 na calculadora?"] {
            let short = shortcut(goal, &[]).expect(goal);
            assert!(matches!(&short.plan.actions[1], AgentAction::TypeText { text, press_enter: true } if text == "128*47"));
            assert_eq!(short.proof, Proof::Number("6016".into()));
            assert!(plain_sum(goal).is_none());
        }
        for goal in ["quanto é 10/3", "quanto é 5/0", "quanto é 1,5 x 2", "quanto é 10% de 50", "128x47", "quanto é 2 x 3 + 4", "calcule a margem de 128x47"] {
            assert!(plain_sum(goal).is_none() && shortcut(goal, &[]).is_none(), "{goal}");
        }
    }

    #[test]
    fn writes_only_the_text_that_is_clearly_marked() {
        let text = |goal: &str| match shortcut(goal, &[])?.proof {
            Proof::Written(text) => Some(text),
            _ => None,
        };
        for (goal, wanted) in [
            ("Abra o Editor de Texto e escreva num documento novo: Teste do OpenDive. Não salve.", "Teste do OpenDive."),
            ("abra o editor de texto e escreva “Olá, mundo” e não salve", "Olá, mundo"),
            ("Abra o TextEdit, crie um documento novo e escreva: lista de compras", "lista de compras"),
        ] {
            assert_eq!(text(goal).as_deref(), Some(wanted), "{goal}");
        }
        for goal in [
            "Abra o Editor de Texto e escreva uma carta para o banco",
            "Abra o Editor de Texto e escreva: Olá. Depois salve na Mesa",
            "Abra o Editor de Texto e escreva “Olá” e envie para o Paulo",
            "Abra o Notas e escreva: Olá",
        ] {
            assert_eq!(text(goal), None, "{goal}");
        }
    }

    #[test]
    fn closes_without_saving_only_in_the_app_that_was_named() {
        let said = |text: &str| vec![Turn { from_user: true, text: text.into() }];
        assert!(shortcut("Feche esse documento de teste no Editor de Texto sem salvar", &[]).is_some());
        assert!(shortcut("Feche sem salvar", &said("Abra o Editor de Texto e escreva: Oi")).is_some());
        // Real case, Dec 31: with the name of the document it went to the AI, twice, and took 15 s.
        let named = |goal: &str| match shortcut(goal, &[]).expect(goal).proof {
            Proof::CloseUnsaved { named } => named,
            _ => None,
        };
        for goal in [
            "Feche o documento Sem Título do Editor de Texto sem salvar",
            "feche o documento “Sem Título” no editor de texto sem salvar.",
            "Feche sem salvar o documento Sem Título do Editor de Texto",
        ] {
            assert_eq!(named(goal).as_deref(), Some("Sem Título"), "{goal}");
        }
        assert_eq!(named("Feche o documento aberto do Editor de Texto sem salvar"), None);
        assert!(shortcut("Feche sem salvar", &said("Abra o Pages")).is_none());
        let mut talk = said("Abra o Editor de Texto e escreva: Oi");
        talk.extend(said("Qual a previsão do tempo para Campinas?"));
        assert!(shortcut("Feche o documento sem salvar", &talk).is_some());
        talk.extend(said("Feche sem salvar"));
        assert!(shortcut("Feche sem salvar", &talk).is_some(), "asked again after a no");
        talk.extend(said("Abra o Pages"));
        assert!(shortcut("Feche o documento sem salvar", &talk).is_none());
        assert!(shortcut("Feche sem salvar", &[]).is_none());
        // Closed only while that is the document in front.
        assert_eq!(named("Feche o documento contrato no Editor de Texto sem salvar").as_deref(), Some("contrato"));
        assert!(is_same_document("sem titulo", "Sem Título") && is_same_document("Contrato", "contrato.txt"));
        // Real case on a GitHub Mac: TextEdit numbers each new document.
        assert!(is_same_document("Sem Título", "Untitled") && is_same_document("Sem Título", "Untitled 2"));
        assert!(is_same_document("sem título 2", "Sem Título 2") && !is_same_document("sem título 2", "Sem Título 3"));
        assert!(!is_same_document("sem título 2", "Sem Título") && !is_same_document("Sem Título", "Sem título de propriedade"));
        assert!(!is_same_document("contrato", "Sem Título") && !is_same_document("contrato", "contrato 2"));
    }

    #[test]
    fn a_panel_is_about_the_document_that_it_names() {
        let element = |role: &str, title: &str| crate::models::UiElement {
            id: String::new(),
            role: role.into(),
            title: title.into(),
            value: None,
            checked: None,
            bounds: Default::default(),
        };
        // As a real Mac describes it.
        let mut screen = ScreenContext {
            active_app: "TextEdit".into(),
            window_title: "Save".into(),
            elements: vec![
                element("AXStaticText", "Do you want to keep this new document “Untitled 2”?"),
                element("AXButton", "Delete"),
            ],
            ..Default::default()
        };
        assert_eq!(object_on_screen(&screen).as_deref(), Some("Untitled 2"));
        screen.elements.clear();
        screen.window_title = "Contrato.rtf — Editado".into();
        assert_eq!(object_on_screen(&screen).as_deref(), Some("Contrato.rtf"));
    }

    #[test]
    fn the_key_of_the_calculator_is_not_the_result() {
        let element = |role: &str, title: &str| crate::models::UiElement {
            id: String::new(),
            role: role.into(),
            title: title.into(),
            value: None,
            checked: None,
            bounds: Default::default(),
        };
        let screen = |elements| ScreenContext { elements, ..Default::default() };
        assert!(!Proof::Number("6".into()).is_on(&screen(vec![element("AXButton", "6")])));
        assert!(Proof::Number("6016".into()).is_on(&screen(vec![element("AXStaticText", "\u{200e}6.016")])));
        assert!(!Proof::Number("6016".into()).is_on(&screen(vec![element("AXStaticText", "128×47")])));
    }
}
