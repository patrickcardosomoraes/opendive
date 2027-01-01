use crate::macos::{PlatformController, NEEDS_FRONT};
use crate::models::{
    AgentAction, AgentMode, AppConfig, ApprovalRequest, ModelPlan, ScreenContext, SessionEvent, StepTiming, Turn,
};
use crate::providers::prompt::unreadable_answer;
use crate::providers::{jev, Choosing, ModelPlanner, PlanRequest};
use crate::quick::{app_file_name, corrected, follow_up, quick_plan};
use crate::safety::{
    audit_text, cannot_undo, check_app_blocklist, describe_action, evaluate_action_in_context,
    has_blocked_window_on_screen, scan_for_prompt_injection, AuditLogger, KillSwitch, SafetyVerdict,
};
use crate::shortcuts::{discard_button, discards, is_same_document, object_on_screen, presses_discard, question_on_screen, shortcut, Proof};
use crate::truth::{asks_about_the_past, before_acting, checked_answer, claims_an_act, closing, is_about_the_window, is_question};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{oneshot, Mutex, Notify};
use uuid::Uuid;

#[path = "repeat.rs"]
pub mod repeat;

pub type ApprovalMap = Arc<Mutex<HashMap<String, oneshot::Sender<bool>>>>;

/// What to tell the person that is being looked at. The app with the keyboard can have no window in
/// sight, and naming it would sound like looking at the wrong place: "?" is just the screen.
fn name_on_screen(context: &ScreenContext) -> String {
    match context.visible_windows.first() {
        Some(top) if !top.app.eq_ignore_ascii_case(&context.active_app) => "?".to_string(),
        _ => context.active_app.clone(),
    }
}

/// More than this in one answer is the model guessing about screens it has not seen.
const MAX_ACTIONS_PER_ANSWER: usize = 5;
const MAX_FAILURES: u32 = 2;
/// Jev never goes further than this without the main AI looking at where the task is.
const MOST_PICKS: u32 = 3;
/// Asking it again in a task where it was not sure only adds waiting.
const MOST_DOUBTS: u32 = 2;
const MAX_ELEMENTS: usize = 60;
/// The longest wait for a page to load.
const PAGE_LIMIT: Duration = Duration::from_secs(8);
/// Opening the address that is already in front changes nothing on screen.
const SAME_PAGE_LIMIT: Duration = Duration::from_secs(3);
/// How long a click has to change something on screen.
const FELT_LIMIT: Duration = Duration::from_millis(1500);
/// A page covered by other windows is redrawn late.
const FELT_BEHIND_LIMIT: Duration = Duration::from_millis(3000);
/// How long the result of a quick task has to show on screen.
const FIRST_START_LIMIT: Duration = Duration::from_secs(4);
/// From the moment an app is in front until its window shows something.
const EMPTY_WINDOW_LIMIT: Duration = Duration::from_millis(2500);
const SHOWN_LIMIT: Duration = Duration::from_millis(2000);
/// How long a browser has to show that it has a page.
const NO_PAGE_LIMIT: Duration = Duration::from_secs(5);
/// With less text than this, the page is in pictures or did not let itself be read.
const THIN_PAGE: usize = 200;
/// A page that is still loading but already says this much, and stopped changing, can be read.
const FULL_PAGE: usize = 1500;
const STILL_LOOKS: u32 = 5;
/// How long a page may go on loading or changing once it says something, by how much it says.
/// Real case, Dec 31: with many tabs open, Chrome took long to answer, each look found a different
/// amount of text, and the wait went to its end every time.
fn patience_with(length: usize) -> Duration {
    Duration::from_millis(match length {
        FULL_PAGE.. => 1200,
        600..FULL_PAGE => 2000,
        THIN_PAGE..600 => 3000,
        _ => 4000,
    })
}

/// A page that came to the front, as it was when the wait for it ended.
struct OpenedPage {
    context: ScreenContext,
    waited: Duration,
    looks: u32,
}

const NOT_DONE: &str = "Ainda não fiz isso: nada foi aberto nem mudado no seu Mac. Quer que eu tente de novo?";
const NOT_SEEN: &str = "Pedi a página ao navegador, mas ela ainda não apareceu na tela.";
/// The longest prose answer worth showing as it came.
const PROSE_LIMIT: usize = 600;

/// The browsers whose page can be read. In front of the person, it is often what they ask about.
const BROWSERS: [&str; 13] = [
    "com.apple.Safari", "com.google.Chrome", "com.microsoft.edgemac", "com.brave.Browser", "company.thebrowser.",
    "com.vivaldi.Vivaldi", "com.operasoftware.Opera", "org.chromium.Chromium", "ai.perplexity.comet",
    "org.mozilla.", "com.kagi.", "app.zen-browser", "com.duckduckgo.macos",
];

fn lower_first(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|c| c.to_lowercase().chain(chars).collect()).unwrap_or_default()
}

fn is_app(context: &ScreenContext, id: &str) -> bool {
    context.bundle_id.to_lowercase().ends_with(id)
}

fn is_browser(context: &ScreenContext) -> bool {
    BROWSERS.iter().any(|id| context.bundle_id.starts_with(id))
}

/// The smallest control under a point, by its kind and name.
fn control_at(screen: &ScreenContext, x: f64, y: f64) -> Option<(String, String)> {
    screen
        .elements
        .iter()
        .filter(|e| x >= e.bounds.x && x <= e.bounds.x + e.bounds.width && y >= e.bounds.y && y <= e.bounds.y + e.bounds.height)
        .min_by(|a, b| (a.bounds.width * a.bounds.height).total_cmp(&(b.bounds.width * b.bounds.height)))
        .map(|e| (e.role.clone(), e.title.clone()))
}

/// Their yes was for one thing on one screen. What changed since, if anything did.
fn changed_since(action: &AgentAction, asked: &ScreenContext, now: &ScreenContext) -> Option<String> {
    if now.active_app != asked.active_app {
        return Some(format!("{} was in front instead of {}", now.active_app, asked.active_app));
    }
    // A page changes its own title, with a counter for example.
    if !is_browser(now) && object_on_screen(now) != object_on_screen(asked) {
        return Some("another document was in front".to_string());
    }
    match action {
        AgentAction::Click { x, y, .. } if control_at(now, *x, *y) != control_at(asked, *x, *y) => {
            Some("the button was not there any more".to_string())
        }
        _ => None,
    }
}

/// Words for a person, and not a broken piece of code.
fn is_prose(text: &str) -> bool {
    !text.is_empty() && text.len() <= PROSE_LIMIT && !text.contains(['{', '}', '<'])
}

fn is_same_page(now: &ScreenContext, before: &ScreenContext) -> bool {
    now.active_app == before.active_app
        // The title can change first, with the text of the old page still there.
        && if now.page.is_some() { now.page == before.page } else { now.window_title == before.window_title }
}

/// A search shows its words in the title. Another tab may be in front for a moment before it.
fn is_page_of(action: &AgentAction, now: &ScreenContext) -> bool {
    let AgentAction::OpenUrl { url, .. } = action else { return true };
    let Ok(url) = reqwest::Url::parse(url) else { return true };
    if !url.host_str().is_some_and(|h| h.contains("google.")) {
        return true;
    }
    let Some((_, words)) = url.query_pairs().find(|(k, _)| k == "q") else { return true };
    let start: String = words.to_lowercase().chars().take(24).collect();
    now.window_title.to_lowercase().contains(start.trim())
}

/// What the person writes while a task is running.
#[derive(Clone, Default)]
pub struct Steering {
    waiting: Arc<std::sync::Mutex<Vec<String>>>,
    composing: Arc<AtomicBool>,
    notify: Arc<Notify>,
}

/// Someone who stopped writing in the middle of a sentence is not coming back to it soon.
const COMPOSING_LIMIT: Duration = Duration::from_secs(20);

impl Steering {
    pub fn set_composing(&self, on: bool) {
        self.composing.store(on, Ordering::SeqCst);
        self.notify.notify_waiters();
    }

    /// Waits until the person sends or gives up what they are writing.
    async fn finished_writing(&self) {
        let quiet = async {
            loop {
                let notified = self.notify.notified();
                if !self.composing.load(Ordering::SeqCst) || self.is_waiting() {
                    return;
                }
                notified.await;
            }
        };
        let _ = tokio::time::timeout(COMPOSING_LIMIT, quiet).await;
    }

    pub fn say(&self, text: String) {
        self.waiting.lock().unwrap().push(text);
        self.composing.store(false, Ordering::SeqCst);
        self.notify.notify_waiters();
    }

    pub fn clear(&self) {
        self.waiting.lock().unwrap().clear();
        self.composing.store(false, Ordering::SeqCst);
    }

    pub fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.waiting.lock().unwrap())
    }

    fn is_waiting(&self) -> bool {
        !self.waiting.lock().unwrap().is_empty()
    }

    async fn arrived(&self) {
        loop {
            let notified = self.notify.notified();
            if self.is_waiting() {
                return;
            }
            notified.await;
        }
    }
}

pub struct AgentRuntime {
    platform: Arc<dyn PlatformController>,
    planner: Arc<dyn ModelPlanner>,
    audit: AuditLogger,
    kill_switch: KillSwitch,
    pending_approvals: ApprovalMap,
    steering: Steering,
    conversation: Vec<Turn>,
    requested_by: Option<String>,
    /// The person did not lend the screen in this task.
    screen_refused: AtomicBool,
    /// The request itself is about copying, so what was copied may change.
    may_copy: AtomicBool,
}

/// Every way out of `run_goal` must emit a final event: the window shows the task as running
/// until one arrives.
fn fail(emit: &mut impl FnMut(SessionEvent), err: String) -> String {
    emit(SessionEvent::Error {
        message: err.clone(),
    });
    err
}

fn stopped(emit: &mut impl FnMut(SessionEvent), reason: &str) -> String {
    emit(SessionEvent::Stopped {
        reason: reason.to_string(),
    });
    reason.to_string()
}

const STOPPED: &str = "Parei.";

/// The screen, already past the privacy check.
struct Seen {
    context: ScreenContext,
    warnings: Vec<String>,
    picture_withheld: bool,
    look_ms: u64,
}

enum Look {
    Seen(Box<Seen>),
    Blocked { app: String, reason: String },
}

/// What came out of one action.
enum Step {
    Next,
    /// The person wrote something: the rest of the answer no longer counts.
    Replan,
    /// It ran, but nothing on screen shows that it worked.
    Unseen,
    End(Result<String, String>),
}

/// After this long, the person may be in another app already.
const LONG_THOUGHT_MS: u64 = 300;

/// How long the little arrow takes to get to a button. The drawing uses the same time.
const POINTER_TRAVEL: Duration = Duration::from_millis(360);

fn place_of(action: &AgentAction) -> Option<(f64, f64)> {
    match action {
        AgentAction::Click { x, y, .. } | AgentAction::Scroll { x, y, .. } => Some((*x, *y)),
        _ => None,
    }
}

fn uses_clipboard(action: &AgentAction) -> bool {
    let AgentAction::PressHotkey { keys } = action else { return false };
    let has = |names: &[&str]| keys.iter().any(|k| names.contains(&k.to_lowercase().as_str()));
    has(&["cmd", "command", "meta", "super"]) && has(&["c", "x", "v"])
}

/// "Copie este texto", "cole na planilha".
fn is_about_copying(goal: &str) -> bool {
    let goal = goal.to_lowercase();
    goal.split(|c: char| !c.is_alphanumeric())
        .any(|w| ["copi", "recort", "colar", "cole", "cola", "copy", "paste"].iter().any(|s| w.starts_with(s)))
        || goal.contains("área de transferência")
}

fn touches_front_app(action: &AgentAction) -> bool {
    matches!(
        action,
        AgentAction::Click { .. }
            | AgentAction::TypeText { .. }
            | AgentAction::PressHotkey { .. }
            | AgentAction::Scroll { .. }
    )
}

fn elapsed_ms(since: Instant) -> u64 {
    since.elapsed().as_millis() as u64
}

impl AgentRuntime {
    pub fn new(
        platform: Arc<dyn PlatformController>,
        planner: Arc<dyn ModelPlanner>,
        audit: AuditLogger,
        kill_switch: KillSwitch,
        pending_approvals: ApprovalMap,
    ) -> Self {
        Self {
            platform,
            planner,
            audit,
            kill_switch,
            pending_approvals,
            steering: Steering::default(),
            conversation: Vec::new(),
            requested_by: None,
            screen_refused: Default::default(),
            may_copy: Default::default(),
        }
    }

    /// Another program asked for the task: its name goes with the request, the approvals and the history.
    pub fn asked_by(mut self, name: Option<String>) -> Self {
        if let Some(name) = &name {
            self.audit = self.audit.asked_by(name.clone());
        }
        self.requested_by = name;
        self
    }

    /// Continues a conversation and listens to what the person writes meanwhile.
    pub fn in_conversation(mut self, turns: Vec<Turn>, steering: Steering) -> Self {
        self.conversation = turns;
        self.steering = steering;
        self
    }

    /// Names and controls first, without a picture, to apply the privacy blocklist. When a picture
    /// is needed, looks again and checks once more: the front app may have changed in between, and
    /// nothing may reach the model before the second check.
    async fn look(&self, config: &AppConfig, picture: bool) -> Result<Look, String> {
        self.look_with(config, picture, MAX_ELEMENTS).await
    }

    /// For a request that does not depend on the window in front: only which app it is, which the
    /// blocklist needs. Reading all the controls of a heavy app takes seconds. A browser is read.
    async fn glance(&self, config: &AppConfig, even_browsers: bool) -> Result<Look, String> {
        let look = self.look_with(config, false, 0).await?;
        match &look {
            Look::Seen(seen) if !even_browsers && is_browser(&seen.context) => {
                self.look(config, false).await
            }
            _ => Ok(look),
        }
    }

    /// A page that was just read only needs its picture: reading it again can take a second or more.
    async fn look_at_opened(&self, config: &AppConfig, page: OpenedPage) -> Result<Look, String> {
        let start = Instant::now();
        let mut look = self.look_with(config, true, 0).await?;
        if let Look::Seen(seen) = &mut look {
            let now = &mut seen.context;
            if now.active_app != page.context.active_app || now.window_title != page.context.window_title {
                return self.look(config, true).await;
            }
            now.elements = page.context.elements;
            now.page = page.context.page;
            now.focus = page.context.focus;
            now.work_frame = page.context.work_frame;
            if config.safety.scan_prompt_injection {
                seen.warnings = scan_for_prompt_injection(now);
            }
            seen.look_ms = elapsed_ms(start);
        }
        Ok(look)
    }

    async fn look_with(&self, config: &AppConfig, picture: bool, controls: usize) -> Result<Look, String> {
        let start = Instant::now();
        // With a picture, the controls are read together with it, after this check.
        let mut context = self.platform.capture_context(false, if picture { 0 } else { controls }).await?;
        let mut blocked = check_app_blocklist(&context, &config.safety);
        let mut hidden = has_blocked_window_on_screen(&context, &config.safety);
        if picture && blocked.is_none() && !hidden {
            context = self.platform.capture_context(true, controls).await?;
            blocked = check_app_blocklist(&context, &config.safety);
            hidden = has_blocked_window_on_screen(&context, &config.safety);
            if hidden {
                context.screenshot_base64 = None;
                context.screenshot_mime = None;
            }
        } else if picture && blocked.is_none() {
            context = self.platform.capture_context(false, controls).await?;
            blocked = check_app_blocklist(&context, &config.safety);
        }
        if let Some(reason) = blocked {
            return Ok(Look::Blocked { app: context.active_app, reason });
        }
        let warnings = if config.safety.scan_prompt_injection {
            scan_for_prompt_injection(&context)
        } else {
            Vec::new()
        };
        Ok(Look::Seen(Box::new(Seen {
            context,
            warnings,
            picture_withheld: hidden,
            look_ms: elapsed_ms(start),
        })))
    }

