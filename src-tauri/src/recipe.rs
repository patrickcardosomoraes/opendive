//! What the person showed once, turned into steps that can be read, changed and repeated.
//!
//! Nothing here touches the Mac. A recipe says what to click by its name and never by its place on
//! the screen, and what to read by the words beside it, so each repetition can be checked.

use crate::models::ScreenContext;
use crate::safety::{evaluate_action_safety, SafetyVerdict};
use crate::models::{AgentAction, AgentMode, SafetyPolicy};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Where the value that changes from one repetition to the next goes.
pub const ITEM: &str = "{item}";
pub const MOST_ITEMS: usize = 50;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Does {
    OpenApp,
    Click { role: String, title: String },
    /// A value on the screen, found by the words beside it, or above it when `below` is true.
    Read { label: String, #[serde(default)] below: bool },
    /// The page before this one.
    Back,
    Write { text: String },
    Press { keys: Vec<String> },
    /// Only the person can do it: a password, for example. What was typed is never kept.
    Person { why: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub id: String,
    pub app: String,
    pub does: Does,
    /// What the screen has to show afterwards. Without it, it is enough that something changed.
    #[serde(default)]
    pub expect: Option<String>,
    /// Repeated for every item. The others run once, before the first one.
    #[serde(default)]
    pub each: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Limits {
    /// Only opens and reads. A step that could change something is refused before it runs.
    pub only_read: bool,
    pub max_items: usize,
    /// An amount above this goes apart, for the person to look at.
    #[serde(default)]
    pub apart_above: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Recipe {
    pub id: String,
    pub name: String,
    pub created_at: DateTime<Utc>,
    pub steps: Vec<Step>,
    /// One repetition for each. Empty when nothing changes from one time to the next.
    #[serde(default)]
    pub items: Vec<String>,
    pub limits: Limits,
}

/// One thing the person did, and what was on the screen just before it.
#[derive(Debug, Clone)]
pub struct Moment {
    pub act: Act,
    pub screen: ScreenContext,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    Click { role: String, title: String },
    /// Copying a value is how the person shows what to read.
    Copied { text: String },
    /// What a field has after the person wrote in it. The keys themselves are never listened to.
    Wrote { text: String },
    /// A password field. Not even its length is known here.
    Secret,
    Press { keys: Vec<String> },
}

impl Act {
    /// For the list that grows while the person shows the task.
    pub fn told(&self) -> String {
        match self {
            Act::Click { title, .. } => format!("Clicou em “{title}”"),
            Act::Copied { text } => format!("Copiou “{}”", safe_to_keep(text).unwrap_or("algo que não guardei")),
            Act::Wrote { text } => format!("Escreveu “{}”", safe_to_keep(text).unwrap_or("algo que não guardei")),
            Act::Secret => "Digitou uma senha, que não gravei".to_string(),
            Act::Press { keys } if goes_back(keys) => "Voltou para a página anterior".to_string(),
            Act::Press { keys } => format!("Usou o atalho {}", keys.join(" + ")),
        }
    }
}

/// None for what should not stay in a file: card numbers, access keys and long codes.
pub fn safe_to_keep(text: &str) -> Option<&str> {
    let words = || text.split_whitespace();
    let is_key = |w: &str| {
        w.len() >= 20
            && w.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
            && w.chars().any(|c| c.is_ascii_digit())
            && w.chars().any(|c| c.is_ascii_alphabetic())
    };
    (!words().any(is_key) && !has_card_number(text)).then_some(text)
}

fn has_card_number(text: &str) -> bool {
    let mut run = Vec::new();
    for c in text.chars().chain(['x']) {
        if let Some(d) = c.to_digit(10) {
            run.push(d);
        } else if !matches!(c, ' ' | '-') || run.is_empty() {
            if (13..=19).contains(&run.len()) && passes_luhn(&run) {
                return true;
            }
            run.clear();
        }
    }
    false
}

fn passes_luhn(digits: &[u32]) -> bool {
    let sum: u32 = digits
        .iter()
        .rev()
        .enumerate()
        .map(|(i, d)| if i % 2 == 0 { *d } else if d * 2 > 9 { d * 2 - 9 } else { d * 2 })
        .sum();
    sum % 10 == 0
}

/// Names compared as a person would: spaces and capitals do not matter.
pub fn same(a: &str, b: &str) -> bool {
    let plain = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    plain(a) == plain(b)
}

/// Everything that can be read on the screen, line by line.
pub fn text_of(screen: &ScreenContext) -> String {
    if let Some(page) = &screen.page {
        return page.text.clone();
    }
    let mut lines: Vec<(f64, f64, String)> = screen
        .elements
        .iter()
        .filter(|e| ["AXStaticText", "AXTextArea", "AXTextField"].contains(&e.role.as_str()))
        .map(|e| (e.bounds.y, e.bounds.x, e.value.clone().unwrap_or_else(|| e.title.clone())))
        .collect();
    lines.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let mut text = String::new();
    let mut last_y = f64::MIN;
    for (y, _, piece) in lines {
        if !text.is_empty() {
            text.push(if (y - last_y).abs() < 6.0 { ' ' } else { '\n' });
        }
        text.push_str(&piece);
        last_y = y;
    }
    text
}

/// The words that tell which value this is: before it on the line, or the line above it.
fn label_of(text: &str, value: &str) -> Option<(String, bool)> {
    let value = value.trim();
    if value.is_empty() || value.contains('\n') {
        return None;
    }
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    // The whole line was copied, or only the end of the value: what counts is still what is before the colon.
    let named = |l: &&&str| {
        let (name, rest) = l.split_once(':')?;
        (l.ends_with(value) && rest.trim() != value && name.chars().any(char::is_alphabetic) && !rest.trim().is_empty())
            .then(|| (name.trim().to_string(), false))
    };
    if let Some(found) = lines.iter().find(|l| l.ends_with(value)).as_ref().and_then(named) {
        return Some(found);
    }
    let at = lines.iter().position(|l| l.ends_with(value))?;
    let clean = |t: &str| t.trim().trim_end_matches([':', '-', '–']).trim().to_string();
    let before = clean(lines[at].strip_suffix(value)?);
    if before.chars().any(char::is_alphabetic) {
        return Some((before, false));
    }
    let above = clean(lines.get(at.checked_sub(1)?)?);
    above.chars().any(char::is_alphabetic).then_some((above, true))
}

#[derive(Debug, Clone, PartialEq)]
pub enum Reading {
    /// The value, and the line it came from.
    Found { value: String, line: String },
    Missing,
    /// The same words appear with different values.
    Unclear,
}

pub fn read(text: &str, label: &str, below: bool) -> Reading {
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let mut found: Vec<(String, String)> = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if below {
            if same(line.trim_end_matches(':'), label) {
                if let Some(next) = lines.get(i + 1) {
                    found.push((next.to_string(), format!("{line} {next}")));
                }
            }
        } else if let Some(rest) = after_label(line, label) {
            found.push((rest.to_string(), line.to_string()));
        }
    }
    found.dedup_by(|a, b| a.0 == b.0);
    match found.len() {
        0 => Reading::Missing,
        1 => {
            let (value, line) = found.remove(0);
            if value.is_empty() { Reading::Missing } else { Reading::Found { value, line } }
        }
        _ => Reading::Unclear,
    }
}

/// "Valor total: R$ 10,00" for "Valor total", but not "Valor total sem frete: R$ 9,00".
fn after_label<'a>(line: &'a str, label: &str) -> Option<&'a str> {
    let mut rest = line.char_indices();
    let mut wanted = label.chars();
    let mut end = 0;
    for want in wanted.by_ref() {
        let (at, got) = rest.next()?;
        if !got.to_lowercase().eq(want.to_lowercase()) {
            return None;
        }
        end = at + got.len_utf8();
    }
    let rest = &line[end..];
    let value = rest.trim_start_matches([':', '-', '–', ' ']);
    let marked = rest.trim_start().starts_with([':', '-', '–']);
    let is_value = value.starts_with(|c: char| c.is_ascii_digit() || c == 'R' && value.starts_with("R$"));
    (marked || is_value || rest.trim().is_empty()).then_some(value)
}

/// "R$ 1.250,00" as a number.
pub fn amount(text: &str) -> Option<f64> {
    let rest = text.trim().strip_prefix("R$")?.trim();
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit() || ".,".contains(*c)).collect();
    digits.replace('.', "").replace(',', ".").parse().ok()
}

