//! What the AI says is compared with what really happened before it reaches the person.

use crate::models::{AgentAction, Answer, ScreenContext};
use regex::Regex;
use std::sync::OnceLock;

macro_rules! pattern {
    ($text:expr) => {{
        static FOUND: OnceLock<Regex> = OnceLock::new();
        FOUND.get_or_init(|| Regex::new($text).unwrap())
    }};
}

/// "Abri a busca", "Pronto, pesquisei": says that something was done on the Mac.
pub fn claims_an_act(say: &str) -> bool {
    pattern!(concat!(
        r"(?i)(?:^|[.!:;,]\s*|\b(?:já|eu|e)\s+)(?:pronto\W+)?",
        r"(?:abri|pesquisei|busquei|procurei|cliquei|digitei|escrevi|enviei|mandei|apaguei|exclu[ií]|criei|salvei|movi|",
        r"mudei|alterei|troquei|copiei|colei|baixei|instalei|fechei|renomeei|organizei|marquei|agendei|toquei|liguei|desliguei|",
        r"i(?:'ve| have)? (?:opened|searched|clicked|typed|sent|deleted|created|saved|moved|changed))\b"
    ))
    .is_match(say)
}

/// "O que você fez?": here talking about past acts is the answer.
pub fn asks_about_the_past(goal: &str) -> bool {
    pattern!(r"(?i)\b(?:você|vc|tu)\b.*\b(?:fez|abriu|pesquisou|clicou|enviou|mandou|escreveu|mudou|apagou|criou|salvou)\b").is_match(goal)
}

/// Wants to know something, instead of having something done.
pub fn is_question(goal: &str) -> bool {
    let goal = goal.trim();
    pattern!(concat!(
        r"(?i)^(?:(?:oi|ol[aá]|e|me)\W+)?(?:(?:me\s+)?(?:diga|diz|fala|fale|conta)\s+)?",
        r"(?:qual|quais|quanto|quantos|quantas|quando|quem|onde|por\s+qu[eê]|que\s+(?:horas|dia)|o\s+que|como\s+(?:est[aá]|fica|foi|vai))\b"
    ))
    .is_match(goal)
        // "E em Guarulhos na segunda?" asks too. "Pode abrir o YouTube?" is a request.
        || (goal.ends_with('?')
            && !pattern!(r"(?i)\b(?:pode|poderia|consegue|conseguiria|abr\w*|fech\w*|escrev\w*|clic\w*|mand\w*|envi\w*|cri\w*|apag\w*|faz(?:er)?|faça|toca\w*|salv\w*|dá para|dá pra|can you|could you)\b").is_match(goal))
        || pattern!(r"(?i)\b(?:vai chover|vai fazer (?:sol|frio|calor)|quanto (?:est[aá]|t[aá]|custa|vale|foi))\b").is_match(goal)
        || pattern!(r"(?i)^(?:a\s+)?previs[aã]o do tempo\b").is_match(goal)
}

/// Speaks of what is in front of the person, so the first thing is to look at it.
pub fn is_about_the_window(goal: &str) -> bool {
    pattern!(concat!(
        r"(?i)\b(?:aqui|aí|isso|isto|esse|essa|esses|essas|este|esta|estes|estas|desse|dessa|deste|desta|nesse|nessa|neste|nesta|",
        r"tela|janela|página|aba|botão|botao|menu|campo|selecion\w*|aberto|aberta|this|here|screen|window|button)\b"
    ))
    .is_match(goal)
}

/// "Vou abrir", "Abrindo", "Escrevendo...": says what comes next, not how it ended.
fn is_a_plan(say: &str) -> bool {
    if say.trim().to_lowercase().starts_with("quando ") {
        return false;
    }
    pattern!(r"(?i)^(?:(?:agora|certo|claro|ok|primeiro|então)\W+)*(?:(?:eu\s+)?vou|vamos|j[aá]\s+vou|deixa eu|\p{L}+(?:ando|endo|indo)|i'?ll|let me)\b")
        .is_match(say.trim())
}