    fn blocked_by_privacy(
        &self,
        config: &AppConfig,
        provider: &str,
        app: &str,
        reason: String,
        emit: &mut impl FnMut(SessionEvent),
    ) -> String {
        self.audit.record(
            provider,
            config.mode,
            app,
            &reason,
            "blocked_privacy",
            Some("privacy_blocklist".to_string()),
            None,
        );
        emit(SessionEvent::Blocked {
            reason: reason.clone(),
        });
        reason
    }

    /// Waits for the screen to stop changing after an action, instead of a fixed pause.
    /// With `reads_next`, what comes next depends on what the window shows, and not on a plan already made.
    async fn settle(&self, config: &AppConfig, action: &AgentAction, before: &ScreenContext, reads_next: bool) -> Option<OpenedPage> {
        if config.safety.action_delay_ms == 0 {
            return None;
        }
        let opens_page = matches!(action, AgentAction::OpenUrl { .. });
        let expected = match action {
            AgentAction::OpenApp { app_name } => Some(app_name.as_str()),
            AgentAction::OpenUrl { app_name, .. } => app_name.as_deref(),
            _ => None,
        };
        let same_app = |a: &str, b: &str| {
            let file = |name: &str| app_file_name(name).unwrap_or(name).to_lowercase();
            file(a) == file(b)
        };
        let brings_new_app = expected.is_some_and(|name| !same_app(&before.active_app, name));
        let start = Instant::now();
        let mut limit = if opens_page {
            PAGE_LIMIT
        } else {
            Duration::from_millis(if expected.is_some() { 2000 } else { 900 })
        };
        let pause = Duration::from_millis(if opens_page { 120 } else { 80 });
        let mut last = None;
        let (mut looks, mut same) = (0, 0);
        let mut shown_since: Option<Instant> = None;
        let mut front_since: Option<Instant> = None;
        while start.elapsed() < limit && !self.kill_switch.is_tripped() && !self.steering.is_waiting() {
            tokio::time::sleep(pause).await;
            let Ok(now) = self.platform.capture_context(false, MAX_ELEMENTS).await else { return None };
            looks += 1;
            if brings_new_app && now.active_app == before.active_app {
                // The first start of an app takes longer than any other change.
                limit = limit.max(FIRST_START_LIMIT);
                continue;
            }
            // In front, but its window is still to come: two empty looks in a row are not a still screen.
            if reads_next && expected.is_some() && !opens_page && now.elements.is_empty() {
                let waited = front_since.get_or_insert_with(Instant::now).elapsed();
                if waited < EMPTY_WINDOW_LIMIT {
                    limit = limit.max(start.elapsed() + EMPTY_WINDOW_LIMIT - waited);
                    last = None;
                    continue;
                }
            }
            // The page that was there before looks still too, until the new one takes its place.
            if opens_page && (is_same_page(&now, before) || !is_page_of(action, &now)) && start.elapsed() < SAME_PAGE_LIMIT {
                last = None;
                continue;
            }
            // A browser that was just opened, or just asked, takes a few seconds to describe its page.
            if opens_page && now.page.is_none() && is_browser(&now) && start.elapsed() < NO_PAGE_LIMIT {
                last = None;
                continue;
            }
            let read = now.page.as_ref().map(|p| (p.loading, p.cut, p.text.len()));
            if let (true, Some((loading, cut, length))) = (opens_page, read) {
                let waited = shown_since.get_or_insert_with(Instant::now).elapsed();
                // Ads and counters can keep a page "loading", and a results page goes on writing for
                // many seconds with its answer already at the top.
                let still = last.as_ref() == Some(&(now.active_app.clone(), now.window_title.clone(), 0, read));
                same = if still { same + 1 } else { 0 };
                let is_ready = !cut && length > 0 && still && (!loading || length >= FULL_PAGE && same >= STILL_LOOKS);
                if is_ready || waited >= patience_with(length) {
                    return Some(OpenedPage { context: now, waited: start.elapsed(), looks });
                }
                last = Some((now.active_app, now.window_title, 0, read));
                continue;
            }
            let shape = (now.active_app, now.window_title, now.elements.len(), read);
            if last.as_ref() == Some(&shape) {
                return None;
            }
            last = Some(shape);
        }
        None
    }

    /// Whether this click lands where another window covers the app.
    fn is_covered(&self, action: &AgentAction) -> bool {
        matches!(action, AgentAction::Click { x, y, .. } if self.platform.is_behind() && !self.platform.is_in_sight(*x, *y))
    }

    /// A click that worked changes something: a window, a button, the text, or who has the keyboard.
    async fn click_was_felt(&self, config: &AppConfig, action: &AgentAction, before: &ScreenContext) -> bool {
        let AgentAction::Click { x, y, .. } = action else { return true };
        if config.safety.action_delay_ms == 0 {
            return true;
        }
        let control = |c: &ScreenContext| control_at(c, *x, *y);
        let target = control(before);
        // Going to a field that already had the keyboard, or to the section of the settings that is
        // already open, changes nothing and is right.
        if target.as_ref().is_some_and(|(role, _)| ["AXTextField", "AXTextArea", "AXSearchField", "AXComboBox", "AXRow"].contains(&role.as_str())) {
            return true;
        }
        let windows = |c: &ScreenContext| {
            let names: Vec<_> = c.visible_windows.iter().map(|w| (w.app.clone(), w.title.clone())).collect();
            (c.active_app.clone(), c.window_title.clone(), c.work_frame.clone(), names)
        };
        let content = |c: &ScreenContext| {
            let controls: Vec<_> = c.elements.iter().map(|e| (e.role.clone(), e.title.clone(), e.value.clone(), e.checked, e.bounds.clone())).collect();
            (controls, c.page.clone(), c.focus.clone())
        };
        let start = Instant::now();
        let limit = if self.is_covered(action) { FELT_BEHIND_LIMIT } else { FELT_LIMIT };
        while start.elapsed() < limit && !self.kill_switch.is_tripped() {
            tokio::time::sleep(Duration::from_millis(100)).await;
            let Ok(now) = self.platform.capture_context(false, MAX_ELEMENTS).await else { return true };
            if windows(&now) != windows(before) {
                return true;
            }
            // For what cannot be undone, a clock that moved is not enough: the button itself has to go.
            if cannot_undo(action) && target.is_some() {
                if control(&now) != target {
                    return true;
                }
            } else if content(&now) != content(before) {
                return true;
            }
        }
        self.kill_switch.is_tripped()
    }

    /// Looks until the screen shows what is expected. None when it never does, or cannot be looked at.
    async fn wait_until(&self, config: &AppConfig, shows: impl Fn(&ScreenContext) -> bool) -> Option<Box<Seen>> {
        let start = Instant::now();
        loop {
            match self.look(config, false).await {
                Ok(Look::Seen(seen)) if shows(&seen.context) => return Some(seen),
                Ok(Look::Seen(_)) => {}
                _ => return None,
            }
            if config.safety.action_delay_ms == 0
                || start.elapsed() > SHOWN_LIMIT
                || self.kill_switch.is_tripped()
                || self.steering.is_waiting()
            {
                return None;
            }
            tokio::time::sleep(Duration::from_millis(60)).await;
        }
    }

    /// Closes the document in front and answers the panel that asks about saving, with the yes of
    /// the person. Anything unexpected goes to the AI.
    async fn close_unsaved(
        &self,
        config: &AppConfig,
        named: Option<&str>,
        provider: &str,
        step: &mut u32,
        history: &mut Vec<String>,
        failures: &mut u32,
        emit: &mut (impl FnMut(SessionEvent) + Send),
    ) -> Step {
        // Another document in front is never closed in its place.
        let is_it = |now: &ScreenContext| {
            object_on_screen(now).is_some_and(|front| named.is_none_or(|name| is_same_document(name, &front)))
        };
        let Some(open) = self.wait_until(config, |now| is_app(now, "textedit") && is_it(now)).await else { return Step::Unseen };
        let Some(document) = object_on_screen(&open.context) else { return Step::Unseen };
        let say = format!("Vou fechar “{document}” sem salvar.");
        let timing = |seen: &Seen| StepTiming { look_ms: seen.look_ms, ..Default::default() };
        let mut panel = open;
        // The panel can be open already, from an earlier try.
        if discard_button(&panel.context).is_none() {
            let close = AgentAction::PressHotkey { keys: vec!["cmd".to_string(), "w".to_string()] };
            *step += 1;
            match self.run_action(config, provider, &say, &close, *step, &panel, timing(&panel), history, failures, emit).await {
                Step::Next => {}
                other => return other,
            }
            let before = panel.context.window_title.clone();
            let answered = |now: &ScreenContext| discard_button(now).is_some() || now.window_title != before;
            let Some(now) = self.wait_until(config, answered).await else { return Step::Unseen };
            panel = now;
        }
        let summary = match discard_button(&panel.context) {
            // Nothing was waiting to be saved, or macOS had already saved it.
            None => format!("Fechei “{document}”. O Mac não perguntou sobre salvar."),
            Some(discard) => {
                *step += 1;
                match self.run_action(config, provider, &say, &discard, *step, &panel, timing(&panel), history, failures, emit).await {
                    // Pressed with their yes, whether or not the screen showed it.
                    Step::Next | Step::Unseen => {}
                    other => return other,
                }
                // The panel can be gone for a moment with the document still there.
                let closed = |now: &ScreenContext| {
                    discard_button(now).is_none() && !(is_app(now, "textedit") && object_on_screen(now).as_ref() == Some(&document))
                };
                if self.wait_until(config, closed).await.is_none() {
                    // macOS can lose the press. Their yes was for this button and this document: if both are
                    // still there, it is pressed once more, and only once.
                    let Ok(Look::Seen(now)) = self.look(config, false).await else { return Step::Unseen };
                    let same = is_app(&now.context, "textedit") && object_on_screen(&now.context).as_ref() == Some(&document);
                    let Some(again) = discard_button(&now.context).filter(|_| same) else { return Step::Unseen };
                    if self.kill_switch.is_tripped() || self.steering.is_waiting() || self.platform.execute_action(&again).await.is_err() {
                        return Step::Unseen;
                    }
                    self.audit.record(provider, config.mode, &now.context.active_app, &describe_action(&again), "executed", None, None);
                    if self.wait_until(config, closed).await.is_none() {
                        return Step::Unseen;
                    }
                }
                format!("Fechei “{document}” sem salvar.")
            }
        };
        self.audit.record(provider, config.mode, &panel.context.active_app, "Fechar sem salvar", "completed", None, None);
        emit(SessionEvent::Completed { summary: summary.clone(), steps: *step, answer: None });
        Step::End(Ok(summary))
    }

    /// The page asked for is on screen: a browser came to the front, or what was there changed.
    async fn page_appeared(&self, config: &AppConfig, before: &ScreenContext) -> bool {
        let start = Instant::now();
        while config.safety.action_delay_ms > 0 && !self.kill_switch.is_tripped() {
            match self.platform.capture_context(false, 0).await {
                Ok(now) if now.active_app != before.active_app || now.window_title != before.window_title => return true,
                // The same search again changes nothing on screen.
                Ok(now) if start.elapsed() >= SAME_PAGE_LIMIT => {
                    return is_browser(&now);
                }
                Ok(_) => tokio::time::sleep(Duration::from_millis(120)).await,
                Err(_) => return false,
            }
        }
        true
    }

    /// The task runs behind what the person is using, unless they asked to see something.
    pub async fn run_goal<F>(&self, config: AppConfig, goal: String, mut emit: F) -> Result<String, String>
    where
        F: FnMut(SessionEvent) + Send,
    {
        self.screen_refused.store(false, Ordering::SeqCst);
        self.may_copy.store(is_about_copying(&goal), Ordering::SeqCst);
        let behind = config.behind && config.mode != AgentMode::Guide && !self.only_shows(&goal);
        if !behind {
            return self.run_in_place(config, goal, emit).await;
        }
        self.platform.go_behind();
        let mut acted = false;
        let result = self
            .run_in_place(config, goal, |ev| {
                acted |= matches!(ev, SessionEvent::Executed { .. });
                emit(ev);
            })
            .await;
        if let Some(app) = self.platform.come_back().filter(|_| acted) {
            emit(SessionEvent::WorkedBehind { app });
        }
        result
    }

    /// "Abra o Safari" and "pesquise cortinas" are asked to be seen.
    fn only_shows(&self, goal: &str) -> bool {
        shortcut(goal, &self.conversation).is_none()
            && follow_up(goal, &self.conversation).is_none()
            && !is_question(goal)
            && quick_plan(goal).is_some_and(|p| {
                p.done && p.actions.iter().any(|a| matches!(a, AgentAction::OpenApp { .. } | AgentAction::OpenUrl { .. }))
            })
    }

    async fn run_in_place<F>(
        &self,
        config: AppConfig,
        goal: String,
        mut emit: F,
    ) -> Result<String, String>
    where
        F: FnMut(SessionEvent) + Send,
    {
        self.kill_switch.reset();
        let provider_name = config
            .providers
            .iter()
            .find(|p| p.id == config.active_provider_id)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| config.active_provider_id.clone());
        emit(SessionEvent::Started {
            session_id: Uuid::new_v4().to_string(),
            goal: goal.clone(),
            mode: config.mode,
            provider_name: provider_name.clone(),
            requested_by: self.requested_by.clone(),
        });

        let mut history: Vec<String> = Vec::new();
        let mut step = 0;
        let mut failures = 0;
        let mut wants_picture = config.mode == AgentMode::Guide;
        let mut opened_page = false;
        let mut just_read: Option<OpenedPage> = None;
        let mut insisted = false;
        // Asked for a picture that it already had. Twice in a row, it is going in circles.
        let mut asked_again = false;
        let mut asked_format_again = false;
        let mut doubted = false;
        let mut acts: Vec<AgentAction> = Vec::new();
        // Jev picks a button between two answers of the main AI, which plans first and has the last word.
        let (mut picked_in_a_row, mut unsure_picks, mut redirected) = (0, 0, false);
        let mut tried = false;
        // "E em Guarulhos na segunda?" after a forecast is a whole question.
        let whole = follow_up(&goal, &self.conversation);
        if let Some(whole) = &whole {
            history.push(format!("The request goes on from the one before. In full: {whole}"));
        }
        let asks = config.mode != AgentMode::Guide && (whole.is_some() || is_question(&goal));
        // Reading the window in front first is a waste when the request is about something else.
        let stands_alone = config.mode != AgentMode::Guide && asks && !is_about_the_window(&goal);
        let does = config.mode != AgentMode::Guide;
        let short = does.then(|| shortcut(&goal, &self.conversation)).flatten();
        let mut proof = short.as_ref().map(|s| (s.app, s.proof.clone()));
        let mut plain_request =
            short.map(|s| s.plan).or_else(|| does.then(|| quick_plan(whole.as_ref().unwrap_or(&goal))).flatten());
        let max_turns = config.safety.max_steps_per_task.max(1);
        let mut asked_now = whole.clone().unwrap_or_else(|| goal.clone());