/// The first number of a name, which is usually what changes: "1042" in "Nota 1042".
fn number_in(title: &str) -> Option<&str> {
    let start = title.find(|c: char| c.is_ascii_digit())?;
    let rest = &title[start..];
    let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || "-./".contains(c))).unwrap_or(rest.len());
    Some(rest[..end].trim_end_matches(['.', '-', '/'])).filter(|n| !n.is_empty())
}

/// The other things on the screen named like the one that was shown: "Nota 1043" for "Nota 1042".
fn others_like(screen: &ScreenContext, role: &str, title: &str, number: &str) -> Vec<String> {
    let Some((before, after)) = title.split_once(number) else { return Vec::new() };
    let mut items: Vec<String> = Vec::new();
    for e in screen.elements.iter().filter(|e| e.role == role) {
        let Some(item) = number_in(&e.title) else { continue };
        if e.title == format!("{before}{item}{after}") && !items.iter().any(|i| i == item) {
            items.push(item.to_string());
        }
    }
    items
}

fn shows(screen: &ScreenContext, text: &str) -> bool {
    screen.window_title.contains(text) || text_of(screen).contains(text)
}

/// Writes the steps from what the person showed. `end` is the screen when they said it was over.
pub fn draft(moments: &[Moment], end: &ScreenContext) -> Result<Recipe, String> {
    let mut steps: Vec<Step> = Vec::new();
    let mut items: Vec<String> = Vec::new();
    let mut shown: Option<String> = None;
    let mut started_at: Option<String> = None;
    let mut only_read = true;
    let mut pages_deep = 0usize;
    let mut app = String::new();

    for (i, Moment { act, screen }) in moments.iter().enumerate() {
        let after = moments.get(i + 1).map(|m| &m.screen).unwrap_or(end);
        if screen.active_app != app {
            app = screen.active_app.clone();
            steps.push(step(&app, Does::OpenApp, shown.is_some()));
        }
        let with_item = |text: &str| match &shown {
            Some(item) => text.replace(item.as_str(), ITEM),
            None => text.to_string(),
        };
        match act {
            Act::Click { role, title } => {
                let names = |s: &ScreenContext| s.elements.iter().map(|e| e.title.clone()).collect::<Vec<_>>();
                let moved = after.window_title != screen.window_title || after.page != screen.page;
                // A press on a text is usually the start of a selection, not a step.
                // A page that was still loading changes by itself, so what was copied next has the last word.
                let copies_it = matches!(moments.get(i + 1).map(|m| &m.act), Some(Act::Copied { text }) if text.contains(title.trim()) || title.contains(text.trim()));
                let selects = role == "AXStaticText" && (copies_it || !moved && names(after) == names(screen));
                // Pressed again because the first time did nothing: it is one step.
                let again = !moved && moments.get(i + 1).is_some_and(|m| m.act == *act);
                if title.trim().is_empty() || selects || again {
                    continue;
                }
                if shown.is_none() {
                    if let Some(number) = number_in(title) {
                        let like = others_like(screen, role, title, number);
                        if like.len() > 1 || shows(after, number) && !shows(screen, number) {
                            items = if like.is_empty() { vec![number.to_string()] } else { like };
                            shown = Some(number.to_string());
                            started_at = Some(screen.window_title.clone());
                        }
                    }
                }
                let mut new = step(&app, Does::Click { role: role.clone(), title: match &shown {
                    Some(item) => title.replace(item.as_str(), ITEM),
                    None => title.clone(),
                } }, shown.is_some());
                new.expect = shown.as_ref().filter(|item| moved && shows(after, item)).map(|_| ITEM.to_string());
                if shown.is_some() && moved && screen.page.is_some() {
                    pages_deep += 1;
                }
                steps.push(new);
            }
            Act::Copied { text } => {
                let Some(text) = safe_to_keep(text) else {
                    steps.push(step(&app, Does::Person { why: "Copiar um dado que não guardei, por segurança".into() }, shown.is_some()));
                    continue;
                };
                let Some((label, below)) = label_of(&text_of(screen), text) else { continue };
                let read = Does::Read { label: with_item(&label), below };
                if !steps.iter().any(|s| s.does == read) {
                    steps.push(step(&app, read, shown.is_some()));
                }
            }
            Act::Wrote { text } => {
                only_read = false;
                steps.push(step(&app, match safe_to_keep(text) {
                    Some(text) => Does::Write { text: with_item(text) },
                    None => Does::Person { why: "Digitar um dado que não guardei, por segurança".into() },
                }, shown.is_some()));
            }
            Act::Secret => {
                steps.push(step(&app, Does::Person { why: "Digitar a sua senha".into() }, shown.is_some()));
            }
            Act::Press { keys } if goes_back(keys) => {
                pages_deep = pages_deep.saturating_sub(1);
                steps.push(step(&app, Does::Back, shown.is_some()));
            }
            Act::Press { keys } => {
                only_read = false;
                steps.push(step(&app, Does::Press { keys: keys.clone() }, shown.is_some()));
            }
        }
    }
    if steps.iter().all(|s| s.does == Does::OpenApp) {
        return Err("Não vi nenhum passo. Clique e copie como faria normalmente, e depois toque em Terminar.".into());
    }
    // The next one starts from the list, so each has to end there.
    if started_at.is_some_and(|title| title != end.window_title) {
        for _ in 0..pages_deep {
            steps.push(step(&app, Does::Back, true));
        }
    }
    let name = match (&shown, steps.iter().any(|s| matches!(s.does, Does::Read { .. }))) {
        (Some(_), true) => format!("Ler {}", steps.iter().find_map(|s| match &s.does {
            Does::Click { title, .. } if title.contains(ITEM) => Some(title.replace(ITEM, "").trim().to_lowercase()),
            _ => None,
        }).filter(|t| !t.is_empty()).unwrap_or_else(|| "itens".into())),
        _ => format!("Tarefa no {app}"),
    };
    Ok(Recipe {
        id: uuid::Uuid::new_v4().to_string(),
        name,
        created_at: Utc::now(),
        limits: Limits { only_read, max_items: items.len().clamp(1, MOST_ITEMS), apart_above: None },
        items,
        steps,
    })
}

