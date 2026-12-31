//! Requests so plain that no model is needed: opening an app or searching the web.
//! They go through the same safety rules as everything else.

use crate::models::{AgentAction, ModelPlan};
use regex::Regex;
use std::sync::OnceLock;

/// What people call the app, and what macOS calls it.
const BROWSERS: [(&str, &str); 7] = [
    ("safari", "Safari"),
    ("chrome", "Google Chrome"),
    ("google chrome", "Google Chrome"),
    ("firefox", "Firefox"),
    ("arc", "Arc"),
    ("edge", "Microsoft Edge"),
    ("brave", "Brave Browser"),
];
const APPS: [(&str, &str); 13] = [
    ("calculadora", "Calculator"),
    ("notas", "Notes"),
    ("calendário", "Calendar"),
    ("calendario", "Calendar"),
    ("lembretes", "Reminders"),
    ("fotos", "Photos"),
    ("música", "Music"),
    ("musica", "Music"),
    ("mapas", "Maps"),
    ("editor de texto", "TextEdit"),
    ("textedit", "TextEdit"),
    ("finder", "Finder"),
    ("spotify", "Spotify"),
];

fn known(list: &[(&str, &'static str)], name: &str) -> Option<&'static str> {
    list.iter().find(|(said, _)| *said == name).map(|(_, real)| *real)
}

pub fn search_url(terms: &str) -> String {
    reqwest::Url::parse_with_params("https://www.google.com/search", [("q", terms)])
        .map(|u| u.to_string())
        .unwrap_or_default()
}

/// Only whole sentences with one meaning. Anything longer goes to the model.
pub fn quick_plan(goal: &str) -> Option<ModelPlan> {
    static OPEN: OnceLock<Regex> = OnceLock::new();
    static SEARCH: OnceLock<Regex> = OnceLock::new();
    let open = OPEN.get_or_init(|| {
        Regex::new(r"(?i)^(?:abra|abre|abrir)\s+(?:o\s+|a\s+)?(?:app\s+)?([\p{L}\s]+?)[.!]?$").unwrap()
    });
    let search = SEARCH.get_or_init(|| {
        Regex::new(concat!(
            r"(?i)^(?:(?:abra|abre|abrir)\s+(?:o\s+)?([\p{L}\s]+?)\s+e\s+)?",
            r"(?:pesquise|pesquisa|pesquisar|busque|busca|buscar|procure|procurar)\s+(?:por\s+|sobre\s+)?(?:[ao]s?\s+)?(.+?)",
            r"(\s+no\s+google|\s+na\s+internet)?[.!]?$"
        ))
        .unwrap()
    });
    let goal = goal.split_whitespace().collect::<Vec<_>>().join(" ");

    if let Some(found) = search.captures(&goal) {
        let browser = match found.get(1) {
            Some(name) => Some(known(&BROWSERS, &name.as_str().to_lowercase())?),
            None => None,
        };
        let terms = found.get(2)?.as_str().trim();
        let lower = format!(" {} ", terms.to_lowercase());
        // "e", commas and "meu" mean a second task or something of the person's own.
        let one_thing = ![" e ", " depois ", " meu ", " minha ", " meus ", " minhas ", " nos ", " nas "]
            .iter()
            .any(|w| lower.contains(w))
            && !terms.contains([',', ';', ':', '?']);
        if (browser.is_some() || found.get(3).is_some()) && one_thing && terms.chars().count() <= 80 {
            return Some(ModelPlan {
                say: match browser {
                    Some(b) => format!("Pesquisei {terms} no {b}."),
                    None => format!("Pesquisei {terms} no Google."),
                },
                actions: vec![AgentAction::OpenUrl {
                    url: search_url(terms),
                    app_name: browser.map(str::to_string),
                }],
                done: true,
                ..Default::default()
            });
        }
        return None;
    }

    let name = open.captures(&goal)?.get(1)?.as_str().to_lowercase();
    let app = known(&BROWSERS, &name).or_else(|| known(&APPS, &name))?;
    Some(ModelPlan {
        say: "Pronto, abri.".to_string(),
        actions: vec![AgentAction::OpenApp { app_name: app.to_string() }],
        done: true,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn understands_the_plainest_requests() {
        let plan = quick_plan("Abra o Safari e pesquise a previsão do tempo").unwrap();
        assert!(plan.done);
        match &plan.actions[0] {
            AgentAction::OpenUrl { url, app_name } => {
                assert_eq!(url, "https://www.google.com/search?q=previs%C3%A3o+do+tempo");
                assert_eq!(app_name.as_deref(), Some("Safari"));
            }
            other => panic!("{other:?}"),
        }
        assert!(matches!(
            &quick_plan("abre a calculadora").unwrap().actions[0],
            AgentAction::OpenApp { app_name } if app_name == "Calculator"
        ));
        assert!(quick_plan("pesquise curtina blackout no Google").is_some());
    }

    #[test]
    fn leaves_everything_else_to_the_model() {
        for goal in [
            "Abra o Safari e pesquise passagens e compre a mais barata",
            "pesquise a nota fiscal da Renner",
            "Abra o Notas e pesquise reunião",
            "Abra o arquivo de vendas",
            "Abra o Safari e pesquise meu e-mail",
            "abra",
        ] {
            assert!(quick_plan(goal).is_none(), "{goal}");
        }
    }
}
