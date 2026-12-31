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

/// "domingo" and "amanhã" become a full date, so the page that opens is about the right day.
fn with_dates(terms: &str, today: chrono::NaiveDate) -> String {
    use chrono::Datelike;
    const MONTHS: [&str; 12] = [
        "janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro",
        "novembro", "dezembro",
    ];
    const DAYS: [&str; 7] = ["segunda", "terça", "quarta", "quinta", "sexta", "sábado", "domingo"];
    static DAY: OnceLock<Regex> = OnceLock::new();
    let day = DAY.get_or_init(|| {
        Regex::new(r"(?i)\b(?:(?:n[oa]|para|pra|de)\s+)?(hoje|amanhã|amanha|segunda|terça|terca|quarta|quinta|sexta|sábado|sabado|domingo)(?:-feira| feira)?(?:$|\s)").unwrap()
    });
    day.replace(terms, |found: &regex::Captures| {
        let said = found[1].to_lowercase().replace("terca", "terça").replace("sabado", "sábado");
        let ahead = match said.as_str() {
            "hoje" => 0,
            "amanhã" | "amanha" => 1,
            name => {
                let wanted = DAYS.iter().position(|d| *d == name).unwrap_or(0) as i64;
                (wanted - i64::from(today.weekday().num_days_from_monday())).rem_euclid(7)
            }
        };
        let date = today + chrono::Duration::days(ahead);
        let name = DAYS[date.weekday().num_days_from_monday() as usize];
        format!("{name} {} de {} de {} ", date.day(), MONTHS[date.month0() as usize], date.year())
    })
    .trim()
    .to_string()
}

/// A question whose answer changes every day: the search opens at once, and the model reads the page.
fn live_question(goal: &str, today: chrono::NaiveDate) -> Option<ModelPlan> {
    static LIVE: OnceLock<Regex> = OnceLock::new();
    let live = LIVE.get_or_init(|| {
        Regex::new(concat!(
            r"(?i)^(?:(?:me\s+)?(?:diga|diz|fala|fale)\s+)?(?:(?:qual|como)\s+(?:é\s+|está\s+|vai\s+ser\s+|fica\s+)?)?(?:a\s+|o\s+)?",
            r"(previs[aã]o\s+do\s+tempo.*|vai\s+chover.*|vai\s+fazer\s+(?:sol|frio|calor).*|cota[cç][aã]o\s+d[oe].*|",
            r"quanto\s+(?:está|esta|tá|ta)\s+(?:o\s+)?(?:d[oó]lar|euro|bitcoin).*)$"
        ))
        .unwrap()
    });
    let terms = live.captures(goal)?.get(1)?.as_str().trim_end_matches(['?', '!', '.', ' ']);
    // Said out loud, "para" comes as "pra".
    let terms = &terms
        .split(' ')
        .map(|word| match word.to_lowercase().as_str() {
            "pra" | "pro" => "para",
            _ => word,
        })
        .collect::<Vec<_>>()
        .join(" ");
    let lower = format!(" {} ", terms.to_lowercase());
    let two_things = [" e ", " depois ", " que vem ", " meu ", " minha ", " se "].iter().any(|w| lower.contains(w));
    if two_things || terms.contains([',', ';', ':', '?']) || lower.contains("próxim") || terms.chars().count() > 80 {
        return None;
    }
    Some(ModelPlan {
        say: "Vou ver isso na internet.".to_string(),
        actions: vec![AgentAction::OpenUrl { url: search_url(&with_dates(terms, today)), app_name: None }],
        done: false,
        ..Default::default()
    })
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
    if let Some(plan) = live_question(&goal, chrono::Local::now().date_naive()) {
        return Some(plan);
    }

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
    fn opens_the_search_of_a_live_question_with_the_full_date() {
        let thursday = chrono::NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        for (goal, search) in [
            ("Qual a previsão do tempo pra Campinas no domingo", "previsão do tempo para Campinas domingo 3 de janeiro de 2027"),
            ("previsão do tempo em Guarulhos na segunda-feira?", "previsão do tempo em Guarulhos segunda 4 de janeiro de 2027"),
            ("Vai chover amanhã em Santos?", "Vai chover sexta 1 de janeiro de 2027 em Santos"),
            ("quanto está o dólar", "quanto está o dólar"),
        ] {
            let plan = live_question(goal, thursday).expect(goal);
            assert!(!plan.done, "a pergunta ainda não foi respondida");
            assert!(matches!(&plan.actions[0], AgentAction::OpenUrl { url, .. } if *url == search_url(search)), "{plan:?}");
        }
        for goal in ["Qual a previsão do tempo e o que tenho na agenda", "Qual a previsão de vendas", "previsão do tempo no próximo mês"] {
            assert!(live_question(goal, thursday).is_none(), "{goal}");
        }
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
