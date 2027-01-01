//! Requests so plain that no model is needed: opening an app or searching the web.
//! They go through the same safety rules as everything else.

use crate::models::{AgentAction, ModelPlan, Turn};
use crate::shortcuts::plain_sum;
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
const APPS: [(&str, &str); 44] = [
    ("ajustes", "System Settings"),
    ("ajustes do sistema", "System Settings"),
    ("ajustes do mac", "System Settings"),
    ("preferências do sistema", "System Settings"),
    ("atalhos", "Shortcuts"),
    ("bolsa", "Stocks"),
    ("bolsas", "Stocks"),
    ("buscar", "FindMy"),
    ("calculadora", "Calculator"),
    ("calendário", "Calendar"),
    ("calendario", "Calendar"),
    ("captura de tela", "Screenshot"),
    ("casa", "Home"),
    ("catálogo de fontes", "Font Book"),
    ("contatos", "Contacts"),
    ("dicionário", "Dictionary"),
    ("editor de texto", "TextEdit"),
    ("textedit", "TextEdit"),
    ("finder", "Finder"),
    ("fotos", "Photos"),
    ("gravador", "VoiceMemos"),
    ("gravador de voz", "VoiceMemos"),
    ("lembretes", "Reminders"),
    ("livros", "Books"),
    ("lupa", "Magnifier"),
    ("mail", "Mail"),
    ("mapas", "Maps"),
    ("mensagens", "Messages"),
    ("monitor de atividade", "Activity Monitor"),
    ("música", "Music"),
    ("musica", "Music"),
    ("notas", "Notes"),
    ("notas autoadesivas", "Stickies"),
    ("pré-visualização", "Preview"),
    ("pré-visualizar", "Preview"),
    ("pre-visualizacao", "Preview"),
    ("visualização", "Preview"),
    ("podcasts", "Podcasts"),
    ("relógio", "Clock"),
    ("relogio", "Clock"),
    ("spotify", "Spotify"),
    ("terminal", "Terminal"),
    ("tempo", "Weather"),
    ("xadrez", "Chess"),
];