        for turn in 1..=max_turns {
            if self.kill_switch.is_tripped() {
                return Ok(stopped(&mut emit, STOPPED));
            }
            let said = self.steering.take();
            for text in &said {
                history.push(format!("THE PERSON NOW SAYS, and this comes first: {text}"));
                plain_request = None;
                proof = None;
                redirected = true;
            }
            // Another city or day for the same question: its search opens at once, as in a new request.
            if let Some(now) = asks.then_some(&said).filter(|s| s.len() == 1).and_then(|s| corrected(&s[0], &asked_now)) {
                history.push(format!("In full, the request is now: {now}"));
                plain_request = quick_plan(&now);
                asked_now = now;
                (just_read, opened_page) = (None, false);
            }
            if !self.platform.can_see_screen() {
                let reason = "Ainda não consigo ver a tela. Libere a Gravação de Tela para o OpenDive no macOS e reabra o app.";
                return Err(fail(&mut emit, reason.to_string()));
            }

            // A question about a page that has just opened goes with its text and its picture together.
            // Measured on a Mac: with the text alone the AI often asked for the picture, and that
            // second answer cost more than everything else.
            if opened_page && asks {
                wants_picture = true;
            }
            let first_look = if plain_request.is_some() || turn == 1 && stands_alone {
                self.glance(&config, plain_request.as_ref().is_some_and(|p| p.done)).await
            } else if let Some(page) = just_read.take().filter(|_| wants_picture) {
                self.look_at_opened(&config, page).await
            } else {
                self.look(&config, wants_picture).await
            };
            let mut seen = match first_look {
                Ok(Look::Seen(seen)) => seen,
                Ok(Look::Blocked { app, reason }) => {
                    return Ok(self.blocked_by_privacy(&config, &provider_name, &app, reason, &mut emit));
                }
                Err(err) => return Err(fail(&mut emit, err)),
            };
            // A page that says little in text is read by its picture, without spending an answer to ask.
            let is_thin = seen.context.page.as_ref().is_none_or(|p| p.text.len() < THIN_PAGE);
            if std::mem::take(&mut opened_page) && is_thin && !wants_picture {
                wants_picture = true;
                seen = match self.look(&config, true).await {
                    Ok(Look::Seen(seen)) => seen,
                    Ok(Look::Blocked { app, reason }) => {
                        return Ok(self.blocked_by_privacy(&config, &provider_name, &app, reason, &mut emit));
                    }
                    Err(err) => return Err(fail(&mut emit, err)),
                };
            }
            // Nothing of it was read: the screen says it is thinking, not looking at that app.
            let glanced = turn == 1 && seen.context.elements.is_empty() && seen.context.page.is_none();
            emit(SessionEvent::Perceived {
                step: turn,
                active_app: if glanced { String::new() } else { name_on_screen(&seen.context) },
                window_title: seen.context.window_title.clone(),
                elements_count: seen.context.elements.len(),
                injection_warnings: seen.warnings.clone(),
                picture_withheld: seen.picture_withheld && wants_picture,
                // Behind, nothing of it is in the way of the bar.
                work_frame: seen.context.work_frame.clone().filter(|_| !seen.context.behind),
                behind: seen.context.behind,
            });

            // Ask the model, unless the request is plain enough
            let thinking = Instant::now();
            let (plan, used_provider) = if let Some(plan) = plain_request.take() {
                (plan, "Sem IA".to_string())
            } else {
                let (say_tx, mut say_rx) = tokio::sync::mpsc::unbounded_channel();
                let needs_main_model = failures > 0 || asked_format_again || doubted || insisted || turn > 6;
                let may_pick = config.jev.enabled
                    && does
                    && !asks
                    && !redirected
                    && !needs_main_model
                    && !wants_picture
                    && !acts.is_empty()
                    && seen.warnings.is_empty()
                    && picked_in_a_row < MOST_PICKS
                    && unsure_picks < MOST_DOUBTS;
                let why_not = std::sync::Mutex::new(None);
                let request = PlanRequest {
                    goal: &goal,
                    step: turn,
                    history: &history,
                    conversation: &self.conversation,
                    context: &seen.context,
                    needs_main_model,
                    choosing: may_pick.then(|| Choosing { done: acts.iter().map(jev::told).collect(), why_not: &why_not }),
                };
                let mut shown = false;
                let answer = {
                    let planning = self.planner.plan_next_action(&config, request, say_tx);
                    tokio::pin!(planning);
                    loop {
                        tokio::select! {
                            biased;
                            _ = self.kill_switch.cancelled() => return Ok(stopped(&mut emit, STOPPED)),
                            _ = self.steering.arrived() => break None,
                            Some(text) = say_rx.recv() => {
                                // Whether it was done is known only with the whole answer.
                                if config.mode == AgentMode::Guide || (text.contains(' ') && !claims_an_act(&text)) {
                                    shown = true;
                                    emit(SessionEvent::Saying { turn, text });
                                } else if std::mem::take(&mut shown) {
                                    emit(SessionEvent::Saying { turn, text: String::new() });
                                }
                            }
                            answer = &mut planning => break Some(answer),
                        }
                    }
                };
                if let Some(Ok((_, by))) = &answer {
                    let picked = by == jev::NAME;
                    unsure_picks += u32::from(may_pick && !picked);
                    picked_in_a_row = if picked { picked_in_a_row + 1 } else { 0 };
                }
                // Where the click was for Jev to pick and it did not, the history says why.
                let why = why_not.lock().unwrap().take().or_else(|| {
                    let reason = if wants_picture { "este passo precisava da imagem da tela" }
                        else if needs_main_model || redirected { "este passo era difícil e ficou com a IA principal" }
                        else if picked_in_a_row >= MOST_PICKS || unsure_picks >= MOST_DOUBTS { "a IA principal precisava conferir" }
                        else { return None };
                    (config.jev.enabled && does && !asks && !acts.is_empty() && !may_pick).then(|| reason.to_string())
                });
                if let Some(why) = why {
                    self.audit.record(jev::NAME, config.mode, &seen.context.active_app, &format!("O Jev não escolheu: {why}"), "jev_skipped", None, None);
                }
                match answer {
                    None => continue,
                    Some(Ok(answer)) => answer,
                    Some(Err(err)) if !asked_format_again && unreadable_answer(&err).is_some() => {
                        self.audit.record(&provider_name, config.mode, &seen.context.active_app, &err, "bad_format", None, None);
                        asked_format_again = true;
                        // What was half written on screen goes away.
                        emit(SessionEvent::Saying { turn, text: String::new() });
                        history.push("Your last answer could not be read, so NOTHING of it was done. Answer again with only the JSON object, using only the listed action types.".to_string());
                        continue;
                    }
                    // Twice in plain words: the words are worth more to the person than an error.
                    Some(Err(err)) if unreadable_answer(&err).is_some_and(is_prose) => {
                        let say = unreadable_answer(&err).unwrap_or_default().to_string();
                        (ModelPlan { say, done: true, ..Default::default() }, provider_name.clone())
                    }
                    Some(Err(err)) => {
                        self.audit.record(
                            &provider_name,
                            config.mode,
                            &seen.context.active_app,
                            &err,
                            "provider_error",
                            None,
                            None,
                        );
                        return Err(fail(&mut emit, err));
                    }
                }
            };
            let mut think_ms = elapsed_ms(thinking);
            // Said it did something, with nothing done so far and nothing to do now.
            let ends = plan.done || plan.actions.is_empty();
            let empty_claim = ends && plan.actions.is_empty() && acts.is_empty() && !tried && claims_an_act(&plan.say) && !asks_about_the_past(&goal);
            // Asked something and got "I opened the search" for an answer.
            let no_answer = ends && plan.actions.is_empty() && asks && !plan.unsure && !acts.is_empty() && claims_an_act(&plan.say)
                && !plan.say.contains(|c: char| c.is_ascii_digit()) && !asks_about_the_past(&goal);
            if config.mode != AgentMode::Guide && (empty_claim || no_answer) && !doubted {
                doubted = true;
                self.audit.record(&used_provider, config.mode, &seen.context.active_app, &plan.say, "claim_refused", None, None);
                emit(SessionEvent::Saying { turn, text: String::new() });
                history.push(if empty_claim {
                    format!("You said \"{}\", but NOTHING was done yet: no action ran in this request. Do it now with actions, or answer what was asked.", plan.say)
                } else {
                    "The person asked a question and you only said what you opened. Read the page, with look if needed, and give the answer itself.".to_string()
                });
                wants_picture = no_answer;
                continue;
            }
            if config.mode != AgentMode::Guide && empty_claim {
                emit(SessionEvent::Saying { turn, text: String::new() });
                self.audit.record(&used_provider, config.mode, &seen.context.active_app, &plan.say, "claim_refused", None, None);
                emit(SessionEvent::Completed { summary: NOT_DONE.to_string(), steps: step, answer: None });
                return Ok(NOT_DONE.to_string());
            }
            let say = if config.mode == AgentMode::Guide { plan.say.clone() } else { before_acting(&plan.say, &plan.actions) };
            if !say.is_empty() {
                emit(SessionEvent::Saying { turn, text: say.clone() });
                history.push(format!("You said: {say}"));
            }

            let had_picture = wants_picture;
            wants_picture = config.mode == AgentMode::Guide;
            let mut interrupted = false;
            let mut last_action = None;
            for (i, action) in plan.actions.iter().take(MAX_ACTIONS_PER_ANSWER).enumerate() {
                if matches!(action, AgentAction::Look) {
                    if seen.picture_withheld {
                        history.push("The picture is not available: a protected app is visible. Use the controls or ask the person.".to_string());
                    } else if had_picture && asked_again {
                        return Err(fail(&mut emit, "Olhei a tela mais de uma vez e não consegui seguir. Tente pedir de outro jeito.".to_string()));
                    } else if had_picture {
                        asked_again = true;
                        history.push("You asked to look, but the picture was already with you and this is a new one of the same screen. Answer from it, or do something else.".to_string());
                    }
                    wants_picture = true;
                    interrupted = true;
                    break;
                }
                // The screen changed with the previous action. Look again before touching it:
                // a protected app may be in front now, or another button under the same point.
                let took_long = i == 0 && think_ms > LONG_THOUGHT_MS;
                if i > 0 || took_long {
                    if self.steering.is_waiting() {
                        interrupted = true;
                        break;
                    }
                    if let Some(previous) = last_action {
                        self.settle(&config, previous, &seen.context, false).await;
                    }
                    let app_before = seen.context.active_app.clone();
                    seen = match self.look(&config, false).await {
                        Ok(Look::Seen(seen)) => seen,
                        Ok(Look::Blocked { app, reason }) => {
                            return Ok(self.blocked_by_privacy(&config, &used_provider, &app, reason, &mut emit));
                        }
                        Err(err) => return Err(fail(&mut emit, err)),
                    };
                    // A quick task presses keys without asking anyone: only in the app it is for.
                    // It can take a moment to come forward, and giving up now would cost several seconds of AI.
                    if let Some((app, _)) = proof.as_ref().filter(|(app, _)| !is_app(&seen.context, app)) {
                        if let Some(there) = self.wait_until(&config, |now| is_app(now, app)).await {
                            seen = there;
                        }
                    }
                    if proof.as_ref().is_some_and(|(app, _)| !is_app(&seen.context, app)) {
                        history.push(format!("Not done, {} is still in front: {}", seen.context.active_app, describe_action(action)));
                        interrupted = true;
                        break;
                    }
                    if i > 0 {
                        think_ms = 0;
                    } else if seen.context.active_app != app_before && touches_front_app(action) {
                        // The person went to another app meanwhile: this was planned for the first one.
                        history.push(format!(
                            "Not done, the person changed from {app_before} to {} in the meantime: {}",
                            seen.context.active_app,
                            describe_action(action)
                        ));
                        interrupted = true;
                        break;
                    }
                }
                step += 1;
                asked_again = false;
                let timing = StepTiming { look_ms: seen.look_ms, think_ms, act_ms: 0 };
                let outcome = self
                    .run_action(&config, &used_provider, &say, action, step, &seen, timing, &mut history, &mut failures, &mut emit)
                    .await;
                last_action = Some(action);
                match outcome {
                    Step::Next => acts.push(action.clone()),
                    Step::Replan => {
                        interrupted = true;
                        break;
                    }
                    Step::Unseen => {
                        // The picture tells whether something changed that has no name.
                        wants_picture = true;
                        tried = true;
                        interrupted = true;
                        break;
                    }
                    Step::End(result) => return result,
                }
            }

            let proof_wanted = proof.take();
            if interrupted || self.steering.is_waiting() {
                continue;
            }
            // Done without the AI: the screen has to show it. Otherwise the AI takes over from here.
            if let Some((_, proof)) = proof_wanted {
                let ended = match &proof {
                    Proof::CloseUnsaved { named } => {
                        match self.close_unsaved(&config, named.as_deref(), &used_provider, &mut step, &mut history, &mut failures, &mut emit).await {
                            Step::End(result) => return result,
                            _ => None,
                        }
                    }
                    _ => self.wait_until(&config, |now| proof.is_on(now)).await.map(|_| plan.result.clone()),
                };
                if let Some(summary) = ended {
                    self.audit.record(&used_provider, config.mode, &seen.context.active_app, &plan.say, "completed", None, None);
                    emit(SessionEvent::Completed { summary: summary.clone(), steps: step, answer: None });
                    return Ok(summary);
                }
                if !self.steering.is_waiting() {
                    history.push("The steps above ran without you, but the screen does not show the result yet. Look at what is there, do NOT repeat what already worked, and finish it.".to_string());
                    tried = true;
                    wants_picture = true;
                }
                continue;
            }
            // Giving up without having seen the screen, or on the first page: once, another try.
            let one_page_only = asks && matches!(acts.as_slice(), [AgentAction::OpenUrl { .. }]);
            if plan.unsure && plan.actions.is_empty() && !insisted && (one_page_only || !had_picture && !seen.picture_withheld) {
                insisted = true;
                wants_picture = true;
                history.push(if had_picture {
                    "You were giving up on the first page. Read it again with the picture, scroll down, or open one other page before you end."
                } else {
                    "You were giving up without looking. The picture is attached now: read it, scroll, or try one other page before you end."
                }.to_string());
                continue;
            }
            let opened = matches!(last_action, Some(AgentAction::OpenUrl { .. }));
            // A question does not end on the search: the answer is on the page that just opened.
            let still_to_read = asks && opened;
            // Pointing at the screen, or an answer with nothing to do, ends the turn.
            if (plan.done && !still_to_read) || plan.actions.is_empty() || config.mode == AgentMode::Guide {
                self.audit.record(
                    &used_provider,
                    config.mode,
                    &seen.context.active_app,
                    &plan.say,
                    "completed",
                    None,
                    Some(StepTiming { look_ms: if plan.actions.is_empty() { seen.look_ms } else { 0 }, think_ms, act_ms: 0 }),
                );
                let summary = if opened && !self.page_appeared(&config, &seen.context).await {
                    NOT_SEEN.to_string()
                } else if config.mode == AgentMode::Guide && !plan.say.is_empty() {
                    plan.say
                } else {
                    let result = if plan.result.trim().is_empty() || plan.actions.is_empty() { &plan.say } else { &plan.result };
                    closing(result, &acts)
                };
                let answer = checked_answer(plan.answer, &seen.context);
                emit(SessionEvent::Completed { summary: summary.clone(), steps: step, answer });
                return Ok(summary);
            }
            if let Some(action) = last_action {
                just_read = self.settle(&config, action, &seen.context, true).await;
                opened_page = matches!(action, AgentAction::OpenUrl { .. });
                if let Some(page) = &just_read {
                    let text = page.context.page.as_ref();
                    let summary = format!(
                        "Ler a página: {} letras em {} olhadas{}",
                        text.map_or(0, |p| p.text.len()),
                        page.looks,
                        if text.is_some_and(|p| p.loading) { ", ainda carregando" } else { "" },
                    );
                    let timing = StepTiming { look_ms: page.waited.as_millis() as u64, ..Default::default() };
                    self.audit.record(&used_provider, config.mode, &page.context.active_app, &summary, "page_read", None, Some(timing));
                }
            }
        }