/// Every task ends with what came of it. When the model stopped at its plan, the actions that ran
/// tell the end.
pub fn closing(say: &str, done: &[AgentAction]) -> String {
    if !say.trim().is_empty() && !is_a_plan(say) {
        return say.to_string();
    }
    let acts: Vec<String> = done
        .iter()
        .filter_map(|action| match action {
            AgentAction::OpenApp { app_name } => Some(format!("abri o app {}", one_line(app_name))),
            AgentAction::OpenUrl { .. } => Some("abri a página".to_string()),
            AgentAction::TypeText { text, .. } => Some(format!("escrevi “{}”", one_line(text))),
            AgentAction::Click { target_label: Some(label), .. } => Some(format!("cliquei em “{}”", one_line(label))),
            _ => None,
        })
        .collect();
    match acts.as_slice() {
        [] => "Pronto.".to_string(),
        [one] => format!("Pronto, {one}."),
        [first @ .., last] if first.len() <= 2 => format!("Pronto: {} e {last}.", first.join(", ")),
        [.., last] => format!("Pronto, terminei os passos. Por último, {last}."),
    }
}

/// What the person reads before the actions run. A sentence that already tells them as done waits
/// for the end, and a plan made from the actions takes its place.
pub fn before_acting(say: &str, actions: &[AgentAction]) -> String {
    if actions.is_empty() || !(say.trim().is_empty() || claims_an_act(say)) {
        return say.to_string();
    }
    let mut plans: Vec<String> = Vec::new();
    for action in actions {
        let plan = match action {
            AgentAction::OpenApp { app_name } => format!("abrir o app {}", one_line(app_name)),
            AgentAction::OpenUrl { url, .. } if url.contains("/search?") => "pesquisar na internet".to_string(),
            AgentAction::OpenUrl { .. } => "abrir a página".to_string(),
            AgentAction::TypeText { text, .. } => format!("escrever “{}”", one_line(text)),
            AgentAction::Click { target_label: Some(label), .. } => format!("clicar em “{}”", one_line(label)),
            AgentAction::RunShell { .. } | AgentAction::RunAppleScript { .. } => "rodar um comando".to_string(),
            _ => continue,
        };
        if !plans.contains(&plan) {
            plans.push(plan);
        }
    }
    match plans.as_slice() {
        [] => "Vou fazer isso agora.".to_string(),
        [one] => format!("Vou {one}."),
        [one, two] => format!("Vou {one} e {two}."),
        [one, ..] => format!("Vou {one} e seguir com o resto."),
    }
}

fn one_line(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() > 60 { format!("{}…", line.chars().take(59).collect::<String>()) } else { line }
}

/// One line of at most `max` letters. What does not fit ends on a whole word, with the cut in sight.
fn clean(text: &str, max: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= max {
        return line;
    }
    let start: String = line.chars().take(max - 1).collect();
    let whole = match line.chars().nth(max - 1) {
        Some(' ') => start.as_str(),
        _ => start.rsplit_once(' ').map_or(start.as_str(), |(words, _)| words),
    };
    format!("{}…", whole.trim_end_matches([' ', ',', ';', ':', '.', '·', '-']))
}

fn numbers(text: &str) -> Vec<&str> {
    pattern!(r"\d+(?:[.,:/]\d+)*").find_iter(text).map(|m| m.as_str()).collect()
}

/// The title of the page alone. With more than one profile, Chrome ends its window with the name of
/// the person or of the company: "... - Google Chrome: Loja (loja.com.br)".
pub fn without_browser(title: &str) -> String {
    pattern!(r"(?i)\s+[-–—]\s+(?:google chrome|safari|firefox|mozilla firefox|(?:microsoft )?edge|brave|arc)(?:\s*[:–—-]\s.*)?$")
        .replace(title.trim(), "")
        .to_string()
}

/// The site of a page, from its title. "previsão do tempo Santos domingo 3 de… - Pesquisa Google"
/// is what was asked, and not where the answer came from.
fn site_name(title: &str) -> String {
    let title = without_browser(title);
    if pattern!(r"(?i)(?:pesquisa google|google search|^google)$").is_match(title.trim()) {
        return "Google".to_string();
    }
    pattern!(r"\s+[-–—|·]\s+").split(&title).last().unwrap_or_default().trim().to_string()
}

