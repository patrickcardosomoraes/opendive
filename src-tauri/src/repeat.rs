//! Rehearses and repeats a recipe. No AI here: each step looks for what the person showed, checks it
//! before and after, and stops to ask as soon as the screen is not the expected one.

use super::*;
use crate::recipe::{amount, other_way_back, read, safe_to_keep, same, text_of, Does, Reading, Recipe, Step as RecipeStep, ITEM};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// A rehearsal is a picture of the screen of now. Later, it says nothing.
const REHEARSAL_LASTS: Duration = Duration::from_secs(600);
/// A list can be longer than what the usual look brings.
pub const WIDE_LOOK: usize = 220;
const SHOW_LIMIT: Duration = Duration::from_secs(8);
const MOST_SCROLLS: usize = 8;

/// What a repetition would do, checked without touching anything.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rehearsal {
    pub id: String,
    pub recipe: Recipe,
    pub at: DateTime<Utc>,
    pub items: Vec<String>,
    /// The steps with the first item in place.
    pub once: Vec<String>,
    pub each: Vec<String>,
    /// What will be different on the Mac when it ends.
    pub changes: Vec<String>,
    /// Seen on the screen now, and not seen.
    pub found: Vec<String>,
    pub not_found: Vec<String>,
    /// What only shows when it happens.
    pub unknown: Vec<String>,
    /// While there is any of these, it does not run.
    pub blocked: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Choice {
    /// Look again, or go on after the person did their part.
    Again,
    Skip,
    Stop,
}