fn known(list: &[(&str, &'static str)], name: &str) -> Option<&'static str> {
    list.iter().find(|(said, _)| *said == name).map(|(_, real)| *real)
}

/// The name of the file of an app that people know by another name. macOS shows "Editor de Texto"
/// and only opens "TextEdit".
pub fn app_file_name(said: &str) -> Option<&'static str> {
    let said = said.trim().to_lowercase();
    let said = said.strip_suffix(".app").unwrap_or(&said);
    known(&APPS, said).or_else(|| known(&BROWSERS, said))
}

pub fn search_url(terms: &str) -> String {
    reqwest::Url::parse_with_params("https://www.google.com/search", [("q", terms)])
        .map(|u| u.to_string())
        .unwrap_or_default()
}

fn day() -> &'static Regex {
    static DAY: OnceLock<Regex> = OnceLock::new();
    DAY.get_or_init(|| {
        Regex::new(r"(?i)\b(?:(?:n[oa]|para|pra|de)\s+)?(hoje|amanhã|amanha|segunda|terça|terca|quarta|quinta|sexta|sábado|sabado|domingo)(?:-feira| feira)?(?:$|\s)").unwrap()
    })
}

/// A question about the weather, taken apart.
struct Forecast {
    topic: String,
    place: Option<String>,
    day: Option<String>,
}

/// Place and day in what is left of the sentence. None when there is something else in it.
fn place_and_day(rest: &str) -> Option<(Option<String>, Option<String>)> {
    const NOT_A_PLACE: [&str; 12] =
        ["fim", "final", "semana", "mês", "mes", "ano", "noite", "tarde", "manhã", "manha", "dia", "hora"];
    static PLACE: OnceLock<Regex> = OnceLock::new();
    let place = PLACE.get_or_init(|| Regex::new(r"(?i)^(?:em|n[oa]|para|pra|pro|d[eoa])\s+(\p{L}[\p{L}\s'-]*)$").unwrap());
    let when = day().captures(rest).map(|found| found[1].to_string());
    let rest = day().replace(rest, " ");
    let rest = rest.split_whitespace().collect::<Vec<_>>().join(" ");
    if rest.is_empty() {
        return Some((None, when));
    }
    let name = place.captures(&rest)?.get(1)?.as_str().to_string();
    let words: Vec<String> = name.to_lowercase().split(' ').map(str::to_string).collect();
    if words.len() > 5 || words.iter().any(|w| NOT_A_PLACE.contains(&w.as_str()) || w == "e") {
        return None;
    }
    Some((Some(name), when))
}

fn forecast_asked(said: &str) -> Option<Forecast> {
    static TOPIC: OnceLock<Regex> = OnceLock::new();
    let topic = TOPIC.get_or_init(|| {
        Regex::new(r"(?i)\b(previs[aã]o\s+do\s+tempo|vai\s+chover|vai\s+fazer\s+(?:sol|frio|calor))\b(.*)$").unwrap()
    });
    let found = topic.captures(said)?;
    let (place, day) = place_and_day(found[2].trim())?;
    Some(Forecast { topic: found[1].to_lowercase(), place, day })
}

impl Forecast {
    /// The same question with the place or the day that was just said. None when it says something else.
    fn about(&self, said: &str) -> Option<Forecast> {
        let (place, when) = place_and_day(said)?;
        if place.is_none() && when.is_none() {
            return None;
        }
        Some(Forecast {
            topic: self.topic.clone(),
            place: place.or_else(|| self.place.clone()),
            day: when.or_else(|| self.day.clone()),
        })
    }

    fn in_full(self) -> String {
        let mut whole = self.topic;
        if let Some(place) = self.place {
            whole.push_str(&format!(" em {place}"));
        }
        if let Some(day) = self.day {
            whole.push_str(&format!(" {day}"));
        }
        whole
    }
}

fn without_the_end(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").trim_end_matches(['?', '!', '.', ' ']).to_string()
}

/// "Na verdade, é em Guarulhos", written while the forecast for Campinas is being read. Real case, Jan 1:
/// the AI took 7.9 s only to understand it. Only when the whole sentence is a place or a day: "não é em
/// Campinas" says where it is not, and goes to the AI.
pub fn corrected(said: &str, asked: &str) -> Option<String> {
    static FIX: OnceLock<Regex> = OnceLock::new();
    let fix = FIX.get_or_init(|| {
        Regex::new(concat!(
            r"(?i)^(?:(?:(?:n[aã]o|ops|opa|desculp[ae]|espera|ali[aá]s|corrigindo)\s*[,.:!]|na\s+verdade|ou\s+melhor|melhor|digo|",
            r"(?:eu\s+)?(?:quis|quero|queria)(?:\s+dizer)?|quer\s+dizer|tro(?:ca|que)|mud[ae])[\s,.:]*)*(?:(?:é|era|seria)\s+)?(.+)$"
        ))
        .unwrap()
    });
    // "no Climatempo", "no Safari" and "em inglês" are also corrections, and none of them is a city.
    static A_CITY: OnceLock<Regex> = OnceLock::new();
    let a_city = A_CITY.get_or_init(|| Regex::new(r"^(?i:em|para|pra)\s+\p{Lu}").unwrap());
    let said = without_the_end(said);
    let rest = fix.captures(&said)?.get(1)?.as_str();
    let only_place = day().replace(rest, " ");
    let only_place = only_place.trim();
    let is_scale = ["celsius", "fahrenheit"].iter().any(|s| only_place.to_lowercase().ends_with(s));
    if !only_place.is_empty() && (is_scale || !a_city.is_match(only_place)) {
        return None;
    }
    Some(forecast_asked(&without_the_end(asked))?.about(rest)?.in_full())
}

/// "E em Guarulhos na segunda?" after "Qual a previsão do tempo pra Campinas no domingo" is the same
/// question about another place and day. Without this, the AI would be asked only to understand it.
pub fn follow_up(goal: &str, conversation: &[Turn]) -> Option<String> {
    static NEXT: OnceLock<Regex> = OnceLock::new();
    let next = NEXT.get_or_init(|| Regex::new(r"(?i)^(?:mas\s+)?e\s+(?:a\s+(?:previs[aã]o\s+)?(?:de|para|pra)\s+(?:n[oa]\s+)?)?(.+)$").unwrap());
    let change = |goal: &str, before: &Forecast| before.about(next.captures(goal)?.get(1)?.as_str());
    let mut last: Option<Forecast> = None;
    for turn in conversation.iter().filter(|t| t.from_user) {
        let said = without_the_end(&turn.text);
        last = forecast_asked(&said).or_else(|| last.as_ref().and_then(|before| change(&said, before)));
    }
    Some(change(&without_the_end(goal), last.as_ref()?)?.in_full())
}

/// "domingo" and "amanhã" become a full date, so the page that opens is about the right day.
fn with_dates(terms: &str, today: chrono::NaiveDate) -> String {
    use chrono::Datelike;
    const MONTHS: [&str; 12] = [
        "janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro",
        "novembro", "dezembro",
    ];
    const DAYS: [&str; 7] = ["segunda", "terça", "quarta", "quinta", "sexta", "sábado", "domingo"];
    day().replace(terms, |found: &regex::Captures| {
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
        Regex::new(r"(?i)^(?:abra|abre|abrir)\s+(?:[oa]s?\s+)?(?:app\s+)?([\p{L}\s]+?)[.!]?$").unwrap()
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
    if let Some(plan) = plain_sum(&goal).or_else(|| live_question(&goal, chrono::Local::now().date_naive())) {
        return Some(plan);
    }

    // "Abra o Notas e pesquise reunião" is a search inside that app, not on the web.
    let on_the_web = |found: &regex::Captures| found.get(1).is_none_or(|name| known(&BROWSERS, &name.as_str().to_lowercase()).is_some());
    if let Some(found) = search.captures(&goal).filter(on_the_web) {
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

    // "Abra os Ajustes do Sistema e entre em Geral": the app opens at once, and the rest is decided
    // with it on screen. Real case, Dec 31: 7 to 9 s went only into deciding to open it.
    static OPEN_AND: OnceLock<Regex> = OnceLock::new();
    let open_and = OPEN_AND.get_or_init(|| {
        Regex::new(r"(?i)^(?:abra|abre|abrir)\s+(?:[oa]s?\s+)?(?:app\s+)?([\p{L}\s-]+?)(?:\s+e\s+|,\s*)(\p{L}.*)$").unwrap()
    });
    if let Some(found) = open_and.captures(&goal) {
        let name = found[1].to_lowercase();
        // A browser opens together with its page, in one step.
        let app = known(&APPS, &name)?;
        return Some(ModelPlan {
            say: "Vou abrir o app primeiro.".to_string(),
            actions: vec![AgentAction::OpenApp { app_name: app.to_string() }],
            done: false,
            ..Default::default()
        });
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
        // Real case, Dec 31: "Editor de Texto" failed first, and opened only as "TextEdit".
        assert_eq!(app_file_name("Editor de Texto"), Some("TextEdit"));
        assert_eq!(app_file_name("Ajustes do Sistema"), Some("System Settings"));
        assert_eq!(app_file_name("Figma"), None);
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
    fn a_correction_of_place_or_day_needs_no_ai() {
        let asked = "Qual a previsão do tempo pra Campinas amanhã?";
        for (said, whole) in [
            ("Na verdade, é em Guarulhos", "previsão do tempo em Guarulhos amanhã"),
            ("não, em Santos", "previsão do tempo em Santos amanhã"),
            ("Não, quis dizer no domingo.", "previsão do tempo em Campinas domingo"),
            ("troca para Guarulhos no domingo", "previsão do tempo em Guarulhos domingo"),
            ("ops, pra São Paulo", "previsão do tempo em São Paulo amanhã"),
            ("em Guarulhos", "previsão do tempo em Guarulhos amanhã"),
        ] {
            assert_eq!(corrected(said, asked).as_deref(), Some(whole), "{said}");
            assert!(quick_plan(whole).is_some(), "{whole}");
        }
        for said in [
            "não é em Campinas", "não em Campinas", "não", "pare", "na verdade, quero a cotação do dólar", "não é em Campinas, é em Guarulhos",
            "em Guarulhos e no Rio", "na verdade é em Guarulhos e mande para a Maria", "use o Chrome", "no Chrome, não no Safari", "no Google Chrome",
            "no Climatempo", "em inglês", "em Fahrenheit", "para o Climatempo",
        ] {
            assert_eq!(corrected(said, asked), None, "{said}");
        }
        assert_eq!(corrected("Na verdade, é em Guarulhos", "Procure um hotel em Campinas"), None);
    }

    #[test]
    fn a_follow_up_keeps_what_was_not_said_again() {
        let said = |lines: &[&str]| -> Vec<Turn> {
            lines.iter().flat_map(|l| [Turn { from_user: true, text: l.to_string() }, Turn { from_user: false, text: "19 a 31 °C".into() }]).collect()
        };
        let first = "Qual a previsão do tempo pra Campinas no domingo";
        for (before, goal, whole) in [
            (vec![first], "E em Guarulhos na segunda-feira?", "previsão do tempo em Guarulhos segunda"),
            (vec![first], "e amanhã?", "previsão do tempo em Campinas amanhã"),
            (vec![first], "E em São José dos Campos?", "previsão do tempo em São José dos Campos domingo"),
            (vec![first], "e a de amanhã em Guarulhos?", "previsão do tempo em Guarulhos amanhã"),
            (vec![first, "E em Guarulhos na segunda-feira?"], "e na terça?", "previsão do tempo em Guarulhos terça"),
            (vec!["Vai chover amanhã em Santos?"], "e no domingo?", "vai chover em Santos domingo"),
        ] {
            assert_eq!(follow_up(goal, &said(&before)).as_deref(), Some(whole), "{goal}");
            assert!(quick_plan(whole).is_some(), "{whole}");
        }
        for (before, goal) in [
            (vec![], "E em Guarulhos na segunda-feira?"),
            (vec!["Abra o Editor de Texto"], "E em Guarulhos?"),
            (vec![first, "Abra o Editor de Texto"], "e amanhã?"),
            (vec![first], "e o dólar?"),
            (vec![first], "e no fim de semana?"),
            (vec![first], "e escreva isso no Editor de Texto"),
            (vec![first], "Feche a janela"),
        ] {
            assert_eq!(follow_up(goal, &said(&before)), None, "{goal}");
        }
    }

    #[test]
    fn leaves_everything_else_to_the_model() {
        for goal in [
            "Abra o Safari e pesquise passagens e compre a mais barata",
            "pesquise a nota fiscal da Renner",
            "Abra o arquivo de vendas",
            "Abra o Safari e pesquise meu e-mail",
            "abra",
        ] {
            assert!(quick_plan(goal).is_none(), "{goal}");
        }
    }

    /// Real case, Dec 31: 7 to 9 s went into deciding to open the app that the request names.
    #[test]
    fn the_app_named_first_opens_at_once_and_the_rest_waits_for_the_screen() {
        for (goal, app) in [
            ("Abra os Ajustes do Sistema e entre em Geral, depois em Sobre", "System Settings"),
            ("abra o Notas e pesquise reunião", "Notes"),
        ] {
            let plan = quick_plan(goal).unwrap_or_else(|| panic!("{goal}"));
            assert!(matches!(&plan.actions[..], [AgentAction::OpenApp { app_name }] if app_name == app), "{goal}: {:?}", plan.actions);
            assert!(!plan.done, "the task is not over: {goal}");
        }
        for goal in ["Abra o relatório e mande para a Ana", "Abra a porta e entre"] {
            assert!(quick_plan(goal).is_none(), "{goal}");
        }
    }
}