/// The highlighted answer goes on screen only when its numbers are on the page, or when the AI had
/// the picture of the screen to read them from. The site is named only when the page names it.
pub fn checked_answer(answer: Option<Answer>, seen: &ScreenContext) -> Option<Answer> {
    let mut answer = answer?;
    let page = seen.page.as_ref().map(|p| p.text.as_str()).unwrap_or_default();
    let had_picture = seen.screenshot_base64.is_some();
    if page.is_empty() && !had_picture {
        return None;
    }
    let known = numbers(page);
    // "24-29" and "3/1" on one side can be "24" and "29" on the other.
    let is_there = |n: &str| {
        known.iter().any(|k| *k == n || (n.contains([',', '.']) && k.starts_with(n)))
            || n.split('/').all(|part| known.contains(&part))
    };
    if !had_picture {
        if !numbers(&answer.headline).into_iter().all(is_there) {
            return None;
        }
        // Days and dates are often written another way on the page; amounts are not.
        let amounts = pattern!(r"(?:R\$|US\$|€|\$)\s*(\d+(?:[.,]\d+)*)|(\d+(?:[.,]\d+)*)\s*(?:%|°|º)");
        let all = amounts.captures_iter(&answer.detail).all(|c| {
            c.get(1).or_else(|| c.get(2)).is_none_or(|n| is_there(n.as_str()))
        });
        if !all {
            answer.detail.clear();
        }
    }
    let source = clean(&answer.source, 60);
    let named = |place: &str| place.to_lowercase().contains(&source.to_lowercase());
    let site = clean(&site_name(&seen.window_title), 40);
    // A piece of the title is what was searched, and says nothing about who answered.
    let is_known = named(page) && (!named(&seen.window_title) || named(&site));
    answer.source = if !source.is_empty() && is_known { source } else { site };
    answer.headline = clean(&answer.headline, 60);
    answer.detail = clean(&answer.detail, 220);
    Some(answer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::WebPage;

    /// Real case, Jan 1: the note ended in "Alerta amarelo de temp".
    #[test]
    fn a_long_answer_never_ends_inside_a_word() {
        let long = "Campinas, sábado 2/1 · 70% de chance de chuva · Alerta amarelo de tempestades";
        assert_eq!(clean(long, 220), long);
        assert_eq!(clean(long, 70), "Campinas, sábado 2/1 · 70% de chance de chuva · Alerta amarelo de…");
        assert_eq!(clean("um dois, três", 9), "um dois…");
        assert_eq!(clean("palavragigante", 8), "palavra…");
    }

    #[test]
    fn tells_a_claim_from_an_answer() {
        for say in [
            "Abri a busca da previsão para Guarulhos na segunda-feira.",
            "Pronto, pesquisei no Google.",
            "Tudo certo: enviei a mensagem.",
            "Já criei a pasta.",
        ] {
            assert!(claims_an_act(say), "{say}");
        }
        for say in ["Domingo faz 24 a 29 °C em Campinas.", "Vou abrir a busca.", "Não consegui abrir.", "O abril foi quente."] {
            assert!(!claims_an_act(say), "{say}");
        }
        assert!(asks_about_the_past("o que você abriu?"));
        assert!(!asks_about_the_past("Qual a previsão do tempo?"));
    }

    #[test]
    fn tells_a_question_from_a_task() {
        for goal in ["Qual a previsão do tempo pra Campinas no domingo", "vai chover amanhã em Santos?", "me diz quanto está o dólar", "E em Guarulhos na segunda-feira?", "previsão do tempo em Guarulhos na segunda"] {
            assert!(is_question(goal), "{goal}");
        }
        for goal in ["Abra o Safari e pesquise a previsão do tempo", "Pode abrir o YouTube?", "crie uma nota"] {
            assert!(!is_question(goal), "{goal}");
        }
        assert!(is_about_the_window("Qual botão exporta nesta tela?"));
        assert!(!is_about_the_window("Qual a previsão do tempo pra Campinas no domingo"));
    }

    #[test]
    fn a_task_ends_with_what_came_of_it() {
        let open = AgentAction::OpenApp { app_name: "TextEdit".into() };
        let new = AgentAction::PressHotkey { keys: vec!["cmd".into(), "n".into()] };
        let write = AgentAction::TypeText { text: "Teste do OpenDive.".into(), press_enter: false };
        assert_eq!(
            closing("Vou abrir o Editor de Texto e escrever.", &[open.clone(), new.clone(), write]),
            "Pronto: abri o app TextEdit e escrevi “Teste do OpenDive.”."
        );
        assert_eq!(closing("Abrindo o Editor de Texto", &[open]), "Pronto, abri o app TextEdit.");
        assert_eq!(closing("", &[new]), "Pronto.");
        assert_eq!(closing("Escrevi o texto no documento novo.", &[]), "Escrevi o texto no documento novo.");
        assert_eq!(closing("Quando quiser, eu continuo.", &[]), "Quando quiser, eu continuo.");
    }

    /// Real case, Dec 31: "Escrevi" was on screen with only the app open.
    #[test]
    fn nothing_is_told_as_done_before_it_runs() {
        let open = AgentAction::OpenApp { app_name: "TextEdit".into() };
        let write = AgentAction::TypeText { text: "Teste do OpenDive.".into(), press_enter: false };
        let click = AgentAction::Click { x: 1.0, y: 1.0, button: "left".into(), clicks: 1, target_label: Some("Apagar".into()) };
        assert_eq!(
            before_acting("Escrevi “Teste do OpenDive.” no documento.", &[open, write.clone()]),
            "Vou abrir o app TextEdit e escrever “Teste do OpenDive.”."
        );
        assert_eq!(before_acting("Fechei o documento de teste sem salvar.", &[click]), "Vou clicar em “Apagar”.");
        assert_eq!(before_acting("Vou escrever o texto.", &[write]), "Vou escrever o texto.");
        assert_eq!(before_acting("Escrevi o texto.", &[]), "Escrevi o texto.");
    }

    fn weather() -> ScreenContext {
        ScreenContext {
            window_title: "previsão do tempo Guarulhos - Pesquisa Google".into(),
            page: Some(WebPage { text: "Visão geral\nseg. 31° 19°\nChuva: 70%\nGoogle Clima\ndólar 5,4321".into(), loading: false, cut: false }),
            ..Default::default()
        }
    }

    fn answer(headline: &str, detail: &str, source: &str) -> Option<Answer> {
        Some(Answer { headline: headline.into(), detail: detail.into(), source: source.into() })
    }

    #[test]
    fn shows_only_numbers_that_are_on_the_page() {
        let shown = checked_answer(answer("19 a 31 °C", "Guarulhos, segunda 4/1 · 70% de chuva", "Google Clima"), &weather()).unwrap();
        assert_eq!((shown.detail.as_str(), shown.source.as_str()), ("Guarulhos, segunda 4/1 · 70% de chuva", "Google Clima"));

        assert_eq!(checked_answer(answer("18 a 25 °C", "", ""), &weather()), None);
        let shown = checked_answer(answer("19 a 31 °C", "90% de chuva", "Climatempo"), &weather()).unwrap();
        assert_eq!(shown.detail, "");
        assert_eq!(shown.source, "Google");
        // Real case, Dec 31: the source of the forecast was the start of the search itself.
        assert_eq!(site_name("previsão do tempo Santos domingo 3 de janeiro - Pesquisa Google - Google Chrome"), "Google");
        // Real case, Dec 31: the profile of Chrome was told as if it were the site.
        for profile in [" - Google Chrome: Guaru (guarucasa.com.br)", " - Google Chrome – Trabalho", " - Google Chrome - Ana"] {
            assert_eq!(site_name(&format!("previsão do tempo Guarulhos domingo - Pesquisa Google{profile}")), "Google");
        }
        assert_eq!(site_name("Previsão de 15 dias para Santos | Climatempo"), "Climatempo");
        assert_eq!(site_name("Santos (SP) - Wikipédia - Google Chrome"), "Wikipédia");
        assert!(checked_answer(answer("R$ 5,43", "", ""), &weather()).is_some());
        assert_eq!(checked_answer(answer("19 a 31 °C", "", ""), &ScreenContext::default()), None);
    }
}