fn step(app: &str, does: Does, each: bool) -> Step {
    Step { id: uuid::Uuid::new_v4().to_string(), app: app.to_string(), does, expect: None, each }
}

fn goes_back(keys: &[String]) -> bool {
    matches!(keys, [cmd, key] if cmd == "cmd" && (key == "[" || key == "left"))
}

/// The other way back, for when the keyboard is in a field. The place of this key changes with the
/// language of the keyboard, so it comes second.
pub fn other_way_back() -> AgentAction {
    AgentAction::PressHotkey { keys: vec!["cmd".into(), "[".into()] }
}

/// Words on a button that only opens or shows something.
const ONLY_SHOWS: [&str; 16] = [
    "abrir", "ver", "mostrar", "exibir", "detalhes", "visualizar", "próxim", "anterior", "voltar", "expandir",
    "open", "view", "show", "details", "next", "previous",
];
const ONLY_OPENS: [&str; 6] =
    ["AXLink", "AXStaticText", "AXTabButton", "AXTextField", "AXTextArea", "AXSearchField"];

impl Step {
    pub fn action(&self, item: &str) -> Option<AgentAction> {
        Some(match &self.does {
            Does::OpenApp => AgentAction::OpenApp { app_name: self.app.clone() },
            Does::Click { title, .. } => AgentAction::Click {
                x: 0.0,
                y: 0.0,
                button: "left".into(),
                clicks: 1,
                target_label: Some(title.replace(ITEM, item)),
            },
            Does::Back => AgentAction::PressHotkey { keys: vec!["cmd".into(), "left".into()] },
            Does::Write { text } => AgentAction::TypeText { text: text.replace(ITEM, item), press_enter: false },
            Does::Press { keys } => AgentAction::PressHotkey { keys: keys.clone() },
            Does::Read { .. } | Does::Person { .. } => return None,
        })
    }