pub type Answers = Arc<Mutex<HashMap<String, oneshot::Sender<Choice>>>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemState {
    Ok,
    /// Read, but something in it is for the person to look at.
    Apart,
    Skipped,
    NotDone,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Field {
    pub name: String,
    pub value: String,
    /// The line it came from, as it was on the screen, and the title of the window.
    pub line: String,
    pub place: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Done {
    pub at: DateTime<Utc>,
    pub text: String,
    pub ok: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemResult {
    pub item: String,
    pub state: ItemState,
    pub fields: Vec<Field>,
    /// Why it went apart, was skipped or was not done.
    pub notes: Vec<String>,
    pub done: Vec<Done>,
}

/// Something written that Command+Z can still take back, while the document is the same.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Written {
    pub app: String,
    pub place: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Receipt {
    pub id: String,
    pub recipe_id: String,
    pub name: String,
    pub started_at: DateTime<Utc>,
    pub ended_at: DateTime<Utc>,
    pub items: Vec<ItemResult>,
    /// Why it ended before the last item.
    pub stopped: Option<String>,
    pub only_read: bool,
    pub written: Vec<Written>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RepeatEvent {
    Started { name: String, total: usize },
    Step { item: String, index: usize, text: String },
    Paused { id: String, item: String, reason: String, person: bool, index: usize },
    Resumed,
    Item { result: ItemResult, index: usize },
    Ended { receipt: Receipt },
}

/// Why a step did not go on.
enum Halt {
    /// The person decides.
    Ask { reason: String, person: bool },
    /// Nobody can decide around it: privacy, the emergency stop or a safety rule.
    End(String),
}

fn ask(reason: impl Into<String>) -> Halt {
    Halt::Ask { reason: reason.into(), person: false }
}

fn is_same_app(a: &str, b: &str) -> bool {
    let file = |name: &str| app_file_name(name).unwrap_or(name).to_lowercase();
    file(a) == file(b)
}

/// Only what is on the screen now, in the order of the recipe.
fn targets<'a>(screen: &'a ScreenContext, role: &str, title: &str) -> Vec<&'a crate::models::UiElement> {
    screen.elements.iter().filter(|e| e.role == role && same(&e.title, title)).collect()
}

impl AgentRuntime {
    /// Looks at the screen once and says what would happen. Runs no step.
    pub async fn rehearse(&self, config: &AppConfig, recipe: &Recipe) -> Result<Rehearsal, String> {
        let items = recipe.this_time();
        let first = items[0].as_str();
        let told = |each: bool| recipe.steps.iter().filter(|s| s.each == each).map(|s| s.told(first)).collect();
        let mut plan = Rehearsal {
            id: Uuid::new_v4().to_string(),
            at: Utc::now(),
            once: told(false),
            each: told(true),
            changes: Vec::new(),
            found: Vec::new(),
            not_found: Vec::new(),
            unknown: Vec::new(),
            blocked: Vec::new(),
            items: items.clone(),
            recipe: recipe.clone(),
        };
        for step in &recipe.steps {
            let changes = step.could_change(first);
            if let Some(why) = changes.filter(|_| recipe.limits.only_read) {
                plan.blocked.push(why);
            }
            match &step.does {
                Does::Write { .. } | Does::Press { .. } => plan.changes.push(step.told(first)),
                Does::Click { .. } if step.could_change(first).is_some() => plan.changes.push(step.told(first)),
                Does::Person { .. } => plan.unknown.push(format!("{}. Eu paro e espero por você", step.told(first))),
                _ => {}
            }
            let named = ScreenContext { active_app: step.app.clone(), ..Default::default() };
            if check_app_blocklist(&named, &config.safety).is_some() {
                plan.blocked.push(format!("O {} está na sua lista de bloqueio", step.app));
            }
        }
        plan.blocked.dedup();
        if recipe.items.len() > items.len() {
            plan.unknown.push(format!("{} itens ficam para outra vez, pelo limite desta", recipe.items.len() - items.len()));
        }

        // What can be checked now without touching anything: whether the first click of each item is there.
        let click = recipe.steps.iter().find_map(|s| match &s.does {
            Does::Click { role, title } => Some((s, role, title)),
            _ => None,
        });
        match self.look_with(config, false, WIDE_LOOK).await? {
            Look::Blocked { .. } => plan.unknown.push("Um app protegido está na frente, então não olhei a tela agora".into()),
            Look::Seen(seen) => {
                let screen = &seen.context;
                match click {
                    Some((step, role, title)) if is_same_app(&screen.active_app, &step.app) => {
                        for item in if title.contains(ITEM) { items.as_slice() } else { &items[..1] } {
                            let name = title.replace(ITEM, item);
                            match targets(screen, role, &name).len() {
                                1 => plan.found.push(name),
                                0 => plan.not_found.push(name),
                                n => plan.blocked.push(format!("Há {n} iguais a “{name}” na tela, e não sei qual é")),
                            }
                        }
                    }
                    Some((step, ..)) => plan.unknown.push(format!("O {} não está na frente, então não conferi a lista", step.app)),
                    None => {}
                }
            }
        }
        plan.unknown.push("O que está dentro de cada item só aparece quando eu abrir".into());
        Ok(plan)
    }

    /// Runs what was rehearsed and approved, one item at a time.
    pub async fn repeat(
        &self,
        config: &AppConfig,
        rehearsal: Rehearsal,
        answers: &Answers,
        mut emit: impl FnMut(RepeatEvent) + Send,
    ) -> Result<Receipt, String> {
        if let Some(why) = rehearsal.blocked.first() {
            return Err(format!("Não comecei: {}.", lower_first(why)));
        }
        if (Utc::now() - rehearsal.at).to_std().unwrap_or_default() > REHEARSAL_LASTS {
            return Err("O ensaio é de mais de 10 minutos atrás. Ensaie de novo antes de repetir.".into());
        }
        if !self.platform.can_see_screen() {
            return Err("Ainda não consigo ver a tela. Libere a Gravação de Tela para o OpenDive no macOS e reabra o app.".into());
        }
        self.kill_switch.reset();
        let recipe = &rehearsal.recipe;
        let mut receipt = Receipt {
            id: Uuid::new_v4().to_string(),
            recipe_id: recipe.id.clone(),
            name: recipe.name.clone(),
            started_at: Utc::now(),
            ended_at: Utc::now(),
            items: Vec::new(),
            stopped: None,
            only_read: recipe.limits.only_read,
            written: Vec::new(),
        };
        emit(RepeatEvent::Started { name: recipe.name.clone(), total: rehearsal.items.len() });

        for (index, item) in rehearsal.items.iter().enumerate() {
            let mut result = ItemResult { item: item.clone(), state: ItemState::Ok, fields: Vec::new(), notes: Vec::new(), done: Vec::new() };
            if receipt.stopped.is_some() {
                result.state = ItemState::NotDone;
                receipt.items.push(result);
                continue;
            }
            // How many pages in the item is, to come back to the list when it is skipped.
            let mut deep = 0usize;
            let steps = recipe.steps.iter().filter(|s| s.each || index == 0);
            for step in steps {
                if result.state == ItemState::Skipped && !(step.does == Does::Back && deep > 0) {
                    continue;
                }
                emit(RepeatEvent::Step { item: item.clone(), index, text: step.told(item) });
                let outcome = loop {
                    let halt = match self.one_step(config, recipe, step, item, &mut result, &mut receipt.written, &mut deep).await {
                        Ok(()) => break Ok(()),
                        Err(halt) => halt,
                    };
                    let (reason, person) = match halt {
                        _ if self.kill_switch.is_tripped() => break Err("Você parou.".to_string()),
                        Halt::End(reason) => break Err(reason),
                        Halt::Ask { reason, person } => (reason, person),
                    };
                    self.note(config, step, item, "paused", Some(reason.clone()));
                    let id = Uuid::new_v4().to_string();
                    let (tx, rx) = oneshot::channel();
                    answers.lock().await.insert(id.clone(), tx);
                    emit(RepeatEvent::Paused { id: id.clone(), item: item.clone(), reason: reason.clone(), person, index });
                    let choice = tokio::select! {
                        biased;
                        _ = self.kill_switch.cancelled() => Choice::Stop,
                        choice = rx => choice.unwrap_or(Choice::Stop),
                    };
                    answers.lock().await.remove(&id);
                    emit(RepeatEvent::Resumed);
                    match choice {
                        Choice::Again if person => break Ok(()),
                        Choice::Again => {}
                        Choice::Skip => {
                            result.state = ItemState::Skipped;
                            result.notes.push(reason);
                            break Ok(());
                        }
                        Choice::Stop => break Err(if self.kill_switch.is_tripped() { "Você parou.".into() } else { reason }),
                    }
                };
                match outcome {
                    Ok(()) => match step.does {
                        Does::Back => deep = deep.saturating_sub(1),
                        _ => {}
                    },
                    Err(reason) => {
                        result.state = ItemState::NotDone;
                        result.notes.push(reason.clone());
                        receipt.stopped = Some(reason);
                        break;
                    }
                }
            }
            emit(RepeatEvent::Item { result: result.clone(), index });
            receipt.items.push(result);
        }
        receipt.ended_at = Utc::now();
        emit(RepeatEvent::Ended { receipt: receipt.clone() });
        Ok(receipt)
    }

    fn note(&self, config: &AppConfig, step: &RecipeStep, item: &str, outcome: &str, flag: Option<String>) {
        self.audit.record("Repetição", config.mode, &step.app, &step.told(item), outcome, flag, None);
    }

    async fn screen(&self, config: &AppConfig) -> Result<ScreenContext, Halt> {
        if self.kill_switch.is_tripped() {
            return Err(Halt::End("Você parou.".into()));
        }
        match self.look_with(config, false, WIDE_LOOK).await {
            Ok(Look::Seen(seen)) => Ok(seen.context),
            Ok(Look::Blocked { reason, .. }) => Err(Halt::End(reason)),
            Err(err) => Err(ask(err)),
        }
    }

    /// Looks until the screen is the expected one. Gives back the last look either way.
    async fn until(&self, config: &AppConfig, limit: Duration, is_it: impl Fn(&ScreenContext) -> bool) -> Result<(bool, ScreenContext), Halt> {
        let start = Instant::now();
        loop {
            let now = self.screen(config).await?;
            if is_it(&now) {
                return Ok((true, now));
            }
            if start.elapsed() >= limit || config.safety.action_delay_ms == 0 {
                return Ok((false, now));
            }
            tokio::time::sleep(Duration::from_millis(120)).await;
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn one_step(
        &self,
        config: &AppConfig,
        recipe: &Recipe,
        step: &RecipeStep,
        item: &str,
        result: &mut ItemResult,
        written: &mut Vec<Written>,
        deep: &mut usize,
    ) -> Result<(), Halt> {
        if let Does::Person { why } = &step.does {
            return Err(Halt::Ask { reason: format!("{why} é com você. Quando terminar, toque em Continuar."), person: true });
        }
        // Again at each step: the recipe could have been changed by hand in its file.
        if let Some(why) = step.could_change(item).filter(|_| recipe.limits.only_read) {
            return Err(Halt::End(format!("{why}, e esta tarefa é só de leitura.")));
        }
        let was_unsure = result.done.last().is_some_and(|d| !d.ok && d.text == step.done(item));
        let mut done = |text: String, ok: bool| result.done.push(Done { at: Utc::now(), text, ok });

        let mut screen = self.screen(config).await?;
        if step.does == Does::OpenApp {
            if !is_same_app(&screen.active_app, &step.app) {
                self.act(config, step, item, &AgentAction::OpenApp { app_name: step.app.clone() }, &screen).await?;
                let (there, _) = self.until(config, SHOW_LIMIT, |now| is_same_app(&now.active_app, &step.app)).await?;
                if !there {
                    return Err(ask(format!("Pedi para abrir o {}, mas ele não apareceu", step.app)));
                }
            }
            done(step.done(item), true);
            return Ok(());
        }
        if !is_same_app(&screen.active_app, &step.app) {
            return Err(ask(format!("O {} está na frente, e este passo é no {}", screen.active_app, step.app)));
        }

        match &step.does {
            Does::Click { role, title } => {
                let title = title.replace(ITEM, item);
                let expect = step.expect.as_ref().map(|e| e.replace(ITEM, item));
                // The person put the right page there while this was waiting: a second click is not needed.
                if was_unsure && targets(&screen, role, &title).is_empty() && expect.as_ref().is_some_and(|e| screen.window_title.contains(e) || text_of(&screen).contains(e)) {
                    done(format!("“{title}” já estava aberta"), true);
                    return Ok(());
                }
                let target = self.find(config, &mut screen, role, &title).await?;
                let action = AgentAction::Click {
                    x: target.x + target.width / 2.0,
                    y: target.y + target.height / 2.0,
                    button: "left".into(),
                    clicks: 1,
                    target_label: Some(title.clone()),
                };
                self.act(config, step, item, &action, &screen).await?;
                // A link that only got the keyboard did not open anything.
                let changed = |now: &ScreenContext| {
                    now.window_title != screen.window_title || now.page != screen.page || role != "AXLink" && now.focus != screen.focus
                };
                let (there, now) = self
                    .until(config, SHOW_LIMIT, |now| {
                        let is_ready = now.page.as_ref().is_none_or(|p| !p.loading);
                        is_ready && changed(now) && expect.as_ref().is_none_or(|e| now.window_title.contains(e) || text_of(now).contains(e))
                    })
                    .await?;
                // Even the wrong page has to be left behind before the next item.
                if expect.is_some() && (now.window_title != screen.window_title || now.page != screen.page) {
                    *deep += 1;
                }
                if !there {
                    done(step.done(item), false);
                    let shown = if now.window_title.is_empty() { now.active_app } else { now.window_title };
                    return Err(ask(match expect {
                        Some(e) => format!("Cliquei em “{title}”, mas a tela não mostra “{e}”. Aparece “{shown}”"),
                        None => format!("Cliquei em “{title}”, mas nada mudou na tela"),
                    }));
                }
            }
            Does::Read { label, below } => {
                let label = label.replace(ITEM, item);
                // Part of the page can come a little later.
                let has = |now: &ScreenContext| read(&text_of(now), &label, *below) != Reading::Missing;
                let (_, now) = self.until(config, Duration::from_secs(2), has).await?;
                let problem = match read(&text_of(&now), &label, *below) {
                    Reading::Found { value, line } => match safe_to_keep(&value) {
                        None => Some(format!("“{label}” parece um dado sensível, então não guardei")),
                        Some(_) => {
                            let above = recipe.limits.apart_above.filter(|limit| amount(&value).is_some_and(|v| v > *limit));
                            result.fields.push(Field { name: label.clone(), value: value.clone(), line, place: now.window_title.clone() });
                            above.map(|_| format!("“{label}” é {value}, acima do seu limite"))
                        }
                    },
                    Reading::Missing => Some(format!("Não achei “{label}”")),
                    Reading::Unclear => Some(format!("“{label}” aparece com valores diferentes")),
                };
                self.note(config, step, item, if problem.is_none() { "read" } else { "apart" }, None);
                result.done.push(Done { at: Utc::now(), text: step.done(item), ok: problem.is_none() });
                if let Some(problem) = problem {
                    result.state = ItemState::Apart;
                    result.notes.push(problem);
                }
                return Ok(());
            }
            Does::Back => {
                let action = step.action(item).expect("going back is an action");
                self.act(config, step, item, &action, &screen).await?;
                let is_back = |now: &ScreenContext| {
                    (now.window_title != screen.window_title || now.page != screen.page) && now.page.as_ref().is_none_or(|p| !p.loading)
                };
                let (mut there, _) = self.until(config, Duration::from_secs(3), is_back).await?;
                if !there {
                    self.act(config, step, item, &other_way_back(), &screen).await?;
                    there = self.until(config, SHOW_LIMIT, is_back).await?.0;
                }
                if !there {
                    return Err(ask("Pedi para voltar, mas a página continua a mesma"));
                }
            }
            Does::Write { text } => {
                let text = text.replace(ITEM, item);
                let action = AgentAction::TypeText { text: text.clone(), press_enter: false };
                self.act(config, step, item, &action, &screen).await?;
                let has = |now: &ScreenContext| text_of(now).contains(&text) || now.elements.iter().any(|e| e.value.as_deref().unwrap_or(&e.title).contains(&text));
                let (there, now) = self.until(config, SHOWN_LIMIT, has).await?;
                if !there {
                    done(step.done(item), false);
                    return Err(ask(format!("Escrevi “{text}”, mas não vejo isso na tela")));
                }
                written.push(Written { app: now.active_app, place: now.window_title, text });
            }
            Does::Press { .. } => {
                let action = step.action(item).expect("a shortcut is an action");
                self.act(config, step, item, &action, &screen).await?;
                self.settle(config, &action, &screen, true).await;
            }
            Does::OpenApp | Does::Person { .. } => {}
        }
        result.done.push(Done { at: Utc::now(), text: step.done(item), ok: true });
        Ok(())
    }

    /// The only thing on the screen with that name. Goes down the page when it is not in sight.
    async fn find(&self, config: &AppConfig, screen: &mut ScreenContext, role: &str, title: &str) -> Result<crate::models::Rect, Halt> {
        let (_, now) = self.until(config, Duration::from_secs(3), |now| !targets(now, role, title).is_empty()).await?;
        *screen = now;
        for _ in 0..MOST_SCROLLS {
            if !targets(screen, role, title).is_empty() || screen.page.is_none() {
                break;
            }
            let Some(frame) = screen.work_frame.clone() else { break };
            let down = AgentAction::Scroll { x: frame.x + frame.width / 2.0, y: frame.y + frame.height / 2.0, delta_x: 0, delta_y: -400 };
            let names = |s: &ScreenContext| s.elements.iter().map(|e| (e.title.clone(), e.bounds.y as i64)).collect::<Vec<_>>();
            let before = names(screen);
            self.platform.execute_action(&down).await.map_err(ask)?;
            tokio::time::sleep(Duration::from_millis(250)).await;
            *screen = self.screen(config).await?;
            if names(screen) == before {
                break;
            }
        }
        match targets(screen, role, title).as_slice() {
            [one] => Ok(one.bounds.clone()),
            [] => Err(ask(format!("Não achei “{title}” na tela"))),
            many => Err(ask(format!("Há {} iguais a “{title}”, e não sei qual é", many.len()))),
        }
    }

    /// The same rules of any other action. What usually asks for a yes does not run inside a repetition.
    async fn act(&self, config: &AppConfig, step: &RecipeStep, item: &str, action: &AgentAction, screen: &ScreenContext) -> Result<(), Halt> {
        let verdict = evaluate_action_in_context(action, AgentMode::Copilot, &config.safety, screen, false);
        let refused = match verdict {
            SafetyVerdict::Allow => None,
            SafetyVerdict::Block { reason } | SafetyVerdict::RequireApproval { reason, .. } => Some(reason),
        };
        if let Some(reason) = refused {
            self.note(config, step, item, "blocked_safety", Some(reason));
            return Err(Halt::Ask { reason: format!("{} precisa ser feito por você. Quando terminar, toque em Continuar.", step.told(item)), person: true });
        }
        let ran = tokio::select! {
            biased;
            _ = self.kill_switch.cancelled() => return Err(Halt::End("Você parou.".into())),
            ran = self.platform.execute_action(action) => ran,
        };
        self.note(config, step, item, if ran.is_ok() { "executed" } else { "failed" }, None);
        ran.map(|_| ()).map_err(ask)
    }

    /// Takes back what was written, only while the same document is in front and still has the text.
    pub async fn undo(&self, config: &AppConfig, receipt: &mut Receipt) -> Result<String, String> {
        self.kill_switch.reset();
        if receipt.written.is_empty() {
            return Ok("Não há o que desfazer: esta repetição só abriu e leu.".into());
        }
        while let Some(last) = receipt.written.last().cloned() {
            let look = |halt: Halt| match halt {
                Halt::Ask { reason, .. } | Halt::End(reason) => reason,
            };
            let mut screen = self.screen(config).await.map_err(look)?;
            if !is_same_app(&screen.active_app, &last.app) {
                self.platform.execute_action(&AgentAction::OpenApp { app_name: last.app.clone() }).await?;
                screen = self.until(config, SHOW_LIMIT, |now| is_same_app(&now.active_app, &last.app)).await.map_err(look)?.1;
            }
            let has = |now: &ScreenContext| text_of(now).contains(&last.text);
            if !is_same_app(&screen.active_app, &last.app) || screen.window_title != last.place || !has(&screen) {
                return Err(format!("Não desfiz “{}”: o documento não está mais como eu deixei.", last.text));
            }
            self.platform.execute_action(&AgentAction::PressHotkey { keys: vec!["cmd".into(), "z".into()] }).await?;
            let (gone, _) = self.until(config, SHOWN_LIMIT, |now| !has(now)).await.map_err(look)?;
            if !gone {
                return Err(format!("Pedi para desfazer “{}”, mas o texto continua lá.", last.text));
            }
            receipt.written.pop();
        }
        Ok("Desfiz o que escrevi.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::macos::sim::SimulatedMacController;
    use crate::recipe::{draft, Act, Moment};

    async fn taught(sim: &SimulatedMacController) -> Recipe {
        let list = sim.capture_context(false, WIDE_LOOK).await.unwrap();
        let click = Act::Click { role: "AXLink".into(), title: "Nota 1042".into() };
        let open = AgentAction::Click { x: 0.0, y: 0.0, button: "left".into(), clicks: 1, target_label: Some("Nota 1042".into()) };
        sim.execute_action(&open).await.unwrap();
        let note = sim.capture_context(false, WIDE_LOOK).await.unwrap();
        let copy = |text: &str| Moment { act: Act::Copied { text: text.into() }, screen: note.clone() };
        let moments = [Moment { act: click, screen: list }, copy("Tecidos Aurora"), copy("R$ 1.250,00")];
        let recipe = draft(&moments, &note).unwrap();
        sim.execute_action(&AgentAction::PressHotkey { keys: vec!["cmd".into(), "[".into()] }).await.unwrap();
        recipe
    }

    struct Ran {
        receipt: Receipt,
        pauses: Vec<String>,
        acts: Vec<String>,
    }

    /// Answers each pause with the next choice, after `meanwhile` had a chance to change the screen.
    async fn run(sim: Arc<SimulatedMacController>, recipe: &Recipe, choices: &[Choice], meanwhile: impl Fn(&SimulatedMacController)) -> Ran {
        let dir = tempfile::tempdir().unwrap();
        let config = config();
        let runtime = runtime(sim.clone(), dir.path());
        let already = sim.executed_actions().len();
        let plan = runtime.rehearse(&config, recipe).await.unwrap();
        assert_eq!(sim.executed_actions().len(), already, "a rehearsal touches nothing");
        let answers = Answers::default();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let work = runtime.repeat(&config, plan, &answers, move |e| { let _ = tx.send(e); });
        let person = async {
            let mut pauses = Vec::new();
            while let Some(event) = rx.recv().await {
                if let RepeatEvent::Paused { id, reason, .. } = event {
                    meanwhile(&sim);
                    let choice = choices.get(pauses.len()).copied().unwrap_or(Choice::Stop);
                    pauses.push(reason);
                    answers.lock().await.remove(&id).unwrap().send(choice).unwrap();
                }
            }
            pauses
        };
        let (receipt, pauses) = tokio::join!(work, person);
        Ran { receipt: receipt.unwrap(), pauses, acts: sim.executed_actions()[already..].to_vec() }
    }

    fn config() -> AppConfig {
        let mut config = AppConfig::default();
        config.safety.action_delay_ms = 0;
        config
    }

    fn runtime(sim: Arc<SimulatedMacController>, dir: &std::path::Path) -> AgentRuntime {
        struct NoAi;
        #[async_trait::async_trait]
        impl ModelPlanner for NoAi {
            async fn plan_next_action(&self, _: &AppConfig, _: PlanRequest<'_>, _: tokio::sync::mpsc::UnboundedSender<String>) -> Result<(ModelPlan, String), String> {
                panic!("a repetition never asks the AI")
            }
        }
        AgentRuntime::new(sim, Arc::new(NoAi), AuditLogger::new(dir.join("audit.jsonl")), KillSwitch::new(), ApprovalMap::default())
    }

    #[tokio::test]
    async fn reads_the_test_invoices_and_puts_the_odd_ones_apart() {
        let sim = Arc::new(SimulatedMacController::with_notes());
        let mut recipe = taught(&sim).await;
        recipe.limits.apart_above = Some(5000.0);
        let Ran { receipt, pauses, acts } = run(sim, &recipe, &[], |_| {}).await;
        assert_eq!(pauses, [""; 0]);
        let rows: Vec<_> = receipt
            .items
            .iter()
            .map(|r| (r.item.as_str(), r.state, r.fields.iter().map(|f| f.value.as_str()).collect::<Vec<_>>(), r.notes.join(" ")))
            .collect();
        assert_eq!(rows, [
            ("1042", ItemState::Ok, vec!["Tecidos Aurora", "R$ 1.250,00"], "".into()),
            ("1043", ItemState::Ok, vec!["Aviamentos Serra", "R$ 318,40"], "".into()),
            ("1044", ItemState::Apart, vec!["Embalagens Norte"], "Não achei “Valor total”".into()),
            ("1045", ItemState::Apart, vec!["Transportes Vale", "R$ 9.870,00"], "“Valor total” é R$ 9.870,00, acima do seu limite".into()),
            ("1046", ItemState::Ok, vec!["Tecidos Aurora", "R$ 742,15"], "".into()),
        ]);
        assert!(receipt.stopped.is_none() && receipt.written.is_empty());
        // The proof is the line itself and the window it was in.
        let proof = &receipt.items[1].fields[1];
        assert_eq!((proof.line.as_str(), proof.place.as_str()), ("Valor total: R$ 318,40", "Nota fiscal 1043"));
        // Only opens, reads and comes back.
        assert_eq!(acts.len(), 10);
        assert!(acts.iter().all(|a| a.starts_with("Clique em \"Nota ") || a == "Atalho cmd + left"), "{acts:?}");
    }

    #[tokio::test]
    async fn asks_when_the_screen_is_not_the_expected_one() {
        // One of the invoices left the list: it is skipped by the person, and the rest goes on.
        let sim = Arc::new(SimulatedMacController::with_notes());
        let recipe = taught(&sim).await;
        sim.hide_note("1043");
        let ran = run(sim.clone(), &recipe, &[Choice::Skip], |_| {}).await;
        assert_eq!(ran.pauses, ["Não achei “Nota 1043” na tela"]);
        assert_eq!(ran.receipt.items[1].state, ItemState::Skipped);
        assert_eq!(ran.receipt.items[2].fields[0].value, "Embalagens Norte");

        // It is back when the person says to look again.
        let ran = run(sim.clone(), &recipe, &[Choice::Again], |sim| sim.show_all_notes()).await;
        assert_eq!(ran.pauses.len(), 1);
        assert_eq!(ran.receipt.items[1].state, ItemState::Ok);

        // The link opens another invoice: nothing of it is read as if it were the right one.
        sim.swap_note("1043", "1046");
        let ran = run(sim.clone(), &recipe, &[Choice::Stop], |_| {}).await;
        assert_eq!(ran.pauses, ["Cliquei em “Nota 1043”, mas a tela não mostra “1043”. Aparece “Nota fiscal 1046”"]);
        assert!(ran.receipt.items[1].fields.is_empty());
        assert!(ran.receipt.stopped.is_some());
        assert_eq!(ran.receipt.items[1..].iter().filter(|i| i.state == ItemState::NotDone).count(), 4);

        // Skipped, it comes back to the list, and the next ones are read.
        sim.execute_action(&AgentAction::PressHotkey { keys: vec!["cmd".into(), "[".into()] }).await.unwrap();
        let ran = run(sim.clone(), &recipe, &[Choice::Skip], |_| {}).await;
        assert_eq!(ran.pauses.len(), 1);
        assert_eq!(ran.receipt.items[1].state, ItemState::Skipped);
        assert_eq!(ran.receipt.items[4].fields[1].value, "R$ 742,15");
    }

    #[tokio::test]
    async fn a_recipe_that_only_reads_never_presses_what_could_change_something() {
        let sim = Arc::new(SimulatedMacController::with_notes());
        let mut recipe = taught(&sim).await;
        let pay = RecipeStep { does: Does::Click { role: "AXButton".into(), title: "Pagar".into() }, expect: None, ..recipe.steps[2].clone() };
        recipe.steps.insert(2, pay);
        let dir = tempfile::tempdir().unwrap();
        let runtime = runtime(sim.clone(), dir.path());
        let plan = runtime.rehearse(&config(), &recipe).await.unwrap();
        assert_eq!(plan.blocked, ["“Pagar” é um controle que pode mudar alguma coisa"]);
        let before = sim.executed_actions().len();
        assert!(runtime.repeat(&config(), plan.clone(), &Answers::default(), |_| {}).await.is_err());
        // Not even when the rehearsal is tampered with.
        let forged = Rehearsal { blocked: vec![], ..plan };
        let receipt = runtime.repeat(&config(), forged, &Answers::default(), |_| {}).await.unwrap();
        assert!(receipt.stopped.unwrap().contains("só de leitura"));
        assert!(!sim.executed_actions()[before..].iter().any(|a| a.contains("Pagar")));

        // With reading only turned off, paying is still the person's.
        sim.execute_action(&AgentAction::PressHotkey { keys: vec!["cmd".into(), "[".into()] }).await.unwrap();
        recipe.limits.only_read = false;
        let ran = run(sim.clone(), &recipe, &[Choice::Stop], |_| {}).await;
        assert!(ran.pauses[0].starts_with("Clicar em “Pagar” precisa ser feito por você"), "{:?}", ran.pauses);
        assert!(!ran.acts.iter().any(|a| a.contains("Pagar")));
    }

    #[tokio::test]
    async fn an_old_rehearsal_or_a_protected_app_does_not_run() {
        let sim = Arc::new(SimulatedMacController::with_notes());
        let recipe = taught(&sim).await;
        let dir = tempfile::tempdir().unwrap();
        let runtime = runtime(sim.clone(), dir.path());
        let mut plan = runtime.rehearse(&config(), &recipe).await.unwrap();
        assert_eq!(plan.found.len(), 5);
        assert!(plan.changes.is_empty() && plan.blocked.is_empty());
        plan.at = Utc::now() - chrono::Duration::minutes(11);
        assert!(runtime.repeat(&config(), plan, &Answers::default(), |_| {}).await.unwrap_err().contains("Ensaie de novo"));

        let mut protected = config();
        protected.safety.blocked_apps.push("Safari".into());
        let plan = runtime.rehearse(&protected, &recipe).await.unwrap();
        assert!(plan.found.is_empty() && plan.blocked[0].contains("lista de bloqueio"));
    }

    #[tokio::test]
    async fn takes_back_only_what_it_wrote_and_only_in_the_same_document() {
        let sim = Arc::new(SimulatedMacController::new());
        for action in [AgentAction::OpenApp { app_name: "TextEdit".into() }, AgentAction::PressHotkey { keys: vec!["cmd".into(), "n".into()] }] {
            sim.execute_action(&action).await.unwrap();
        }
        let empty = sim.capture_context(false, WIDE_LOOK).await.unwrap();
        let mut recipe = draft(&[Moment { act: Act::Wrote { text: "Conferido".into() }, screen: empty.clone() }], &empty).unwrap();
        assert!(!recipe.limits.only_read);
        recipe.items.clear();
        let ran = run(sim.clone(), &recipe, &[], |_| {}).await;
        assert_eq!(ran.receipt.written.len(), 1);

        let dir = tempfile::tempdir().unwrap();
        let runtime = runtime(sim.clone(), dir.path());
        let mut receipt = ran.receipt;
        sim.set_active_window("TextEdit", "Outro documento");
        assert!(runtime.undo(&config(), &mut receipt).await.unwrap_err().starts_with("Não desfiz"));
        sim.set_active_window("TextEdit", "Sem Título");
        assert_eq!(runtime.undo(&config(), &mut receipt).await.unwrap(), "Desfiz o que escrevi.");
        assert!(receipt.written.is_empty());
        assert!(!text_of(&sim.capture_context(false, 60).await.unwrap()).contains("Conferido"));
    }
}