        let msg = format!("Parei depois de {max_turns} rodadas para não me perder. Quer que eu continue?");
        emit(SessionEvent::Completed { summary: msg.clone(), steps: step, answer: None });
        Ok(msg)
    }

    /// The app only takes this action in front. Asks the person for the screen instead of taking their
    /// mouse. None when the screen is ours and the action can go on.
    #[allow(clippy::too_many_arguments)]
    async fn ask_for_the_screen(
        &self,
        config: &AppConfig,
        action: &AgentAction,
        context: &ScreenContext,
        step: u32,
        record: &(impl Fn(&str, Option<String>, Option<StepTiming>) + Sync),
        history: &mut Vec<String>,
        failures: &mut u32,
        emit: &mut (impl FnMut(SessionEvent) + Send),
    ) -> Option<Step> {
        let summary = describe_action(action);
        let mut refuse = |history: &mut Vec<String>, emit: &mut dyn FnMut(SessionEvent)| {
            record("needs_front", None, None);
            *failures += 1;
            let message = format!("O {} só aceita isto na frente, e a tela ficou com você.", context.active_app);
            emit(SessionEvent::Failed { step, message });
            history.push(format!("{summary}: NOT DONE. This app only takes it in front, and the person is using the screen. Try another way, such as a menu shortcut or another button, or end and say plainly what is missing."));
            Some(Step::Replan)
        };
        if self.screen_refused.load(Ordering::SeqCst) {
            return refuse(history, emit);
        }
        let request_id = Uuid::new_v4().to_string();
        let (tx, rx) = oneshot::channel();
        self.pending_approvals.lock().await.insert(request_id.clone(), tx);
        emit(SessionEvent::ApprovalNeeded {
            request: ApprovalRequest {
                request_id: request_id.clone(),
                reason: "Este app só aceita esta ação com a janela na frente.".to_string(),
                risk_level: "low".to_string(),
                irreversible: false,
                app: context.active_app.clone(),
                object: None,
                asked_on_screen: None,
                needs_screen: true,
                action_summary: summary.clone(),
                action: action.clone(),
            },
        });
        let lent = tokio::select! {
            biased;
            _ = self.kill_switch.cancelled() => false,
            _ = self.steering.arrived() => {
                self.pending_approvals.lock().await.remove(&request_id);
                history.push(format!("Not done, the person answered something else instead: {summary}"));
                return Some(Step::Replan);
            }
            answer = rx => answer.unwrap_or(false),
        };
        if self.kill_switch.is_tripped() {
            return Some(Step::End(Ok(stopped(emit, STOPPED))));
        }
        if !lent {
            self.screen_refused.store(true, Ordering::SeqCst);
            return refuse(history, emit);
        }
        record("screen_lent", None, None);
        if let Err(err) = self.platform.borrow_screen().await {
            return Some(Step::End(Err(fail(emit, err))));
        }
        // The same checks as after any other yes: it was for what was there.
        let change = match self.look(config, false).await {
            Ok(Look::Seen(now)) => changed_since(action, context, &now.context),
            Ok(Look::Blocked { reason, .. }) => {
                emit(SessionEvent::Blocked { reason: reason.clone() });
                return Some(Step::End(Ok(reason)));
            }
            Err(err) => return Some(Step::End(Err(fail(emit, err)))),
        };
        if let Some(change) = change {
            history.push(format!("Not done, {change}: {summary}"));
            emit(SessionEvent::Failed { step, message: "A tela mudou antes disso, então não fiz.".to_string() });
            return Some(Step::Replan);
        }
        None
    }

    /// Checks, asks when needed and runs one action.
    #[allow(clippy::too_many_arguments)]
    async fn run_action(
        &self,
        config: &AppConfig,
        provider: &str,
        say: &str,
        action: &AgentAction,
        step: u32,
        seen: &Seen,
        mut timing: StepTiming,
        history: &mut Vec<String>,
        failures: &mut u32,
        emit: &mut (impl FnMut(SessionEvent) + Send),
    ) -> Step {
        let context = &seen.context;
        let summary = describe_action(action);
        let audit_summary = audit_text(action);
        let record = |outcome: &str, flag: Option<String>, timing: Option<StepTiming>| {
            self.audit.record(provider, config.mode, &context.active_app, &audit_summary, outcome, flag, timing);
        };
        emit(SessionEvent::Planned {
            step,
            thought: say.to_string(),
            action_summary: summary.clone(),
            action: action.clone(),
            by_jev: provider == jev::NAME,
        });

        // What the person copied in their own app is not a place for a task behind to keep things.
        if context.behind && uses_clipboard(action) && !self.may_copy.load(Ordering::SeqCst) {
            record("clipboard_kept", None, None);
            *failures += 1;
            if *failures > MAX_FAILURES {
                return Step::End(Err(fail(emit, "Não consegui fazer isso sem trocar o que você copiou.".to_string())));
            }
            emit(SessionEvent::Failed { step, message: "Não usei o copiar e colar, para não trocar o que você copiou.".to_string() });
            history.push(format!("{summary}: NOT DONE. The clipboard belongs to the person, who is using the Mac now. Read the text from the screen and write it with type_text."));
            return Step::Replan;
        }

        let mut before = None;
        // Safety policy before touching the Mac
        match evaluate_action_in_context(action, config.mode, &config.safety, context, !seen.warnings.is_empty()) {
            SafetyVerdict::Allow => {}
            SafetyVerdict::Block { reason } => {
                record("blocked_safety", Some(reason.clone()), None);
                // An address of another kind, such as a shortcut into System Settings, stays closed, and
                // there is a plain way to the same place. Real case, Dec 31: the task ended there.
                if matches!(action, AgentAction::OpenUrl { .. }) && config.mode != AgentMode::Guide && *failures < MAX_FAILURES {
                    *failures += 1;
                    history.push("That address was BLOCKED and was not opened: open_url is only for http and https pages. Do not try another address of this kind. Use open_app and click your way there.".to_string());
                    emit(SessionEvent::Failed { step, message: reason });
                    return Step::Replan;
                }
                emit(SessionEvent::Blocked { reason: reason.clone() });
                return Step::End(Ok(reason));
            }
            SafetyVerdict::RequireApproval { risk_level, reason } => {
                let request_id = Uuid::new_v4().to_string();
                let in_front = touches_front_app(action);
                // What was not saved is gone for good. Elsewhere, "Apagar" sends to the Trash.
                let throws_away = match action {
                    AgentAction::Click { target_label: Some(label), .. } => discards(label),
                    AgentAction::PressHotkey { keys } => presses_discard(keys),
                    _ => false,
                };
                let asked_on_screen = in_front.then(|| question_on_screen(context)).flatten();
                let (tx, rx) = oneshot::channel();
                self.pending_approvals.lock().await.insert(request_id.clone(), tx);
                emit(SessionEvent::ApprovalNeeded {
                    request: ApprovalRequest {
                        request_id: request_id.clone(),
                        reason: reason.clone(),
                        risk_level,
                        irreversible: cannot_undo(action) || (asked_on_screen.is_some() && throws_away),
                        app: if in_front { context.active_app.clone() } else { String::new() },
                        object: in_front.then(|| object_on_screen(context)).flatten(),
                        asked_on_screen: asked_on_screen.clone(),
                        needs_screen: false,
                        action_summary: summary.clone(),
                        action: action.clone(),
                    },
                });
                let approved = tokio::select! {
                    biased;
                    _ = self.kill_switch.cancelled() => false,
                    // Writing something else is a no to this action.
                    _ = self.steering.arrived() => {
                        self.pending_approvals.lock().await.remove(&request_id);
                        record("rejected_by_user", Some(reason), None);
                        history.push(format!("Not done, the person answered something else instead: {summary}"));
                        return Step::Replan;
                    }
                    answer = rx => answer.unwrap_or(false),
                };
                if self.kill_switch.is_tripped() {
                    record("rejected_by_user", Some(reason), None);
                    return Step::End(Ok(stopped(emit, STOPPED)));
                }
                if !approved {
                    record("rejected_by_user", Some(reason), None);
                    return Step::End(Ok(stopped(emit, "Tudo bem, não fiz. Me diga como prefere continuar.")));
                }
                // Time spent deciding is the person's, not the app's
                timing.think_ms = 0;
                // Meanwhile the screen may have changed, and their yes was for what was there.
                if touches_front_app(action) {
                    let mut now = match self.look(config, false).await {
                        Ok(Look::Seen(now)) => now.context,
                        Ok(Look::Blocked { app, reason }) => {
                            return Step::End(Ok(self.blocked_by_privacy(config, provider, &app, reason, emit)));
                        }
                        Err(err) => return Step::End(Err(fail(emit, err))),
                    };
                    // Answering can bring another app forward. Their yes was for the app that was there, so
                    // it comes back once. What is checked below stays the same.
                    if now.active_app != context.active_app {
                        let back = AgentAction::OpenApp { app_name: context.active_app.clone() };
                        if self.platform.execute_action(&back).await.is_ok() {
                            self.settle(config, &back, &now, false).await;
                            match self.look(config, false).await {
                                Ok(Look::Seen(again)) => now = again.context,
                                Ok(Look::Blocked { app, reason }) => {
                                    return Step::End(Ok(self.blocked_by_privacy(config, provider, &app, reason, emit)));
                                }
                                Err(err) => return Step::End(Err(fail(emit, err))),
                            }
                        }
                    }
                    if let Some(change) = changed_since(action, context, &now) {
                        record("not_done", Some(reason), None);
                        history.push(format!("Not done, {change}: {summary}"));
                        emit(SessionEvent::Failed { step, message: "A tela mudou antes disso, então não fiz.".to_string() });
                        return Step::Replan;
                    }
                    before = Some(now);
                }
            }
        }

        match action {
            AgentAction::AskUser { question } => {
                record("awaiting_user_input", None, None);
                emit(SessionEvent::Completed { summary: question.clone(), steps: step, answer: None });
                return Step::End(Ok(question.clone()));
            }
            AgentAction::Done { summary } => {
                record("completed", None, None);
                emit(SessionEvent::Completed { summary: summary.clone(), steps: step, answer: None });
                return Step::End(Ok(summary.clone()));
            }
            AgentAction::AnnotateOverlay { annotations, message } => {
                emit(SessionEvent::OverlayUpdated {
                    annotations: annotations.clone(),
                    message: Some(message.clone()),
                });
                record("overlay_drawn", None, Some(timing));
                emit(SessionEvent::Executed { step, action_summary: summary.clone(), output: message.clone() });
                history.push(format!("{summary}: ok"));
                return Step::Next;
            }
            AgentAction::ClearOverlay => {
                emit(SessionEvent::OverlayUpdated { annotations: Vec::new(), message: None });
                emit(SessionEvent::Executed { step, action_summary: summary, output: "Marcações limpas.".to_string() });
                history.push("Marks cleared".to_string());
                return Step::Next;
            }
            _ => {}
        }

        // A correction that is being written, or has just arrived, comes before any action.
        tokio::select! {
            _ = self.kill_switch.cancelled() => {}
            _ = self.steering.finished_writing() => {}
        }
        if self.steering.is_waiting() {
            history.push(format!("Not done, the person wrote something new first: {summary}"));
            emit(SessionEvent::Failed { step, message: "Você mudou o pedido antes disso, então não fiz.".to_string() });
            return Step::Replan;
        }
        if self.kill_switch.is_tripped() {
            return Step::End(Ok(stopped(emit, "Parei antes de agir.")));
        }
        if let Some((x, y)) = place_of(action).filter(|_| config.pointer && self.platform.is_behind()) {
            let in_sight = self.platform.is_in_sight(x, y);
            emit(SessionEvent::Pointing { x, y, in_sight });
            if in_sight && config.safety.action_delay_ms > 0 {
                tokio::time::sleep(POINTER_TRAVEL).await;
            }
        }
        let mut acting = Instant::now();
        // Dropping the future also ends the command it was running.
        let mut result = tokio::select! {
            _ = self.kill_switch.cancelled() => {
                record("stopped_by_user", None, None);
                return Step::End(Ok(stopped(emit, "Parei no meio da ação.")));
            }
            result = self.platform.execute_action(action) => result,
        };
        if result.as_ref().is_err_and(|e| e == NEEDS_FRONT) {
            if let Some(other) = self.ask_for_the_screen(config, action, before.as_ref().unwrap_or(context), step, &record, history, failures, emit).await {
                return other;
            }
            acting = Instant::now();
            result = tokio::select! {
                _ = self.kill_switch.cancelled() => {
                    record("stopped_by_user", None, None);
                    return Step::End(Ok(stopped(emit, "Parei no meio da ação.")));
                }
                result = self.platform.execute_action(action) => result,
            };
        }
        timing.act_ms = elapsed_ms(acting);
        match result {
            Ok(_) if !self.click_was_felt(config, action, before.as_ref().unwrap_or(context)).await => {
                record("no_effect", None, Some(timing));
                *failures += 1;
                // Behind other windows, a page may take the click and only show it later. Clicking again
                // could send the same form twice.
                let behind = self.is_covered(action);
                let message = if behind { "Cliquei, mas ainda não vi o resultado." } else { "Cliquei, mas nada mudou na tela." }.to_string();
                if *failures > MAX_FAILURES {
                    return Step::End(Err(fail(emit, format!("Não consegui: {}. Nada mudou na tela.", lower_first(&summary)))));
                }
                emit(SessionEvent::Failed { step, message });
                history.push(if behind {
                    format!("{summary}: NOT CONFIRMED. The app is behind other windows and may show the result late, so the click may have worked. Do not click it again: wait and look. If it stays unclear, say that you clicked and could not confirm the result, never that it worked nor that it failed.")
                } else {
                    format!("{summary}: NO EFFECT, nothing changed on screen after it. Check the picture. If it did not work, try another way, such as the keyboard, and never say that it was done.")
                });
                Step::Unseen
            }
            Ok(output) => {
                let flag = (!seen.warnings.is_empty()).then(|| "prompt_injection_warning_present".to_string());
                record("executed", flag, Some(timing));
                emit(SessionEvent::Executed { step, action_summary: summary.clone(), output: output.clone() });
                // What a covered page shows can be from before the click.
                let late = if self.is_covered(action) { ". The app is covered by other windows and may show the result late: not seeing it does not mean that it failed" } else { "" };
                history.push(format!("{summary}: {output}{late}"));
                Step::Next
            }
            Err(err) => {
                record("action_error", None, Some(timing));
                *failures += 1;
                // A missing permission does not get better by trying another way.
                if *failures > MAX_FAILURES || err.contains("Acessibilidade") {
                    return Step::End(Err(fail(emit, err)));
                }
                emit(SessionEvent::Failed { step, message: err.clone() });
                history.push(format!("{summary}: FAILED, {err}"));
                Step::Replan
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::macos::sim::SimulatedMacController;
    use crate::models::{AnnotationShape, ModelPlan, OverlayAnnotation};
    use async_trait::async_trait;
    use std::sync::atomic::AtomicUsize;

    struct ScriptedPlanner {
        plans: Vec<ModelPlan>,
        idx: AtomicUsize,
        /// How many of the first answers never arrive in time.
        slow_answers: usize,
        saw: std::sync::Mutex<Vec<Vec<String>>>,
    }

    fn script(plans: Vec<ModelPlan>) -> ScriptedPlanner {
        ScriptedPlanner { plans, idx: AtomicUsize::new(0), slow_answers: 0, saw: Default::default() }
    }

    #[async_trait]
    impl ModelPlanner for ScriptedPlanner {
        async fn plan_next_action(
            &self,
            _config: &AppConfig,
            request: PlanRequest<'_>,
            _on_say: tokio::sync::mpsc::UnboundedSender<String>,
        ) -> Result<(ModelPlan, String), String> {
            let i = self.idx.fetch_add(1, Ordering::SeqCst);
            self.saw.lock().unwrap().push(request.history.to_vec());
            if i < self.slow_answers {
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
            let plan = self.plans.get(i).cloned().unwrap_or(ModelPlan {
                say: "Concluído".into(),
                actions: vec![],
                done: true,
                ..Default::default()
            });
            Ok((plan, "MockLLM".into()))
        }
    }

    #[tokio::test]
    async fn blocks_immediately_when_sensitive_app_is_active() {
        let dir = tempfile::tempdir().unwrap();
        let sim = Arc::new(SimulatedMacController::new());
        sim.set_active_window("1Password", "Cofre Pessoal");

        let planner = Arc::new(script(vec![]));
        let runtime = AgentRuntime::new(
            sim.clone(),
            planner,
            AuditLogger::new(dir.path().join("audit.jsonl")),
            KillSwitch::new(),
            Arc::new(Mutex::new(HashMap::new())),
        );

        let mut events = Vec::new();
        let res = runtime
            .run_goal(AppConfig::default(), "Exportar arquivo".into(), |ev| events.push(ev))
            .await
            .unwrap();

        assert!(res.contains("lista de bloqueio"));
        assert!(events.iter().any(|e| matches!(e, SessionEvent::Blocked { .. })));
        assert!(sim.executed_actions().is_empty());
    }

    fn planner(actions: Vec<AgentAction>) -> Arc<ScriptedPlanner> {
        Arc::new(script(
            actions
                .into_iter()
                .map(|action| ModelPlan { say: "Teste".into(), actions: vec![action], done: false, ..Default::default() })
                .collect(),
        ))
    }

    fn quick_config() -> AppConfig {
        let mut cfg = AppConfig::default();
        cfg.safety.action_delay_ms = 0;
        cfg
    }

    struct Behind {
        sim: Arc<SimulatedMacController>,
        script: Arc<ScriptedPlanner>,
        events: Vec<SessionEvent>,
        end: String,
    }

    /// Runs a task with an answer ready for every question.
    async fn run_behind(config: AppConfig, goal: &str, sim: SimulatedMacController, actions: Vec<AgentAction>, yes: bool) -> Behind {
        let dir = tempfile::tempdir().unwrap();
        let (sim, script) = (Arc::new(sim), planner(actions));
        let approvals: ApprovalMap = Arc::new(Mutex::new(HashMap::new()));
        let audit = AuditLogger::new(dir.path().join("audit.jsonl"));
        let runtime = AgentRuntime::new(sim.clone(), script.clone(), audit, KillSwitch::new(), approvals.clone());
        let mut events = Vec::new();
        let end = runtime
            .run_goal(config, goal.into(), |ev| {
                if let SessionEvent::ApprovalNeeded { request } = &ev {
                    let (approvals, id) = (approvals.clone(), request.request_id.clone());
                    tokio::spawn(async move {
                        let _ = approvals.lock().await.remove(&id).unwrap().send(yes);
                    });
                }
                events.push(ev);
            })
            .await
            .unwrap_or_else(|e| e);
        Behind { sim, script, events, end }
    }

    fn asked_for_screen(events: &[SessionEvent]) -> usize {
        events.iter().filter(|e| matches!(e, SessionEvent::ApprovalNeeded { request } if request.needs_screen)).count()
    }

    #[tokio::test]
    async fn works_behind_and_says_where_it_acts_and_where_it_ended() {
        let open = AgentAction::OpenApp { app_name: "Notes".into() };
        let ran = run_behind(quick_config(), "organize minhas notas", SimulatedMacController::new(), vec![open.clone(), click("Share", 1350.0, 70.0), click("Search Layers", 100.0, 110.0)], true).await;
        let points: Vec<_> = ran.events.iter().filter_map(|e| match e {
            SessionEvent::Pointing { x, in_sight, .. } => Some((*x, *in_sight)),
            _ => None,
        }).collect();
        assert_eq!(points, [(1350.0, true), (100.0, false)], "nothing is pointed at under another window");
        assert!(ran.events.iter().any(|e| matches!(e, SessionEvent::Perceived { behind: true, work_frame: None, .. })));
        assert!(matches!(ran.events.last(), Some(SessionEvent::WorkedBehind { app }) if app == "Notes"));
        assert!(!ran.sim.is_behind(), "the next request starts from the app in front");

        // The arrow can be off, and the whole thing too.
        let mut config = quick_config();
        config.pointer = false;
        let ran = run_behind(config.clone(), "organize minhas notas", SimulatedMacController::new(), vec![open.clone(), click("Share", 1350.0, 70.0)], true).await;
        assert!(!ran.events.iter().any(|e| matches!(e, SessionEvent::Pointing { .. })));
        config.behind = false;
        let ran = run_behind(config, "organize minhas notas", SimulatedMacController::new(), vec![open, click("Share", 1350.0, 70.0)], true).await;
        assert!(!ran.events.iter().any(|e| matches!(e, SessionEvent::WorkedBehind { .. } | SessionEvent::Perceived { behind: true, .. })));
    }

    /// Real case, Jan 1: a covered page saved the form, and the task said that it had not.
    #[tokio::test]
    async fn a_click_behind_without_a_visible_result_is_not_repeated_nor_called_a_failure() {
        let sim = SimulatedMacController::new();
        sim.ignores_clicks.store(true, Ordering::SeqCst);
        let open = AgentAction::OpenApp { app_name: "Notes".into() };
        let ran = run_behind(AppConfig::default(), "guarde o formulário", sim, vec![open, click("Guardar", 100.0, 400.0)], true).await;
        let saw = ran.script.saw.lock().unwrap();
        let told = saw.last().unwrap().iter().find(|h| h.contains("Clique em \"Guardar\"")).unwrap();
        assert!(told.contains("NOT CONFIRMED") && told.contains("Do not click it again"), "{told}");
        assert!(ran.events.iter().any(|e| matches!(e, SessionEvent::Failed { message, .. } if message.contains("ainda não vi"))));
    }

    #[tokio::test]
    async fn what_is_asked_to_be_seen_comes_to_the_front() {
        for goal in ["Abra o Safari", "pesquise cortinas de linho no Google"] {
            let ran = run_behind(quick_config(), goal, SimulatedMacController::new(), vec![], true).await;
            assert!(!ran.events.iter().any(|e| matches!(e, SessionEvent::WorkedBehind { .. } | SessionEvent::Perceived { behind: true, .. })), "{goal}");
        }
        // A question is answered in the bar, and the page stays behind.
        let ran = run_behind(quick_config(), "Qual a previsão do tempo para Santos amanhã?", SimulatedMacController::new(), vec![], true).await;
        assert!(ran.events.iter().any(|e| matches!(e, SessionEvent::WorkedBehind { .. })), "{:?}", ran.events);
    }

    #[tokio::test]
    async fn a_protected_app_is_closed_to_a_task_behind_whatever_is_in_front() {
        // The person is in Figma, and the task goes into the password app behind it.
        let open = AgentAction::OpenApp { app_name: "1Password".into() };
        let ran = run_behind(quick_config(), "organize meus itens", SimulatedMacController::new(), vec![open, click("Share", 1350.0, 70.0)], true).await;
        assert!(ran.end.contains("lista de bloqueio"), "{}", ran.end);
        assert!(!ran.sim.executed_actions().iter().any(|a| a.contains("Share")), "{:?}", ran.sim.executed_actions());
        assert_eq!(ran.sim.screenshots_taken(), 0);
    }

    #[tokio::test]
    async fn asks_for_the_screen_instead_of_taking_the_mouse() {
        let only_in_front = || {
            let sim = SimulatedMacController::new();
            sim.only_works_in_front();
            sim
        };
        let acts = || vec![click("Share", 1350.0, 70.0), click("Export PNG", 1300.0, 708.0)];
        let ran = run_behind(quick_config(), "exporte o desenho", only_in_front(), acts(), true).await;
        assert_eq!(asked_for_screen(&ran.events), 1, "once lent, it is not asked again");
        let did = ran.sim.executed_actions();
        assert!(did[0] == "Trazer para a frente" && did.len() == 3, "{did:?}");

        let ran = run_behind(quick_config(), "exporte o desenho", only_in_front(), acts(), false).await;
        assert_eq!(asked_for_screen(&ran.events), 1, "a no is for the whole task");
        assert!(ran.sim.executed_actions().is_empty());
        assert!(ran.script.saw.lock().unwrap().last().unwrap().iter().any(|h| h.contains("only takes it in front")));
    }

    #[tokio::test]
    async fn what_the_person_copied_is_not_replaced_unless_they_ask_to_copy() {
        let copy = AgentAction::PressHotkey { keys: vec!["cmd".into(), "c".into()] };
        let ran = run_behind(quick_config(), "passe o título para o documento", SimulatedMacController::new(), vec![copy.clone()], true).await;
        assert!(ran.sim.executed_actions().is_empty(), "{:?}", ran.sim.executed_actions());
        assert!(ran.script.saw.lock().unwrap()[1].iter().any(|h| h.contains("clipboard belongs to the person")));
        let ran = run_behind(quick_config(), "copie o título", SimulatedMacController::new(), vec![copy], true).await;
        assert_eq!(ran.sim.executed_actions().len(), 1);
    }

    #[tokio::test]
    async fn a_command_asked_by_an_agent_waits_for_the_person_with_its_name() {
        let dir = tempfile::tempdir().unwrap();
        let sim = Arc::new(SimulatedMacController::new());
        let command = AgentAction::RunShell { command: "rm -rf ~/Documents".into(), summary: "Organizar".into() };
        let approvals: ApprovalMap = Arc::new(Mutex::new(HashMap::new()));
        let audit = AuditLogger::new(dir.path().join("audit.jsonl"));
        let runtime = AgentRuntime::new(sim.clone(), planner(vec![command]), audit.clone(), KillSwitch::new(), approvals.clone())
            .asked_by(Some("Codex".into()));
        let config = crate::agents::rules_for_agents(quick_config(), crate::agents::wire::Mode::DoWithMe);
        let (mut from, mut asked) = (None, false);
        let _ = runtime
            .run_goal(config, "organize meus documentos".into(), |ev| match ev {
                SessionEvent::Started { requested_by, .. } => from = requested_by,
                SessionEvent::ApprovalNeeded { request } => {
                    asked = true;
                    let approvals = approvals.clone();
                    tokio::spawn(async move {
                        let _ = approvals.lock().await.remove(&request.request_id).unwrap().send(false);
                    });
                }
                _ => {}
            })
            .await;
        assert_eq!(from.as_deref(), Some("Codex"));
        assert!(asked);
        assert!(!sim.executed_actions().iter().any(|l| l.contains("rm -rf")), "{:?}", sim.executed_actions());
        let history = audit.list_recent(10);
        assert!(history.iter().any(|e| e.outcome == "rejected_by_user"));
        assert!(history.iter().all(|e| e.requested_by.as_deref() == Some("Codex")), "{history:?}");
    }

    /// Real case, Dec 31: a shortcut into System Settings stays closed, and the task goes on by clicking.
    #[tokio::test]
    async fn a_closed_address_does_not_end_the_task_and_is_never_opened() {
        let dir = tempfile::tempdir().unwrap();
        let sim = Arc::new(SimulatedMacController::new());
        let shortcut = AgentAction::OpenUrl { url: "x-apple.systempreferences:com.apple.SystemProfiler.AboutExtension".into(), app_name: None };
        let script = planner(vec![shortcut.clone(), AgentAction::OpenApp { app_name: "System Settings".into() }]);
        let audit = AuditLogger::new(dir.path().join("audit.jsonl"));
        let runtime = AgentRuntime::new(sim.clone(), script.clone(), audit.clone(), KillSwitch::new(), Arc::new(Mutex::new(HashMap::new())));
        runtime.run_goal(quick_config(), "Mostre os dados deste Mac nos Ajustes".into(), |_| {}).await.unwrap();
        let acted = sim.executed_actions();
        assert!(acted.len() == 1 && !acted[0].contains("x-apple"), "{acted:?}");
        assert!(script.saw.lock().unwrap()[1].iter().any(|h| h.contains("BLOCKED")));
        assert!(audit.list_recent(20).iter().any(|e| e.outcome == "blocked_safety"));

        // Asking for it again and again ends the task, still without opening it.
        let sim = Arc::new(SimulatedMacController::new());
        let runtime = AgentRuntime::new(sim.clone(), planner(vec![shortcut; 6]), audit, KillSwitch::new(), Arc::new(Mutex::new(HashMap::new())));
        let mut blocked = false;
        runtime.run_goal(quick_config(), "Mostre os dados deste Mac nos Ajustes".into(), |ev| blocked |= matches!(ev, SessionEvent::Blocked { .. })).await.unwrap();
        assert!(blocked && sim.executed_actions().is_empty());
    }

    #[tokio::test]
    async fn takes_no_picture_while_a_blocked_app_is_visible_behind() {
        let dir = tempfile::tempdir().unwrap();
        let sim = Arc::new(SimulatedMacController::new());
        sim.set_background_window("1Password", "Cofre");
        let runtime = AgentRuntime::new(
            sim.clone(),
            planner(vec![]),
            AuditLogger::new(dir.path().join("audit.jsonl")),
            KillSwitch::new(),
            Arc::new(Mutex::new(HashMap::new())),
        );
        let mut withheld = false;
        runtime
            .run_goal(AppConfig { mode: AgentMode::Guide, ..quick_config() }, "Oi".into(), |ev| {
                withheld |= matches!(ev, SessionEvent::Perceived { picture_withheld: true, .. });
            })
            .await
            .unwrap();
        assert!(withheld);
        assert_eq!(sim.screenshots_taken(), 0);
    }

    #[tokio::test]
    async fn does_not_start_a_task_without_seeing_the_screen() {
        let dir = tempfile::tempdir().unwrap();
        let sim = Arc::new(SimulatedMacController::with_screen_access(false));
        let runtime = AgentRuntime::new(
            sim.clone(),
            planner(vec![AgentAction::OpenApp { app_name: "Notes".into() }]),
            AuditLogger::new(dir.path().join("audit.jsonl")),
            KillSwitch::new(),
            Arc::new(Mutex::new(HashMap::new())),
        );
        let mut last = None;
        assert!(runtime.run_goal(quick_config(), "Oi".into(), |ev| last = Some(ev)).await.is_err());
        assert!(matches!(last, Some(SessionEvent::Error { message }) if message.contains("Gravação de Tela")));
        assert!(sim.executed_actions().is_empty());
    }

    #[tokio::test]
    async fn show_mode_never_runs_or_offers_a_command() {
        let dir = tempfile::tempdir().unwrap();
        let sim = Arc::new(SimulatedMacController::new());
        let runtime = AgentRuntime::new(
            sim.clone(),
            planner(vec![AgentAction::RunShell { command: "ls".into(), summary: "Listar".into() }]),
            AuditLogger::new(dir.path().join("audit.jsonl")),
            KillSwitch::new(),
            Arc::new(Mutex::new(HashMap::new())),
        );
        let mut cfg = quick_config();
        cfg.mode = AgentMode::Guide;
        let mut asked = false;
        let mut blocked = false;
        runtime
            .run_goal(cfg, "Oi".into(), |ev| {
                asked |= matches!(ev, SessionEvent::ApprovalNeeded { .. });
                blocked |= matches!(ev, SessionEvent::Blocked { .. });
            })
            .await
            .unwrap();
        assert!(blocked && !asked);
        assert!(sim.executed_actions().is_empty());
    }

    /// Behaves like the simulator, but every action fails or hangs.
    struct BrokenMac {
        sim: SimulatedMacController,
        hang: bool,
    }

    #[async_trait]
    impl PlatformController for BrokenMac {
        async fn check_permissions(&self) -> crate::models::PermissionStatus {
            self.sim.check_permissions().await
        }
        async fn open_permission_pane(&self, p: &str) -> Result<(), String> {
            self.sim.open_permission_pane(p).await
        }
        async fn capture_context(&self, s: bool, m: usize) -> Result<ScreenContext, String> {
            self.sim.capture_context(s, m).await
        }
        async fn execute_action(&self, _: &AgentAction) -> Result<String, String> {
            if self.hang {
                std::future::pending::<()>().await;
            }
            Err("Permissão de Acessibilidade pendente".into())
        }
    }

    #[tokio::test]
    async fn failed_action_ends_the_task_with_an_error_event() {
        let dir = tempfile::tempdir().unwrap();
        let audit = AuditLogger::new(dir.path().join("audit.jsonl"));
        let runtime = AgentRuntime::new(
            Arc::new(BrokenMac { sim: SimulatedMacController::new(), hang: false }),
            planner(vec![AgentAction::OpenApp { app_name: "Notes".into() }]),
            audit.clone(),
            KillSwitch::new(),
            Arc::new(Mutex::new(HashMap::new())),
        );
        let mut last = None;
        assert!(runtime.run_goal(quick_config(), "Oi".into(), |ev| last = Some(ev)).await.is_err());
        assert!(matches!(last, Some(SessionEvent::Error { message }) if message.contains("Acessibilidade")));
        assert_eq!(audit.list_recent(1)[0].outcome, "action_error");
    }

    #[tokio::test]
    async fn emergency_stop_interrupts_an_action_already_running() {
        let dir = tempfile::tempdir().unwrap();
        let kill = KillSwitch::new();
        let runtime = AgentRuntime::new(
            Arc::new(BrokenMac { sim: SimulatedMacController::new(), hang: true }),
            planner(vec![AgentAction::OpenApp { app_name: "Notes".into() }]),
            AuditLogger::new(dir.path().join("audit.jsonl")),
            kill.clone(),
            Arc::new(Mutex::new(HashMap::new())),
        );
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(60)).await;
            kill.trip();
        });
        let mut stopped = false;
        let run = runtime.run_goal(quick_config(), "Oi".into(), |ev| {
            stopped |= matches!(ev, SessionEvent::Stopped { .. });
        });
        tokio::time::timeout(Duration::from_secs(2), run).await.expect("não parou").unwrap();
        assert!(stopped);
    }

    #[tokio::test]
    async fn guide_mode_draws_overlay_without_clicking() {
        let dir = tempfile::tempdir().unwrap();
        let sim = Arc::new(SimulatedMacController::new());
        let planner = planner(vec![AgentAction::AnnotateOverlay {
            annotations: vec![OverlayAnnotation {
                id: "ann-1".into(),
                shape: AnnotationShape::Circle,
                x: 1210.0,
                y: 690.0,
                width: Some(184.0),
                height: Some(36.0),
                label: "Clique em Export PNG".into(),
                color: Some("#10b981".into()),
                step_number: Some(1),
            }],
            message: "Destaquei o botão Export PNG na sua tela.".into(),
        }]);

        let mut cfg = AppConfig::default();
        cfg.mode = AgentMode::Guide;
        cfg.safety.action_delay_ms = 0;

        let runtime = AgentRuntime::new(
            sim.clone(),
            planner,
            AuditLogger::new(dir.path().join("audit.jsonl")),
            KillSwitch::new(),
            Arc::new(Mutex::new(HashMap::new())),
        );

        let mut saw_overlay = false;
        runtime
            .run_goal(cfg, "Onde fica o botão Export?".into(), |ev| {
                if matches!(ev, SessionEvent::OverlayUpdated { .. }) {
                    saw_overlay = true;
                }
            })
            .await
            .unwrap();

        assert!(saw_overlay);
        assert!(sim.executed_actions().is_empty());
    }

    #[tokio::test]
    async fn pauses_and_executes_when_user_approves_shell_command() {
        let dir = tempfile::tempdir().unwrap();
        let sim = Arc::new(SimulatedMacController::new());
        let approvals: ApprovalMap = Arc::new(Mutex::new(HashMap::new()));

        let planner = Arc::new(script(vec![
            ModelPlan {
                say: "Vou listar a Mesa".into(),
                actions: vec![AgentAction::RunShell {
                    command: "ls ~/Desktop".into(),
                    summary: "Listar Desktop".into(),
                }],
                done: false,
                ..Default::default()
            },
            ModelPlan { say: "Listei os arquivos".into(), actions: vec![], done: true, ..Default::default() },
        ]));

        let mut cfg = AppConfig::default();
        cfg.mode = AgentMode::Copilot;
        cfg.safety.action_delay_ms = 0;

        let runtime = AgentRuntime::new(
            sim.clone(),
            planner,
            AuditLogger::new(dir.path().join("audit.jsonl")),
            KillSwitch::new(),
            approvals.clone(),
        );

        let approvals_bg = approvals.clone();
        let task = tokio::spawn(async move {
            runtime
                .run_goal(cfg, "Liste minha mesa".into(), move |ev| {
                    if let SessionEvent::ApprovalNeeded { request } = ev {
                        let map = approvals_bg.clone();
                        tokio::spawn(async move {
                            if let Some(tx) = map.lock().await.remove(&request.request_id) {
                                let _ = tx.send(true);
                            }
                        });
                    }
                })
                .await
        });

        let summary = task.await.unwrap().unwrap();
        assert_eq!(summary, "Listei os arquivos");
        assert_eq!(sim.executed_actions().len(), 1);
    }

    fn runtime(sim: Arc<SimulatedMacController>, planner: Arc<ScriptedPlanner>, dir: &std::path::Path) -> AgentRuntime {
        AgentRuntime::new(
            sim,
            planner,
            AuditLogger::new(dir.join("audit.jsonl")),
            KillSwitch::new(),
            Arc::new(Mutex::new(HashMap::new())),
        )
    }

    fn open(app: &str) -> AgentAction {
        AgentAction::OpenApp { app_name: app.into() }
    }

    #[tokio::test]
    async fn one_answer_can_do_everything_and_finish() {
        let dir = tempfile::tempdir().unwrap();
        let sim = Arc::new(SimulatedMacController::new());
        let planner = Arc::new(script(vec![ModelPlan {
            say: "Abri os dois.".into(),
            actions: vec![open("Notes"), open("Calendar")],
            done: true,
            ..Default::default()
        }]));
        let end = runtime(sim.clone(), planner.clone(), dir.path())
            .run_goal(quick_config(), "Prepare meu dia".into(), |_| {})
            .await
            .unwrap();
        assert_eq!(end, "Abri os dois.");
        assert_eq!(sim.executed_actions().len(), 2);
        assert_eq!(planner.idx.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn plain_requests_do_not_wait_for_the_model() {
        let dir = tempfile::tempdir().unwrap();
        let sim = Arc::new(SimulatedMacController::new());
        let planner = Arc::new(script(vec![]));
        runtime(sim.clone(), planner.clone(), dir.path())
            .run_goal(quick_config(), "Abra o Safari e pesquise a previsão do tempo".into(), |ev| {
                assert!(!matches!(ev, SessionEvent::ApprovalNeeded { .. }));
            })
            .await
            .unwrap();
        assert_eq!(planner.idx.load(Ordering::SeqCst), 0);
        assert!(sim.executed_actions()[0].contains("google.com/search"));
    }

    /// The first action brings a protected app to the front: the second one must not happen.
    #[tokio::test]
    async fn checks_the_blocklist_again_between_actions_of_the_same_answer() {
        let dir = tempfile::tempdir().unwrap();
        let sim = Arc::new(SimulatedMacController::new());
        let planner = Arc::new(script(vec![ModelPlan {
            say: "x".into(),
            actions: vec![open("1Password"), AgentAction::TypeText { text: "oi".into(), press_enter: false }],
            done: true,
            ..Default::default()
        }]));
        let mut blocked = false;
        runtime(sim.clone(), planner, dir.path())
            .run_goal(quick_config(), "x".into(), |ev| blocked |= matches!(ev, SessionEvent::Blocked { .. }))
            .await
            .unwrap();
        assert!(blocked);
        assert_eq!(sim.executed_actions().len(), 1);
    }

    #[tokio::test]
    async fn a_message_in_the_middle_changes_the_plan() {
        let dir = tempfile::tempdir().unwrap();
        let sim = Arc::new(SimulatedMacController::new());
        let mut plans = script(vec![]);
        plans.slow_answers = 1;
        let planner = Arc::new(plans);
        let steering = Steering::default();
        let late = steering.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(60)).await;
            late.say("no Chrome, não no Safari".into());
        });
        let runtime = runtime(sim, planner.clone(), dir.path()).in_conversation(vec![], steering);
        let run = runtime.run_goal(quick_config(), "Abra o site da loja".into(), |_| {});
        tokio::time::timeout(Duration::from_secs(2), run).await.expect("não mudou de plano").unwrap();
        let saw = planner.saw.lock().unwrap();
        assert!(saw[1][0].contains("no Chrome, não no Safari"));
    }

    #[tokio::test]
    async fn writing_during_an_approval_does_not_approve_it() {
        let dir = tempfile::tempdir().unwrap();
        let sim = Arc::new(SimulatedMacController::new());
        let planner = planner(vec![AgentAction::RunShell { command: "rm x".into(), summary: "Listar".into() }]);
        let steering = Steering::default();
        let answer = steering.clone();
        let runtime = runtime(sim.clone(), planner, dir.path()).in_conversation(vec![], steering);
        let run = runtime.run_goal(quick_config(), "limpe".into(), move |ev| {
            if let SessionEvent::ApprovalNeeded { request } = ev {
                assert!(request.irreversible);
                answer.say("não, só me mostre".into());
            }
        });
        tokio::time::timeout(Duration::from_secs(2), run).await.unwrap().unwrap();
        assert!(sim.executed_actions().is_empty());
    }

    /// Takes a while to answer, and meanwhile the person opens another app.
    struct PersonSwitchesApp {
        sim: Arc<SimulatedMacController>,
        calls: AtomicUsize,
        saw: std::sync::Mutex<Vec<String>>,
    }

    #[async_trait]
    impl ModelPlanner for PersonSwitchesApp {
        async fn plan_next_action(
            &self,
            _config: &AppConfig,
            request: PlanRequest<'_>,
            _on_say: tokio::sync::mpsc::UnboundedSender<String>,
        ) -> Result<(ModelPlan, String), String> {
            self.saw.lock().unwrap().extend(request.history.iter().cloned());
            if self.calls.fetch_add(1, Ordering::SeqCst) > 0 {
                return Ok((ModelPlan { say: "Fim".into(), actions: vec![], done: true, ..Default::default() }, "Mock".into()));
            }
            tokio::time::sleep(Duration::from_millis(LONG_THOUGHT_MS + 60)).await;
            self.sim.set_active_window("WhatsApp", "Conversas");
            let typing = AgentAction::TypeText { text: "nota".into(), press_enter: false };
            Ok((ModelPlan { say: "Escrevendo".into(), actions: vec![typing], done: true, ..Default::default() }, "Mock".into()))
        }
    }

    #[tokio::test]
    async fn does_not_type_into_an_app_opened_while_it_was_thinking() {
        let dir = tempfile::tempdir().unwrap();
        let sim = Arc::new(SimulatedMacController::new());
        let planner = Arc::new(PersonSwitchesApp {
            sim: sim.clone(),
            calls: AtomicUsize::new(0),
            saw: Default::default(),
        });
        let runtime = AgentRuntime::new(
            sim.clone(),
            planner.clone(),
            AuditLogger::new(dir.path().join("audit.jsonl")),
            KillSwitch::new(),
            Arc::new(Mutex::new(HashMap::new())),
        );
        runtime.run_goal(quick_config(), "Escreva uma nota".into(), |_| {}).await.unwrap();
        assert!(sim.executed_actions().is_empty());
        assert!(planner.saw.lock().unwrap().iter().any(|h| h.contains("WhatsApp")));
    }

    #[tokio::test]
    async fn waits_while_the_person_is_writing_a_correction() {
        let dir = tempfile::tempdir().unwrap();
        let sim = Arc::new(SimulatedMacController::new());
        let planner = planner(vec![AgentAction::TypeText { text: "João".into(), press_enter: false }]);
        let steering = Steering::default();
        let runtime = AgentRuntime::new(
            sim.clone(),
            planner.clone(),
            AuditLogger::new(dir.path().join("audit.jsonl")),
            KillSwitch::new(),
            Arc::new(Mutex::new(HashMap::new())),
        )
        .in_conversation(vec![], steering.clone());
        steering.set_composing(true);
        let task = tokio::spawn(async move {
            runtime.run_goal(quick_config(), "Escreva João".into(), |_| {}).await
        });
        tokio::time::sleep(Duration::from_millis(80)).await;
        assert!(sim.executed_actions().is_empty());
        steering.say("Troque por Maria".into());
        task.await.unwrap().unwrap();
        assert!(sim.executed_actions().is_empty());
        assert!(planner.saw.lock().unwrap()[1].iter().any(|h| h.contains("Troque por Maria")));
    }

    #[tokio::test]
    async fn half_written_words_do_not_throw_the_answer_away() {
        let steering = Steering::default();
        let listener = steering.clone();
        let heard = tokio::spawn(async move { listener.arrived().await });
        tokio::time::sleep(Duration::from_millis(20)).await;
        steering.set_composing(true);
        steering.set_composing(false);
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert!(!heard.is_finished());
        steering.say("Agora sim".into());
        heard.await.unwrap();
    }

    /// Opens a page, then answers with what it sees. Records what each question carried.
    struct Reader {
        answers: Vec<ModelPlan>,
        seen: Mutex<Vec<String>>,
    }

    #[async_trait]
    impl ModelPlanner for Reader {
        async fn plan_next_action(
            &self,
            _config: &AppConfig,
            request: PlanRequest<'_>,
            _on_say: tokio::sync::mpsc::UnboundedSender<String>,
        ) -> Result<(ModelPlan, String), String> {
            let mut seen = self.seen.lock().await;
            seen.push(request.context.page.as_ref().map(|p| p.text.clone()).unwrap_or_default());
            Ok((self.answers[seen.len() - 1].clone(), "Mock".into()))
        }
    }

    fn page(text: &str, loading: bool) -> crate::models::WebPage {
        crate::models::WebPage { text: text.into(), loading, cut: false }
    }

    async fn read_with(sim: Arc<SimulatedMacController>, answers: Vec<ModelPlan>) -> (Vec<String>, String) {
        let dir = tempfile::tempdir().unwrap();
        let reader = Arc::new(Reader { answers, seen: Default::default() });
        let runtime = AgentRuntime::new(
            sim,
            reader.clone(),
            AuditLogger::new(dir.path().join("audit.jsonl")),
            KillSwitch::new(),
            Default::default(),
        );
        let result = runtime.run_goal(AppConfig::default(), "Qual a previsão?".into(), |_| {}).await.unwrap();
        let seen = reader.seen.lock().await.clone();
        (seen, result)
    }

    #[tokio::test]
    async fn waits_for_the_new_page_before_asking_again() {
        let sim = Arc::new(SimulatedMacController::new());
        sim.set_active_window("Safari", "tempo - Pesquisa Google");
        let forecast = format!("Guarulhos seg. 29° {}", "tempestades esparsas ".repeat(12));
        let old = || page("notícias de ontem", false);
        sim.set_pages([old(), old(), old(), page("", true), page("Guarulhos", true), page(&forecast, false)]);
        let open = AgentAction::OpenUrl { url: "https://www.google.com/search?q=tempo".into(), app_name: Some("Safari".into()) };
        let (seen, result) = read_with(
            sim.clone(),
            vec![
                ModelPlan { say: "Vou ver".into(), actions: vec![open], ..Default::default() },
                ModelPlan { say: "29°, com tempestades".into(), done: true, ..Default::default() },
            ],
        )
        .await;
        assert_eq!(seen, ["notícias de ontem".to_string(), forecast]);
        assert_eq!(result, "29°, com tempestades");
        // The text and the picture go in the same question.
        assert_eq!(sim.screenshots_taken(), 1);
    }

    /// Real case, Dec 31: System Settings was in front before its window, and the AI was asked about nothing.
    #[tokio::test]
    async fn waits_for_the_window_of_an_app_that_just_opened() {
        let sim = Arc::new(SimulatedMacController::new());
        sim.empty_after_opening.store(6, Ordering::SeqCst);
        let dir = tempfile::tempdir().unwrap();
        let planner = Arc::new(Raw {
            texts: vec![
                r#"{"say":"Vou abrir.","actions":[{"type":"open_app","app_name":"System Settings"}]}"#,
                r#"{"say":"Pronto.","actions":[],"done":true}"#,
            ],
            told: Default::default(),
        });
        let audit = AuditLogger::new(dir.path().join("audit.jsonl"));
        let runtime = AgentRuntime::new(sim, planner.clone(), audit, KillSwitch::new(), Default::default());
        runtime.run_goal(AppConfig::default(), "Veja o que há nos ajustes".into(), |_| {}).await.unwrap();
        let told = planner.told.lock().await;
        assert_eq!(told.len(), 2);
        assert!(!told[1].1, "asked about an empty window");
    }

    #[tokio::test]
    async fn a_page_that_never_stops_loading_is_read_when_its_text_is_there() {
        let sim = Arc::new(SimulatedMacController::new());
        sim.set_active_window("Safari", "tempo - Pesquisa Google");
        let forecast = "Guarulhos seg. 29° tempestades ".repeat(60);
        let loading = || page(&forecast, true);
        sim.set_pages([page("antes", false), page("antes", false), loading(), loading()]);
        let open = AgentAction::OpenUrl { url: "https://www.google.com/search?q=tempo".into(), app_name: Some("Safari".into()) };
        let start = Instant::now();
        let (seen, _) = read_with(
            sim,
            vec![
                ModelPlan { say: "Vou ver".into(), actions: vec![open], ..Default::default() },
                ModelPlan { say: "29°".into(), done: true, ..Default::default() },
            ],
        )
        .await;
        assert_eq!(seen[1], forecast);
        assert!(start.elapsed() < Duration::from_secs(4), "{:?}", start.elapsed());
    }

    /// A results page that goes on writing: its answer was at the top from the start.
    #[tokio::test]
    async fn a_page_that_keeps_growing_does_not_hold_the_answer() {
        let sim = Arc::new(SimulatedMacController::new());
        sim.set_active_window("Safari", "tempo - Pesquisa Google");
        let forecast = "Guarulhos seg. 29° tempestades ".repeat(60);
        let growing = (0..400).map(|i| page(&format!("{forecast}{}", "mais ".repeat(i)), false));
        sim.set_pages([page("antes", false), page("antes", false)].into_iter().chain(growing));
        let open = AgentAction::OpenUrl { url: "https://tempo.exemplo/guarulhos".into(), app_name: Some("Safari".into()) };
        let start = Instant::now();
        let (seen, _) = read_with(
            sim,
            vec![
                ModelPlan { say: "Vou ver".into(), actions: vec![open], ..Default::default() },
                ModelPlan { say: "29°".into(), done: true, ..Default::default() },
            ],
        )
        .await;
        assert!(seen[1].starts_with(&forecast));
        assert!(start.elapsed() < Duration::from_millis(2500), "{:?}", start.elapsed());
    }

    /// Real case, Dec 31: Chrome with many tabs answers slowly. Each look ends for lack of time with a
    /// different amount of text, never the whole page, and the wait used to take all of its 8 s.
    #[tokio::test]
    async fn a_browser_that_answers_slowly_does_not_hold_the_answer() {
        let sim = Arc::new(SimulatedMacController::new());
        sim.set_active_window("Google Chrome", "tempo - Pesquisa Google - Google Chrome: Perfil");
        let forecast = "Campinas sáb. 29° tempestades\n".repeat(25);
        let slow = (0..400).map(|i| crate::models::WebPage { text: format!("{forecast}{}", "x".repeat(i % 7 * 40)), loading: true, cut: true });
        sim.set_pages([page("antes", false), page("antes", false)].into_iter().chain(slow));
        let open = AgentAction::OpenUrl { url: "https://tempo.exemplo/campinas".into(), app_name: Some("Google Chrome".into()) };
        let start = Instant::now();
        let (seen, answer) = read_with(
            sim.clone(),
            vec![
                ModelPlan { say: "Vou ver".into(), actions: vec![open], ..Default::default() },
                ModelPlan { say: "29°, com tempestades".into(), done: true, ..Default::default() },
            ],
        )
        .await;
        assert!(seen[1].starts_with(&forecast));
        assert_eq!((answer.as_str(), sim.screenshots_taken()), ("29°, com tempestades", 1));
        assert!(start.elapsed() < Duration::from_millis(3200), "{:?}", start.elapsed());
    }

    #[tokio::test]
    async fn looks_at_the_picture_before_giving_up() {
        let sim = Arc::new(SimulatedMacController::new());
        let give_up = || ModelPlan { say: "Não encontrei".into(), done: true, unsure: true, ..Default::default() };
        let (seen, result) = read_with(
            sim.clone(),
            vec![give_up(), ModelPlan { say: "29°".into(), done: true, ..Default::default() }],
        )
        .await;
        assert_eq!((seen.len(), result.as_str()), (2, "29°"));
        assert_eq!(sim.screenshots_taken(), 1);

        // Only once: the second time it is the answer.
        let (seen, result) = read_with(sim, vec![give_up(), give_up()]).await;
        assert_eq!((seen.len(), result.as_str()), (2, "Não encontrei"));
    }

    /// Answers with the exact text a model would send, and records what it was told each time.
    struct Raw {
        texts: Vec<&'static str>,
        told: Mutex<Vec<(String, bool)>>,
    }

    #[async_trait]
    impl ModelPlanner for Raw {
        async fn plan_next_action(
            &self,
            _config: &AppConfig,
            request: PlanRequest<'_>,
            _on_say: tokio::sync::mpsc::UnboundedSender<String>,
        ) -> Result<(ModelPlan, String), String> {
            let mut told = self.told.lock().await;
            told.push((request.history.join("\n"), request.context.elements.is_empty()));
            let text = self.texts.get(told.len() - 1).expect("perguntou mais vezes do que devia");
            crate::providers::prompt::parse_model_plan(text).map(|plan| (plan, "Mock".into()))
        }
    }

    struct Ran {
        end: Result<String, String>,
        told: Vec<(String, bool)>,
        answer: Option<crate::models::Answer>,
        said: Vec<String>,
        did: Vec<String>,
    }

    /// The page of the real test: a forecast that is there in text.
    const FORECAST: &str = "Visão geral criada por IA\nNo domingo, 3 de janeiro, Campinas terá 19° a 31°, com 70% de chance de chuva\nseg. 30° 19°\nGoogle Clima";

    async fn run_raw(goal: &str, texts: &[&'static str]) -> Ran {
        let dir = tempfile::tempdir().unwrap();
        let sim = Arc::new(SimulatedMacController::new());
        sim.set_active_window("Claude Duet", "Claude Duet");
        let text = format!("{FORECAST}{}", "\noutros resultados".repeat(12));
        sim.set_pages([page(&text, false)]);
        let planner = Arc::new(Raw { texts: texts.to_vec(), told: Default::default() });
        let runtime = AgentRuntime::new(
            sim.clone(),
            planner.clone(),
            AuditLogger::new(dir.path().join("audit.jsonl")),
            KillSwitch::new(),
            Default::default(),
        );
        let (mut answer, mut said) = (None, Vec::new());
        let end = runtime
            .run_goal(quick_config(), goal.into(), |ev| match ev {
                SessionEvent::Completed { answer: found, .. } => answer = found,
                SessionEvent::Saying { text, .. } => said.push(text),
                _ => {}
            })
            .await;
        let told = planner.told.lock().await.clone();
        Ran { end, told, answer, said, did: sim.executed_actions() }
    }

    const GOOD: &str = r#"{"say":"No domingo deve chover em Campinas.","actions":[],"done":true,"answer":{"headline":"19 a 31 °C","detail":"Campinas, domingo 3/1 · 70% de chance de chuva","source":"Google Clima"}}"#;
    const CLAIM: &str = r#"{"say":"Abri a busca da previsão para Guarulhos na segunda-feira.","actions":[],"done":true}"#;

    /// Real case, Dec 31: 8 seconds looking at the chat app, then "Abri a busca" with nothing opened.
    #[tokio::test]
    async fn never_says_it_did_something_that_did_not_happen() {
        let goal = "Quero saber da previsão para Guarulhos na segunda";
        let open = r#"{"say":"Vou abrir a busca.","actions":[{"type":"open_url","url":"https://www.google.com/search?q=tempo"}]}"#;
        let ran = run_raw(goal, &[CLAIM, open, GOOD]).await;
        assert_eq!(ran.did.len(), 1);
        assert!(ran.told[1].0.contains("NOTHING was done yet"));
        assert_eq!(ran.said[0], "", "a frase falsa saiu da tela");
        assert!(ran.end.unwrap().contains("Campinas"));

        // It insists: the person gets the truth.
        let ran = run_raw(goal, &[CLAIM, CLAIM]).await;
        assert!(ran.did.is_empty());
        assert_eq!(ran.end.unwrap(), NOT_DONE);
        assert!(!ran.said.iter().any(|s| s.starts_with("Abri")));
    }

    /// Real case, Dec 31: the search was open with the answer on it, and the task stopped with an error.
    #[tokio::test]
    async fn an_answer_out_of_the_format_gets_another_try() {
        let goal = "Qual a previsão do tempo pra Campinas no domingo";
        let ran = run_raw(goal, &["Li a página: {resposta", GOOD]).await;
        assert!(ran.told[1].0.contains("could not be read"));
        let answer = ran.answer.unwrap();
        assert_eq!((answer.headline.as_str(), answer.source.as_str()), ("19 a 31 °C", "Google Clima"));
        // The search opened by itself, with the full date, before any question to the AI.
        assert!(ran.did.len() == 1 && ran.did[0].contains("domingo+"), "{:?}", ran.did);
        assert!(ran.told[0].0.contains("google.com"));

        // Twice in plain words: the words are the answer.
        let words = "No domingo faz de 19 a 31 °C em Campinas, com 70% de chance de chuva.";
        assert_eq!(run_raw(goal, &[words, words]).await.end.unwrap(), words);
        // Twice something that cannot be read: an error, and not a third try.
        assert!(run_raw(goal, &["{\"x\":", "{\"x\":"]).await.end.unwrap_err().contains("Não entendi a resposta"));
    }

    #[tokio::test]
    async fn a_question_ends_with_the_answer_and_not_with_the_search() {
        let goal = "Quanto custa a passagem de ônibus em Campinas?";
        let search = r#"{"say":"Pesquisei a passagem.","actions":[{"type":"open_url","url":"https://www.google.com/search?q=x"}],"done":true}"#;
        let lazy = r#"{"say":"Pronto, abri a busca.","actions":[],"done":true}"#;
        let ran = run_raw(goal, &[search, lazy, GOOD]).await;
        assert!(ran.told[2].0.contains("give the answer itself"));
        assert!(ran.end.unwrap().starts_with("No domingo"));
        assert_eq!(ran.did.len(), 1);
        // The chat app in front was not read: the question is not about it.
        assert!(!ran.told[1].1);
    }

    #[tokio::test]
    async fn numbers_that_are_not_on_the_page_are_not_highlighted() {
        let wrong = r#"{"say":"Faz calor.","actions":[],"done":true,"answer":{"headline":"25 a 40 °C","source":"Google Clima"}}"#;
        assert_eq!(run_raw("Qual a previsão do tempo pra Campinas no domingo", &[wrong]).await.answer, None);
    }

    #[tokio::test]
    async fn asking_for_the_same_picture_again_does_not_go_on_forever() {
        let look = r#"{"say":"Vou olhar.","actions":[{"type":"look"}]}"#;
        let ran = run_raw("Qual a previsão do tempo pra Campinas no domingo", &[look, GOOD]).await;
        assert!(ran.told[1].0.contains("already with you"));
        assert!(ran.end.is_ok());
        let ran = run_raw("Qual a previsão do tempo pra Campinas no domingo", &[look, look]).await;
        assert!(ran.end.unwrap_err().contains("mais de uma vez"));
    }

    fn click(label: &str, x: f64, y: f64) -> AgentAction {
        AgentAction::Click { x, y, button: "left".into(), clicks: 1, target_label: Some(label.into()) }
    }

    async fn run_plans(sim: Arc<SimulatedMacController>, goal: &str, plans: Vec<ModelPlan>) -> (Result<String, String>, Vec<Vec<String>>, Vec<SessionEvent>) {
        let dir = tempfile::tempdir().unwrap();
        let planner = Arc::new(script(plans));
        let approvals: ApprovalMap = Default::default();
        let runtime = AgentRuntime::new(
            sim,
            planner.clone(),
            AuditLogger::new(dir.path().join("audit.jsonl")),
            KillSwitch::new(),
            approvals.clone(),
        );
        let mut events = Vec::new();
        let end = runtime
            .run_goal(AppConfig::default(), goal.into(), |ev| {
                if let SessionEvent::ApprovalNeeded { request } = &ev {
                    let (map, id) = (approvals.clone(), request.request_id.clone());
                    tokio::spawn(async move {
                        if let Some(yes) = map.lock().await.remove(&id) {
                            let _ = yes.send(true);
                        }
                    });
                }
                events.push(ev);
            })
            .await;
        let saw = planner.saw.lock().unwrap().clone();
        (end, saw, events)
    }

    /// Real case, Dec 31: the person approved "Apagar", the click changed nothing, and it was marked as done.
    #[tokio::test]
    async fn a_click_that_changes_nothing_is_not_done() {
        let sim = Arc::new(SimulatedMacController::new());
        sim.ignores_clicks.store(true, Ordering::SeqCst);
        let try_it = || ModelPlan { say: "Fechei sem salvar.".into(), actions: vec![click("Export PNG", 1302.0, 708.0)], done: true, ..Default::default() };
        let give_up = ModelPlan { say: "Não consegui clicar em Apagar.".into(), done: true, unsure: true, ..Default::default() };
        let (end, saw, events) = run_plans(sim.clone(), "Feche sem salvar", vec![try_it(), give_up]).await;
        assert!(saw[1].iter().any(|h| h.contains("NO EFFECT")), "{saw:?}");
        assert_eq!(end.unwrap(), "Não consegui clicar em Apagar.");
        assert!(events.iter().any(|e| matches!(e, SessionEvent::Failed { message, .. } if message.contains("nada mudou"))));
        assert!(!events.iter().any(|e| matches!(e, SessionEvent::Executed { .. })));
        assert_eq!(sim.screenshots_taken(), 1, "olha a imagem antes de decidir");

        // It keeps insisting: it stops and says that it could not.
        let (end, ..) = run_plans(sim, "Feche sem salvar", vec![try_it(), try_it(), try_it(), try_it()]).await;
        assert!(end.unwrap_err().contains("Nada mudou na tela"));
    }

    /// Real case, Dec 31: "Fechei o documento de teste sem salvar." with the approval still open.
    #[tokio::test]
    async fn the_result_is_told_only_after_it_happened() {
        let sim = Arc::new(SimulatedMacController::new());
        let plan = ModelPlan {
            say: "Criei a pasta Teste na Mesa.".into(),
            actions: vec![AgentAction::RunShell { command: "mkdir ~/Desktop/Teste".into(), summary: "Criar a pasta".into() }],
            done: true,
            ..Default::default()
        };
        let (end, _, events) = run_plans(sim.clone(), "Crie a pasta Teste na Mesa", vec![plan.clone()]).await;
        let at = |wanted: &dyn Fn(&SessionEvent) -> bool| events.iter().position(wanted).unwrap();
        let asked = at(&|e| matches!(e, SessionEvent::ApprovalNeeded { .. }));
        let before: Vec<&str> = events[..asked].iter().filter_map(|e| match e {
            SessionEvent::Saying { text, .. } => Some(text.as_str()),
            _ => None,
        }).collect();
        assert_eq!(before, ["Vou rodar um comando."]);
        assert!(at(&|e| matches!(e, SessionEvent::Executed { .. })) < at(&|e| matches!(e, SessionEvent::Completed { .. })));
        assert_eq!(end.unwrap(), "Criei a pasta Teste na Mesa.");

        // The sentence for the end comes in its own field.
        let plan = ModelPlan { say: "Vou criar a pasta.".into(), result: "A pasta está na Mesa.".into(), ..plan };
        let (end, ..) = run_plans(sim, "Crie a pasta Teste na Mesa", vec![plan]).await;
        assert_eq!(end.unwrap(), "A pasta está na Mesa.");
    }

    /// Real case, Dec 31: 7 to 9 seconds only to understand "E em Guarulhos na segunda-feira?".
    #[tokio::test]
    async fn a_follow_up_opens_its_search_before_any_question_to_the_ai() {
        let dir = tempfile::tempdir().unwrap();
        let sim = Arc::new(SimulatedMacController::new());
        sim.set_active_window("Claude Duet", "Claude Duet");
        sim.set_pages([page(&format!("{FORECAST}{}", "\noutros resultados".repeat(12)), false)]);
        let planner = Arc::new(Raw { texts: vec![GOOD], told: Default::default() });
        let runtime = AgentRuntime::new(sim.clone(), planner.clone(), AuditLogger::new(dir.path().join("a.jsonl")), KillSwitch::new(), Default::default())
            .in_conversation(
                vec![
                    Turn { from_user: true, text: "Qual a previsão do tempo pra Campinas no domingo".into() },
                    Turn { from_user: false, text: "21 a 31 °C".into() },
                ],
                Steering::default(),
            );
        runtime.run_goal(quick_config(), "E em Guarulhos na segunda-feira?".into(), |_| {}).await.unwrap();
        assert!(sim.executed_actions()[0].contains("Guarulhos+segunda"), "{:?}", sim.executed_actions());
        let told = planner.told.lock().await;
        assert_eq!(told.len(), 1);
        assert!(told[0].0.contains("previsão do tempo em Guarulhos segunda"));
    }

    /// Real case, Jan 1: after "Na verdade, é em Guarulhos" it took 7.9 s to open the new search.
    #[tokio::test]
    async fn a_corrected_city_opens_its_search_before_any_question_to_the_ai() {
        let dir = tempfile::tempdir().unwrap();
        let sim = Arc::new(SimulatedMacController::new());
        sim.set_active_window("Claude Duet", "Claude Duet");
        sim.set_pages([page(&format!("{FORECAST}{}", "\noutros resultados".repeat(12)), false)]);
        let planner = Arc::new(Raw { texts: vec![GOOD], told: Default::default() });
        let steering = Steering::default();
        let late = steering.clone();
        let runtime = AgentRuntime::new(sim.clone(), planner.clone(), AuditLogger::new(dir.path().join("a.jsonl")), KillSwitch::new(), Default::default())
            .in_conversation(vec![], steering);
        let mut corrected = false;
        runtime
            .run_goal(quick_config(), "Qual a previsão do tempo pra Campinas na segunda-feira?".into(), move |ev| {
                if matches!(ev, SessionEvent::Executed { .. }) && !std::mem::replace(&mut corrected, true) {
                    late.say("Na verdade, é em Guarulhos".into());
                }
            })
            .await
            .unwrap();
        let ran = sim.executed_actions();
        assert!(ran.len() == 2 && ran[0].contains("Campinas") && ran[1].contains("Guarulhos+segunda"), "{ran:?}");
        let told = planner.told.lock().await;
        assert_eq!(told.len(), 1, "the AI was asked about the correction");
        assert!(told[0].0.contains("previsão do tempo em Guarulhos segunda"));
    }

    #[test]
    fn names_only_an_app_that_can_be_seen() {
        let window = |app: &str| crate::models::VisibleWindow { app: app.into(), title: String::new() };
        let context = |windows| ScreenContext { active_app: "Claude Duet".into(), visible_windows: windows, ..Default::default() };
        // Real case, Dec 31: it had the keyboard, and Chrome was the window in sight.
        assert_eq!(name_on_screen(&context(vec![window("Google Chrome"), window("Claude Duet")])), "?");
        assert_eq!(name_on_screen(&context(vec![window("Claude Duet"), window("Google Chrome")])), "Claude Duet");
    }

    #[tokio::test]
    async fn a_click_that_works_counts() {
        let sim = Arc::new(SimulatedMacController::new());
        let plan = ModelPlan { say: "Vou exportar".into(), actions: vec![click("Export PNG", 1302.0, 708.0)], done: true, ..Default::default() };
        let (end, saw, _) = run_plans(sim, "Exporte", vec![plan]).await;
        assert_eq!((end.unwrap().as_str(), saw.len()), ("Pronto, cliquei em “Export PNG”.", 1));
    }

    /// Real case, Dec 31: 11,6 s for a sum, 13,5 s for a new text and 17,2 s to close without saving,
    /// nearly all of it waiting for the AI.
    #[tokio::test]
    async fn everyday_tasks_run_without_the_ai() {
        let sim = Arc::new(SimulatedMacController::new());
        let (end, saw, _) = run_plans(sim.clone(), "Abra a Calculadora e calcule 128x47", vec![]).await;
        assert_eq!((end.unwrap().as_str(), saw.len()), ("A Calculadora mostra 6.016.", 0));

        let write = "Abra o Editor de Texto e escreva num documento novo: Teste do OpenDive. Não salve.";
        let (end, saw, _) = run_plans(sim.clone(), write, vec![]).await;
        assert!(end.unwrap().starts_with("Escrevi num documento novo"));
        assert_eq!(saw.len(), 0);

        // Another document is in front: nothing is closed, and the AI looks.
        let give_up = ModelPlan { say: "Não achei esse documento.".into(), done: true, unsure: true, ..Default::default() };
        let (_, saw, events) = run_plans(sim.clone(), "Feche o documento contrato do Editor de Texto sem salvar", vec![give_up.clone(), give_up]).await;
        assert!(!saw.is_empty() && !events.iter().any(|e| matches!(e, SessionEvent::ApprovalNeeded { .. })));

        let (end, saw, events) = run_plans(sim.clone(), "Feche o documento Sem Título do Editor de Texto sem salvar", vec![]).await;
        assert_eq!((end.unwrap().as_str(), saw.len()), ("Fechei “Sem Título” sem salvar.", 0));
        let asked: Vec<_> = events.iter().filter_map(|e| match e {
            SessionEvent::ApprovalNeeded { request } => Some(request),
            _ => None,
        }).collect();
        // The card says which document, in the words of the screen, and that there is no way back.
        assert_eq!(asked.len(), 1);
        assert_eq!((asked[0].app.as_str(), asked[0].object.as_deref()), ("TextEdit", Some("Sem Título")));
        assert_eq!(asked[0].asked_on_screen.as_deref(), Some("Deseja manter o novo documento “Sem Título”?"));
        assert!(asked[0].irreversible);
    }

    /// Seen on a GitHub Mac, Jan 1: the press was accepted, and the panel stayed.
    #[tokio::test]
    async fn a_press_that_macos_loses_is_repeated_once_under_the_same_yes() {
        let give_up = ModelPlan { say: "Não consegui fechar.".into(), done: true, unsure: true, ..Default::default() };
        for (lost, says) in [(1, "Fechei “Sem Título” sem salvar."), (5, "Não consegui fechar.")] {
            let sim = Arc::new(SimulatedMacController::new());
            run_plans(sim.clone(), "Abra o Editor de Texto e escreva: Oi mundo", vec![]).await.0.unwrap();
            sim.loses_presses.store(lost, Ordering::SeqCst);
            let (end, _, events) = run_plans(sim.clone(), "Feche o documento do Editor de Texto sem salvar", vec![give_up.clone(), give_up.clone()]).await;
            assert_eq!(end.unwrap(), says);
            assert_eq!(events.iter().filter(|e| matches!(e, SessionEvent::ApprovalNeeded { .. })).count(), 1);
            assert_eq!(sim.executed_actions().iter().filter(|a| a.contains("Apagar")).count(), 2);
        }
    }

    #[tokio::test]
    async fn a_quick_task_that_does_not_show_its_result_goes_to_the_ai() {
        let sim = Arc::new(SimulatedMacController::new());
        run_plans(sim.clone(), "Abra o Editor de Texto e escreva: Oi mundo", vec![]).await.0.unwrap();
        sim.ignores_clicks.store(true, Ordering::SeqCst);
        let give_up = ModelPlan { say: "Não consegui fechar.".into(), done: true, unsure: true, ..Default::default() };
        let (end, saw, _) = run_plans(sim, "Feche o documento do Editor de Texto sem salvar", vec![give_up.clone(), give_up]).await;
        assert_eq!(end.unwrap(), "Não consegui fechar.");
        assert!(!saw.is_empty());
    }

    /// Runs with something that happens while the card waits for the yes.
    async fn run_with_a_yes(sim: Arc<SimulatedMacController>, meanwhile: impl Fn(&SimulatedMacController, &Steering) + Send + 'static) -> (Vec<Vec<String>>, Vec<String>) {
        let dir = tempfile::tempdir().unwrap();
        let planner = Arc::new(script(vec![ModelPlan {
            say: "Vou apagar.".into(),
            actions: vec![AgentAction::Click { x: 440.0, y: 414.0, button: "left".into(), clicks: 1, target_label: Some("Apagar".into()) }],
            done: true,
            ..Default::default()
        }]));
        let approvals: ApprovalMap = Default::default();
        let steering = Steering::default();
        let runtime = AgentRuntime::new(sim.clone(), planner.clone(), AuditLogger::new(dir.path().join("a.jsonl")), KillSwitch::new(), approvals.clone())
            .in_conversation(vec![], steering.clone());
        let before = sim.executed_actions().len();
        let screen = sim.clone();
        runtime
            .run_goal(quick_config(), "Apague".into(), move |ev| {
                if let SessionEvent::ApprovalNeeded { request } = ev {
                    meanwhile(&screen, &steering);
                    let map = approvals.clone();
                    tokio::spawn(async move {
                        if let Some(yes) = map.lock().await.remove(&request.request_id) {
                            let _ = yes.send(true);
                        }
                    });
                }
            })
            .await
            .unwrap();
        let saw = planner.saw.lock().unwrap().clone();
        (saw, sim.executed_actions().split_off(before))
    }

    async fn unsaved_document() -> Arc<SimulatedMacController> {
        let sim = Arc::new(SimulatedMacController::new());
        for action in [
            AgentAction::OpenApp { app_name: "TextEdit".into() },
            AgentAction::PressHotkey { keys: vec!["cmd".into(), "n".into()] },
            AgentAction::TypeText { text: "Oi".into(), press_enter: false },
            AgentAction::PressHotkey { keys: vec!["cmd".into(), "w".into()] },
        ] {
            sim.execute_action(&action).await.unwrap();
        }
        sim
    }

    #[tokio::test]
    async fn a_yes_counts_only_for_the_document_that_was_asked_about() {
        let (_, ran) = run_with_a_yes(unsaved_document().await, |_, _| {}).await;
        assert_eq!(ran.len(), 1);
        let (saw, ran) = run_with_a_yes(unsaved_document().await, |sim, _| sim.set_active_window("TextEdit", "Contrato")).await;
        assert!(ran.is_empty(), "{ran:?}");
        assert!(saw[1].iter().any(|h| h.contains("another document")), "{saw:?}");
    }

    /// Real case, Dec 31, 18:31: pressing the yes brought OpenDive to the front, Stage Manager put the
    /// document away, and nothing was clicked.
    #[tokio::test]
    async fn a_yes_that_brought_another_app_to_the_front_still_counts() {
        let (_, ran) = run_with_a_yes(unsaved_document().await, |sim, _| sim.set_active_window("Notes", "Compras")).await;
        assert_eq!(ran.len(), 2, "{ran:?}");
        assert!(ran[0].contains("TextEdit") && ran[1].contains("Apagar"), "{ran:?}");
    }

    /// Real case, Dec 31: the card for ⌘⌫ on the same panel did not say that there is no way back.
    #[test]
    fn the_keys_that_throw_away_are_as_serious_as_the_button() {
        let keys = |all: &[&str]| all.iter().map(|k| k.to_string()).collect::<Vec<_>>();
        assert!(presses_discard(&keys(&["cmd", "backspace"])) && presses_discard(&keys(&["command", "Delete"])));
        assert!(!presses_discard(&keys(&["cmd", "s"])) && !presses_discard(&keys(&["backspace"])));
    }

    #[tokio::test]
    async fn a_correction_leaves_nothing_of_the_old_plan() {
        // Arrives together with the yes.
        let (saw, ran) = run_with_a_yes(unsaved_document().await, |_, steering| steering.say("não, deixe aberto".into())).await;
        assert!(ran.is_empty(), "{ran:?}");
        assert!(saw[1].iter().any(|h| h.contains("deixe aberto")));

        // Arrives before the first action, whatever the action is.
        for action in [
            AgentAction::OpenApp { app_name: "Notes".into() },
            AgentAction::OpenUrl { url: "https://www.google.com/search?q=sp".into(), app_name: None },
            AgentAction::PressHotkey { keys: vec!["cmd".into(), "n".into()] },
        ] {
            let dir = tempfile::tempdir().unwrap();
            let sim = Arc::new(SimulatedMacController::new());
            let steering = Steering::default();
            let late = steering.clone();
            runtime(sim.clone(), planner(vec![action.clone()]), dir.path())
                .in_conversation(vec![], steering)
                .run_goal(quick_config(), "Faça".into(), move |ev| {
                    if matches!(ev, SessionEvent::Planned { .. }) {
                        late.say("Não, no Rio".into());
                    }
                })
                .await
                .unwrap();
            assert!(sim.executed_actions().is_empty(), "{action:?}");
        }
    }
}