    /// What it does, for the person, before it happens.
    pub fn told(&self, item: &str) -> String {
        match &self.does {
            Does::OpenApp => format!("Abrir o {}", self.app),
            Does::Click { title, .. } => format!("Clicar em “{}”", title.replace(ITEM, item)),
            Does::Read { label, .. } => format!("Ler “{}”", label.replace(ITEM, item)),
            Does::Back => "Voltar para a página anterior".into(),
            Does::Write { text } => format!("Escrever “{}”", text.replace(ITEM, item)),
            Does::Press { keys } => format!("Usar o atalho {}", keys.join(" + ")),
            Does::Person { why } => format!("Você: {}", lower_first(why)),
        }
    }

    pub fn done(&self, item: &str) -> String {
        match &self.does {
            Does::OpenApp => format!("Abri o {}", self.app),
            Does::Click { title, .. } => format!("Cliquei em “{}”", title.replace(ITEM, item)),
            Does::Read { label, .. } => format!("Li “{}”", label.replace(ITEM, item)),
            Does::Back => "Voltei para a página anterior".into(),
            Does::Write { text } => format!("Escrevi “{}”", text.replace(ITEM, item)),
            Does::Press { keys } => format!("Usei o atalho {}", keys.join(" + ")),
            Does::Person { .. } => "Você fez a sua parte".into(),
        }
    }

    /// Why a recipe that only reads cannot have this step. None when it can.
    pub fn could_change(&self, item: &str) -> Option<String> {
        match &self.does {
            Does::Write { .. } => return Some(format!("{} muda o que está na tela", self.told(item))),
            Does::Press { .. } => return Some(format!("{} pode mudar alguma coisa", self.told(item))),
            Does::Click { role, title } => {
                let lower = title.to_lowercase();
                let shows = ONLY_OPENS.contains(&role.as_str()) || ONLY_SHOWS.iter().any(|w| lower.split_whitespace().any(|t| t.starts_with(w)));
                if !shows {
                    return Some(format!("“{}” é um controle que pode mudar alguma coisa", title.replace(ITEM, item)));
                }
            }
            _ => {}
        }
        // The strictest version of the usual rules, whatever is chosen in the settings.
        let action = self.action(item)?;
        (evaluate_action_safety(&action, AgentMode::Copilot, &SafetyPolicy::default()) != SafetyVerdict::Allow)
            .then(|| format!("{} não é só leitura", self.told(item)))
    }
}

fn lower_first(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|c| c.to_lowercase().chain(chars).collect()).unwrap_or_default()
}

impl Recipe {
    /// After the person changed it. Says what is wrong in words, instead of failing later.
    pub fn check(&mut self) -> Result<(), String> {
        self.name = self.name.trim().chars().take(60).collect();
        if self.name.is_empty() {
            return Err("Dê um nome para a tarefa.".into());
        }
        let mut items: Vec<String> = Vec::new();
        for item in self.items.iter().map(|i| i.trim()).filter(|i| !i.is_empty()) {
            if !items.iter().any(|i| i == item) {
                items.push(item.to_string());
            }
        }
        self.items = items;
        let uses_item = self.steps.iter().any(|s| match &s.does {
            Does::Click { title: text, .. } | Does::Write { text } | Does::Read { label: text, .. } => text.contains(ITEM),
            _ => false,
        });
        if uses_item && self.items.is_empty() {
            return Err("Diga pelo menos um item para repetir.".into());
        }
        if self.items.len() > MOST_ITEMS {
            return Err(format!("São {} itens, e o máximo por vez é {MOST_ITEMS}.", self.items.len()));
        }
        if self.steps.is_empty() || self.steps.iter().all(|s| s.does == Does::OpenApp) {
            return Err("A tarefa ficou sem passos.".into());
        }
        if self.limits.apart_above.is_some_and(|v| !v.is_finite() || v < 0.0) {
            return Err("O valor para separar não é válido.".into());
        }
        self.limits.max_items = self.limits.max_items.clamp(1, MOST_ITEMS);
        Ok(())
    }

    /// The ones of this time, within the limit.
    pub fn this_time(&self) -> Vec<String> {
        if self.items.is_empty() {
            return vec![String::new()];
        }
        self.items.iter().take(self.limits.max_items).cloned().collect()
    }
}

/// Recipes and receipts, in files that only this person can open and that never leave the Mac.
#[derive(Debug, Clone)]
pub struct RecipeStore {
    folder: PathBuf,
}

impl RecipeStore {
    pub fn new(folder: PathBuf) -> Self {
        Self { folder }
    }

    pub fn default_store() -> Self {
        Self::new(dirs::data_local_dir().unwrap_or_else(|| PathBuf::from(".")).join("opendive").join("recipes"))
    }

    fn file(&self, kind: &str, id: &str) -> Result<PathBuf, String> {
        // The id comes back from the window: it can never be a path.
        uuid::Uuid::parse_str(id).map_err(|_| "Tarefa desconhecida.".to_string())?;
        Ok(self.folder.join(format!("{kind}-{id}.json")))
    }

    pub fn save(&self, recipe: &Recipe) -> Result<(), String> {
        self.write("recipe", &recipe.id, recipe)
    }

    pub fn save_receipt(&self, id: &str, receipt: &impl Serialize) -> Result<(), String> {
        self.write("receipt", id, receipt)
    }

    fn write(&self, kind: &str, id: &str, what: &impl Serialize) -> Result<(), String> {
        use std::io::Write;
        let failed = |e: std::io::Error| format!("Não consegui guardar: {e}");
        let file = self.file(kind, id)?;
        std::fs::create_dir_all(&self.folder).map_err(failed)?;
        let json = serde_json::to_string_pretty(what).map_err(|e| e.to_string())?;
        let half = file.with_extension("tmp");
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options.open(&half).and_then(|mut f| f.write_all(json.as_bytes())).map_err(failed)?;
        std::fs::rename(&half, &file).map_err(failed)
    }

    pub fn load(&self, id: &str) -> Result<Recipe, String> {
        let raw = std::fs::read_to_string(self.file("recipe", id)?).map_err(|_| "Não achei essa tarefa.".to_string())?;
        serde_json::from_str(&raw).map_err(|_| "Não consegui ler essa tarefa.".to_string())
    }

    /// The newest first.
    pub fn list(&self) -> Vec<Recipe> {
        let mut all: Vec<Recipe> = std::fs::read_dir(&self.folder)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|f| f.file_name().to_string_lossy().starts_with("recipe-"))
            .filter_map(|f| serde_json::from_str(&std::fs::read_to_string(f.path()).ok()?).ok())
            .collect();
        all.sort_by_key(|r| std::cmp::Reverse(r.created_at));
        all
    }

    pub fn delete(&self, id: &str) -> Result<(), String> {
        std::fs::remove_file(self.file("recipe", id)?).map_err(|e| format!("Não consegui apagar: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Rect, UiElement, WebPage};

    pub fn screen(app: &str, title: &str, text: &str, links: &[&str]) -> ScreenContext {
        ScreenContext {
            active_app: app.into(),
            window_title: title.into(),
            page: Some(WebPage { text: text.into(), loading: false, cut: false }),
            elements: links
                .iter()
                .enumerate()
                .map(|(i, l)| UiElement {
                    id: format!("ax-{i}"),
                    role: "AXLink".into(),
                    title: l.to_string(),
                    value: None,
                    checked: None,
                    bounds: Rect { x: 10.0, y: 40.0 * i as f64, width: 90.0, height: 20.0 },
                })
                .collect(),
            ..Default::default()
        }
    }

    const NOTE: &str = "Nota fiscal 1042\nFornecedor: Tecidos Aurora\nValor total: R$ 1.250,00\nVencimento\n10/01/2027";

    fn shown() -> (Vec<Moment>, ScreenContext) {
        let list = screen("Safari", "Notas de teste", "Nota 1042\nNota 1043\nNota 1044", &["Nota 1042", "Nota 1043", "Nota 1044", "Ajuda"]);
        let note = screen("Safari", "Nota fiscal 1042", NOTE, &["Pagar"]);
        let copy = |text: &str| Moment { act: Act::Copied { text: text.into() }, screen: note.clone() };
        let click = Moment { act: Act::Click { role: "AXLink".into(), title: "Nota 1042".into() }, screen: list };
        (vec![click, copy("Tecidos Aurora"), copy("R$ 1.250,00"), copy("10/01/2027")], note)
    }

    #[test]
    fn one_example_becomes_steps_for_all_the_others() {
        let (moments, end) = shown();
        let recipe = draft(&moments, &end).unwrap();
        assert_eq!(recipe.items, ["1042", "1043", "1044"]);
        assert!(recipe.limits.only_read);
        assert_eq!(recipe.name, "Ler nota");
        let told: Vec<String> = recipe.steps.iter().map(|s| s.told("1043")).collect();
        assert_eq!(told, [
            "Abrir o Safari", "Clicar em “Nota 1043”", "Ler “Fornecedor”", "Ler “Valor total”", "Ler “Vencimento”",
            "Voltar para a página anterior",
        ]);
        assert_eq!(recipe.steps.iter().map(|s| s.each).collect::<Vec<_>>(), [false, true, true, true, true, true]);
        assert_eq!(recipe.steps[1].expect.as_deref(), Some(ITEM));
        assert_eq!(recipe.steps[4].does, Does::Read { label: "Vencimento".into(), below: true });
        // Showing the way back too does not go back twice.
        let mut moments = moments;
        moments.push(Moment { act: Act::Press { keys: vec!["cmd".into(), "[".into()] }, screen: end });
        let again = draft(&moments, &moments[0].screen.clone()).unwrap();
        assert_eq!(again.steps.iter().filter(|s| s.does == Does::Back).count(), 1);
    }

    #[test]
    fn selecting_a_text_is_not_a_step_and_the_whole_line_is_fine_too() {
        let (mut moments, end) = shown();
        for text in ["Tecidos Aurora", "R$ 1.250,00"] {
            moments.insert(1, Moment { act: Act::Click { role: "AXStaticText".into(), title: text.into() }, screen: end.clone() });
        }
        moments.insert(0, moments[0].clone());
        assert_eq!(draft(&moments, &end).unwrap().steps.len(), 6);
        // Real case, Jan 1: the page was still loading, so it changed by itself between the press and the copy.
        let (mut moments, end) = shown();
        let half = screen("Safari", "Nota fiscal 1042", "Nota fiscal 1042\nFornecedor: Tecidos Aurora", &[]);
        moments.insert(1, Moment { act: Act::Click { role: "AXStaticText".into(), title: "Tecidos Aurora".into() }, screen: half });
        assert_eq!(draft(&moments, &end).unwrap().steps.len(), 6);
        for copied in ["Fornecedor: Tecidos Aurora", "Aurora", "Tecidos Aurora"] {
            assert_eq!(label_of(NOTE, copied), Some(("Fornecedor".into(), false)), "{copied}");
        }
        assert_eq!(label_of(NOTE, "10/01/2027"), Some(("Vencimento".into(), true)));
    }

    #[test]
    fn passwords_and_cards_never_reach_the_recipe() {
        let form = screen("Safari", "Entrar", "Cartão: 4111 1111 1111 1111", &[]);
        let acts = [
            Act::Secret,
            Act::Wrote { text: "4111 1111 1111 1111".into() },
            Act::Copied { text: "4111 1111 1111 1111".into() },
            Act::Wrote { text: "token sk-live-9f8e7d6c5b4a39281706".into() },
        ];
        let moments: Vec<_> = acts.into_iter().map(|act| Moment { act, screen: form.clone() }).collect();
        let recipe = draft(&moments, &form).unwrap();
        let json = serde_json::to_string(&recipe).unwrap();
        assert!(!json.contains("4111") && !json.contains("sk-live"), "{json}");
        assert_eq!(recipe.steps.iter().filter(|s| matches!(s.does, Does::Person { .. })).count(), 4);
        assert!(moments.iter().all(|m| !m.act.told().contains("4111")));
        // An invoice number, a tax number and a price are not secrets.
        for text in ["1042", "12.345.678/0001-95", "R$ 1.250,00", "Tecidos Aurora"] {
            assert_eq!(safe_to_keep(text), Some(text));
        }
    }

    #[test]
    fn reads_by_the_words_beside_the_value() {
        let found = |v: &str, l: &str| Reading::Found { value: v.into(), line: l.into() };
        assert_eq!(read(NOTE, "Valor total", false), found("R$ 1.250,00", "Valor total: R$ 1.250,00"));
        assert_eq!(read(NOTE, "fornecedor", false), found("Tecidos Aurora", "Fornecedor: Tecidos Aurora"));
        assert_eq!(read(NOTE, "Vencimento", true), found("10/01/2027", "Vencimento 10/01/2027"));
        assert_eq!(read("Valor total sem frete: R$ 9,00", "Valor total", false), Reading::Missing);
        assert_eq!(read("Fornecedor:", "Fornecedor", false), Reading::Missing);
        assert_eq!(read("Valor total: R$ 1,00\nValor total: R$ 2,00", "Valor total", false), Reading::Unclear);
        assert_eq!(amount("R$ 1.250,00"), Some(1250.0));
        assert_eq!(amount("1250"), None);
    }

    #[test]
    fn only_reading_refuses_what_could_change_something() {
        let click = |role: &str, title: &str| step("Safari", Does::Click { role: role.into(), title: title.into() }, true);
        assert!(click("AXLink", "Nota {item}").could_change("1042").is_none());
        assert!(click("AXButton", "Ver detalhes").could_change("").is_none());
        for (role, title) in [("AXButton", "Gerar"), ("AXLink", "Pagar"), ("AXButton", "Ver e excluir"), ("AXCheckBox", "Paga")] {
            assert!(click(role, title).could_change("").is_some(), "{title}");
        }
        assert!(step("Safari", Does::Write { text: "oi".into() }, true).could_change("").is_some());
        assert!(step("Safari", Does::Back, true).could_change("").is_none());
    }

    #[test]
    fn what_the_person_changes_is_checked_before_it_is_kept() {
        let (moments, end) = shown();
        let mut recipe = draft(&moments, &end).unwrap();
        recipe.items = vec![" 1042 ".into(), "1042".into(), "".into(), "1050".into()];
        recipe.check().unwrap();
        assert_eq!(recipe.items, ["1042", "1050"]);
        recipe.limits.max_items = 1;
        assert_eq!(recipe.this_time(), ["1042"]);
        recipe.items.clear();
        assert!(recipe.check().is_err());

        let folder = tempfile::tempdir().unwrap();
        let store = RecipeStore::new(folder.path().join("recipes"));
        recipe.items = vec!["1042".into()];
        store.save(&recipe).unwrap();
        assert_eq!(store.list(), [recipe.clone()]);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let file = std::fs::read_dir(folder.path().join("recipes")).unwrap().next().unwrap().unwrap();
            assert_eq!(file.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        }
        assert!(store.load("../../config").is_err());
        store.delete(&recipe.id).unwrap();
        assert!(store.list().is_empty());
    }
}
