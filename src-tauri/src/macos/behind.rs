//! Working in an app that is not in front: the person's mouse, keyboard and clipboard stay with them.
//!
//! What macOS takes in an app behind, tried on macOS 26 with Safari, Chrome, an Electron app and the
//! apps of the Mac: pressing a control and choosing a menu item by Accessibility, and keys sent straight
//! to the app. Clicks sent straight to the app are lost, and so is ⌘ with a letter. Where none of these
//! serves, the answer is `NEEDS_FRONT`, and nobody takes the mouse without asking.

use super::ax::{self, Element, Reader, AXUIElementSetMessagingTimeout, CANNOT_COMPLETE};
use super::{Watching, NEEDS_FRONT};
use core_foundation::array::{CFArray, CFArrayRef};
use core_foundation::base::{CFType, CFTypeRef, TCFType};
use core_foundation::boolean::CFBoolean;
use core_foundation::number::CFNumber;
use core_foundation::runloop::{kCFRunLoopCommonModes, kCFRunLoopDefaultMode, CFRunLoop};
use core_foundation::string::{CFString, CFStringRef};
use core_graphics::event::{
    CGEvent, CGEventFlags, CGEventTap, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement, CGEventType, CGKeyCode, EventField,
};
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication, NSWorkspace};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXUIElementCopyActionNames(el: CFTypeRef, out: *mut CFArrayRef) -> i32;
    fn AXUIElementIsAttributeSettable(el: CFTypeRef, name: CFStringRef, out: *mut u8) -> i32;
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventSourceSecondsSinceLastEventType(state: i32, kind: u32) -> f64;
    fn CGEventSourceKeyState(state: i32, key: u16) -> bool;
    fn CGEventTapEnable(tap: CFTypeRef, on: bool);
}

const TEXT_ROLES: [&str; 4] = ["AXTextField", "AXTextArea", "AXComboBox", "AXSearchField"];
const RETURN: CGKeyCode = 36;
const PAGE_UP: CGKeyCode = 116;
const PAGE_DOWN: CGKeyCode = 121;

// MARK: one app

fn app_of(pid: i32) -> Element {
    let app = Element(unsafe { CFType::wrap_under_create_rule(ax::AXUIElementCreateApplication(pid)) });
    unsafe { AXUIElementSetMessagingTimeout(app.0.as_CFTypeRef(), 1.0) };
    app
}

fn role(element: &Element) -> String {
    ax::text(element.attribute("AXRole").as_ref())
}

fn parent(element: &Element) -> Option<Element> {
    element.attribute("AXParent").and_then(|p| Element::from_type(&p))
}

fn window_of(app: &Element) -> Option<Element> {
    ["AXFocusedWindow", "AXMainWindow"]
        .iter()
        .find_map(|name| app.attribute(name).and_then(|w| Element::from_type(&w)))
        .or_else(|| ax::children(app.attribute("AXWindows").as_ref()).into_iter().next())
}

fn is_off(element: &Element) -> bool {
    element.attribute("AXEnabled").and_then(|v| v.downcast::<CFBoolean>()).map(bool::from) == Some(false)
}

fn perform(element: &Element, action: &str) -> bool {
    let action = CFString::new(action);
    let status = unsafe { ax::AXUIElementPerformAction(element.0.as_CFTypeRef(), action.as_concrete_TypeRef()) };
    // Busy with what it opened, the app may not answer in time. The screen tells the rest.
    status == 0 || status == CANNOT_COMPLETE
}

fn can(element: &Element, action: &str) -> bool {
    let mut out: CFArrayRef = std::ptr::null();
    if unsafe { AXUIElementCopyActionNames(element.0.as_CFTypeRef(), &mut out) } != 0 || out.is_null() {
        return false;
    }
    let names: CFArray<CFString> = unsafe { CFArray::wrap_under_create_rule(out) };
    let found = names.iter().any(|name| *name == action);
    found
}

fn set(element: &Element, name: &str, value: CFTypeRef) -> bool {
    let name = CFString::new(name);
    let mut settable = 0;
    unsafe {
        AXUIElementIsAttributeSettable(element.0.as_CFTypeRef(), name.as_concrete_TypeRef(), &mut settable) == 0
            && settable != 0
            && ax::AXUIElementSetAttributeValue(element.0.as_CFTypeRef(), name.as_concrete_TypeRef(), value) == 0
    }
}

fn turn(element: &Element, name: &str) -> bool {
    set(element, name, CFBoolean::true_value().as_CFTypeRef())
}

/// The page that the element is in.
fn page_of(element: &Element) -> Option<Element> {
    let mut at = Element(element.0.clone());
    for _ in 0..80 {
        match role(&at).as_str() {
            "AXWebArea" => return Some(at),
            "AXWindow" | "AXApplication" | "" => return None,
            _ => at = parent(&at)?,
        }
    }
    None
}

/// What the app itself says that is at a point, and if it does not say, the smallest thing there.
fn element_at(app: &Element, x: f64, y: f64) -> Option<Element> {
    let mut out: CFTypeRef = std::ptr::null();
    let status = unsafe { ax::AXUIElementCopyElementAtPosition(app.0.as_CFTypeRef(), x as f32, y as f32, &mut out) };
    if status == 0 && !out.is_null() {
        let hit = Element(unsafe { CFType::wrap_under_create_rule(out) });
        let there = ax::frame(hit.attribute("AXPosition").as_ref(), hit.attribute("AXSize").as_ref());
        let says_little = ["AXWindow", "AXWebArea", "AXGroup", "AXScrollArea", "AXSplitGroup", ""].contains(&role(&hit).as_str());
        if !says_little && there.is_some_and(|f| ax::inside(&f, x, y)) {
            return Some(hit);
        }
    }
    let reader = Reader::new();
    let deadline = Instant::now() + Duration::from_millis(1200);
    let mut best: Option<(f64, Element)> = None;
    let mut queue = VecDeque::from([window_of(app)?]);
    let mut seen = 0;
    while let Some(element) = queue.pop_front() {
        seen += 1;
        if seen > 5000 || Instant::now() > deadline {
            break;
        }
        let Some(node) = reader.read(&element) else { continue };
        if let Some(b) = node.bounds.as_ref().filter(|b| b.width > 1.0 && b.height > 1.0 && ax::inside(b, x, y)) {
            let area = b.width * b.height;
            if best.as_ref().is_none_or(|(smallest, _)| area <= *smallest) {
                best = Some((area, element));
            }
        }
        queue.extend(node.children.into_iter().take(400));
    }
    best.map(|(_, element)| element)
}

/// What `press` answers when it left the focus in a field.
pub const FIELD_READY: &str = "Campo pronto para escrever, em segundo plano";
/// What `press` answers when there is only a text there.
pub const JUST_TEXT: &str = "Aí só tem um texto, que não aceita clique com o app atrás. Escolha o botão, a linha da lista ou o link.";

/// A browser behind may not say which field has the focus, but the field itself does.
fn has_focus(field: &Element) -> bool {
    field.attribute("AXFocused").and_then(|v| v.downcast::<CFBoolean>()).map(bool::from) == Some(true)
}

fn until(wait: Duration, done: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + wait;
    loop {
        if done() {
            return true;
        }
        if Instant::now() > deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}

/// Leaves the focus in a field. Asked for the focus, Safari takes the keyboard from the person, so there only a click
/// serves, and a page that has just opened can take a second to show it.
/// Chrome and the apps made with Electron are the other way around: the click shows the field as in use, but the
/// letters do not reach it.
fn enter(field: &Element, in_page: bool) -> bool {
    let by_chromium = field.attribute("ChromeAXNodeId").is_some();
    if in_page && !by_chromium {
        return (0..2).any(|_| perform(field, "AXPress") && until(Duration::from_millis(1200), || has_focus(field)));
    }
    (0..2).any(|_| turn(field, "AXFocused") && until(Duration::from_millis(500), || has_focus(field)))
}

/// Chooses a row of a list. Busy with the one before, the Finder takes the choice and goes back on it.
fn select(row: &Element) -> bool {
    let chosen = || row.attribute("AXSelected").and_then(|v| v.downcast::<CFBoolean>()).map(bool::from) == Some(true);
    (0..4).any(|_| {
        turn(row, "AXSelected") && until(Duration::from_millis(200), chosen) && {
            std::thread::sleep(Duration::from_millis(350));
            chosen()
        }
    })
}

/// Presses what is at a point of an app, without the mouse.
pub fn press(pid: i32, x: f64, y: f64, clicks: u32) -> Result<String, String> {
    let app = app_of(pid);
    let done = Ok(format!("Botão acionado em ({x:.0}, {y:.0}), em segundo plano"));
    if clicks <= 1 {
        // The same tree that gave the position. It also reaches the panels about saving.
        let window = window_of(&app).ok_or("O app não tem nenhuma janela aberta agora.")?;
        if let Some(button) = ax::button_at(window, x, y) {
            if is_off(&button) {
                return Err("Este botão está desativado agora.".to_string());
            }
            return if perform(&button, "AXPress") { done } else { Err(NEEDS_FRONT.to_string()) };
        }
    }
    let hit = element_at(&app, x, y).ok_or(NEEDS_FRONT)?;
    let in_page = page_of(&hit).is_some();
    let just_text = !in_page && clicks <= 1 && ["AXStaticText", "AXHeading"].contains(&role(&hit).as_str());
    let mut at = hit;
    for _ in 0..8 {
        let kind = role(&at);
        if kind == "AXWindow" || kind == "AXWebArea" || kind == "AXApplication" {
            break;
        }
        if clicks >= 2 {
            if can(&at, "AXOpen") && perform(&at, "AXOpen") {
                return done;
            }
        } else if TEXT_ROLES.contains(&kind.as_str()) {
            return if enter(&at, in_page) { Ok(FIELD_READY.to_string()) } else { Err(NEEDS_FRONT.to_string()) };
        } else if is_off(&at) && kind != "AXStaticText" && kind != "AXImage" {
            return Err("Este botão está desativado agora.".to_string());
        } else if kind == "AXRow" && is_app(pid, "com.apple.finder") {
            // The Finder marks the folder and does not go to it.
            return Err(NEEDS_FRONT.to_string());
        } else if kind == "AXRow" && select(&at) {
            return done;
        } else if (in_page || can(&at, "AXPress")) && perform(&at, "AXPress") {
            // In a page, also what is not a button takes it, and the page gets a click like any other.
            return done;
        }
        match parent(&at) {
            Some(up) => at = up,
            None => break,
        }
    }
    Err(if just_text { JUST_TEXT } else { NEEDS_FRONT }.to_string())
}

// MARK: keys

fn send(pid: i32, code: CGKeyCode, letter: Option<&str>, flags: CGEventFlags) -> Result<(), String> {
    let failed = |_| "Não consegui criar a tecla para enviar.".to_string();
    let source = CGEventSource::new(CGEventSourceStateID::Private).map_err(failed)?;
    for down in [true, false] {
        let event = CGEvent::new_keyboard_event(source.clone(), code, down).map_err(failed)?;
        // Always said, so that a ⌘ held by the person in their own app does not come along.
        event.set_flags(flags);
        if let Some(letter) = letter {
            event.set_string(letter);
        }
        event.post_to_pid(pid);
    }
    Ok(())
}

/// Lets go of a key that nobody pressed. It does nothing by itself, but an app behind only counts a text that was put
/// in it as a change once something reaches it. Without this, the document closes without asking about saving.
fn wake(pid: i32) -> Result<(), String> {
    let failed = |_| "Não consegui avisar o app do texto novo.".to_string();
    let source = CGEventSource::new(CGEventSourceStateID::Private).map_err(failed)?;
    let event = CGEvent::new_keyboard_event(source, 124, false).map_err(failed)?;
    event.set_flags(CGEventFlags::empty());
    event.post_to_pid(pid);
    Ok(())
}

fn focused(app: &Element) -> Option<Element> {
    app.attribute("AXFocusedUIElement").and_then(|e| Element::from_type(&e))
}

/// The field with the focus inside of the app, as soon as there is one. `last` is where the task clicked on one.
fn field_in_use(app: &Element, last: Option<(f64, f64)>) -> Option<Element> {
    let is_field = |e: &Element| TEXT_ROLES.contains(&role(e).as_str());
    for _ in 0..12 {
        if let Some(field) = focused(app).filter(is_field) {
            return Some(field);
        }
        let mut at = last.and_then(|(x, y)| element_at(app, x, y));
        for _ in 0..4 {
            match at {
                Some(e) if is_field(&e) => {
                    if has_focus(&e) {
                        return Some(e);
                    }
                    break;
                }
                Some(e) => at = parent(&e),
                None => break,
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    None
}

fn value(element: &Element) -> String {
    element.attribute("AXValue").and_then(|v| v.downcast::<CFString>()).map(|s| s.to_string()).unwrap_or_default()
}

/// Writes in the field that has the focus inside of the app. Nothing goes through the clipboard.
pub async fn write(pid: i32, text: String, press_enter: bool, last: Option<(f64, f64)>) -> Result<String, String> {
    let written = text.chars().count();
    let (mut done, in_page, before) = {
        let app = app_of(pid);
        let field = field_in_use(&app, last).ok_or("Nenhum campo está pronto para receber o texto. Clique no campo certo antes de escrever.")?;
        let in_page = page_of(&field).is_some();
        let before = value(&field);
        // Apps of the Mac take the whole text at once, as if it had been pasted.
        let done = !in_page && !is_browser(pid) && {
            set(&field, "AXSelectedText", CFString::new(&text).as_CFTypeRef())
                && (0..8).any(|_| {
                    std::thread::sleep(Duration::from_millis(25));
                    value(&field) != before
                })
        };
        (done, in_page, before)
    };
    if done {
        wake(pid)?;
    }
    done |= text.is_empty();
    if !done {
        for letter in text.chars() {
            match letter {
                // In a page, Return alone often sends the message that is still being written.
                '\n' if in_page => send(pid, RETURN, None, CGEventFlags::CGEventFlagShift)?,
                '\n' => send(pid, RETURN, None, CGEventFlags::empty())?,
                '\r' => {}
                '\t' => send(pid, 48, None, CGEventFlags::empty())?,
                _ => send(pid, 0, Some(&letter.to_string()), CGEventFlags::empty())?,
            }
            tokio::time::sleep(Duration::from_millis(4)).await;
        }
        let app = app_of(pid);
        let arrived = field_in_use(&app, last).is_none_or(|field| until(Duration::from_millis(800), || value(&field) != before));
        if !arrived {
            return Err("O texto não entrou no campo. Clique no campo de novo antes de escrever.".to_string());
        }
    }
    if press_enter {
        tokio::time::sleep(Duration::from_millis(90)).await;
        send(pid, RETURN, None, CGEventFlags::empty())?;
    }
    Ok(format!("Texto inserido ({written} caracteres), em segundo plano"))
}

/// The Calculator has no field: it takes the keys of the sum. Just opened, it can let them go by.
pub async fn type_codes(pid: i32, codes: Vec<(CGKeyCode, CGEventFlags)>, only_zeros: bool) -> Result<(), String> {
    for _ in 0..16 {
        if shows(pid, |c| c.is_ascii_digit()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(70)).await;
    }
    for _ in 0..3 {
        for (code, flags) in &codes {
            send(pid, *code, None, *flags)?;
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        for _ in 0..10 {
            if only_zeros || shows(pid, |c| ('1'..='9').contains(&c)) {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(60)).await;
        }
    }
    Err("A conta não apareceu na Calculadora.".to_string())
}

/// Empty, the Calculator shows a zero. Every sum starts by clearing it.
fn shows(pid: i32, wanted: fn(char) -> bool) -> bool {
    let Some(window) = window_of(&app_of(pid)) else { return false };
    let reader = Reader::new();
    let mut queue = VecDeque::from([window]);
    for _ in 0..200 {
        let Some(element) = queue.pop_front() else { break };
        let Some(node) = reader.read(&element) else { continue };
        if node.role == "AXStaticText" && value(&element).chars().any(wanted) {
            return true;
        }
        queue.extend(node.children);
    }
    false
}

fn is_browser(pid: i32) -> bool {
    bundle_of(pid).is_some_and(|id| ax::is_chromium(&id))
}

fn bundle_of(pid: i32) -> Option<String> {
    NSRunningApplication::runningApplicationWithProcessIdentifier(pid)?.bundleIdentifier().map(|id| id.to_string())
}

pub fn is_app(pid: i32, bundle: &str) -> bool {
    bundle_of(pid).as_deref() == Some(bundle)
}

/// A shortcut is the menu item that has it. Without one, the keys go to the app.
pub fn shortcut(pid: i32, code: CGKeyCode, letter: &str, flags: CGEventFlags) -> Result<String, String> {
    let app = app_of(pid);
    let command = flags.contains(CGEventFlags::CGEventFlagCommand);
    if command || flags.contains(CGEventFlags::CGEventFlagControl) {
        // macOS counts from ⌘ alone: 1 is shift, 2 is option, 4 is control, 8 is no ⌘.
        let mut wanted = if command { 0 } else { 8 };
        for (flag, n) in [
            (CGEventFlags::CGEventFlagShift, 1),
            (CGEventFlags::CGEventFlagAlternate, 2),
            (CGEventFlags::CGEventFlagControl, 4),
        ] {
            wanted |= if flags.contains(flag) { n } else { 0 };
        }
        let mut item = menu_item(&app, code, letter, wanted);
        // Going back and forward in a browser: the menu only has one of the two ways.
        if item.is_none() && wanted == 0 {
            item = match letter {
                "left" => menu_item(&app, 33, "[", 0),
                "right" => menu_item(&app, 30, "]", 0),
                _ => None,
            };
        }
        if let Some(item) = item {
            if is_off(&item) {
                // With no window in use, as in an app behind, macOS turns off the commands about windows.
                let closes = wanted == 0 && letter.eq_ignore_ascii_case("w");
                if closes && close_window(pid, &app) {
                    return Ok("Janela fechada pelo botão dela, em segundo plano".to_string());
                }
                return Err(NEEDS_FRONT.to_string());
            }
            if perform(&item, "AXPress") {
                return Ok("Comando do menu acionado, em segundo plano".to_string());
            }
        }
    }
    let single = letter.chars().count() == 1;
    send(pid, code, single.then_some(letter), flags)?;
    Ok("Teclas enviadas ao app, em segundo plano".to_string())
}

/// Presses the close button of the window. Not where ⌘W would close only one of several tabs.
fn close_window(pid: i32, app: &Element) -> bool {
    let has_tabs = |window: &Element| ax::children(window.attribute("AXChildren").as_ref()).iter().any(|c| role(c) == "AXTabGroup");
    if is_browser(pid) || is_app(pid, "com.apple.Safari") {
        return false;
    }
    window_of(app)
        .filter(|window| !has_tabs(window))
        .and_then(|window| window.attribute("AXCloseButton"))
        .and_then(|button| Element::from_type(&button))
        .is_some_and(|button| !is_off(&button) && perform(&button, "AXPress"))
}

fn menu_item(app: &Element, code: CGKeyCode, letter: &str, wanted: i32) -> Option<Element> {
    let bar = app.attribute("AXMenuBar").and_then(|m| Element::from_type(&m))?;
    let deadline = Instant::now() + Duration::from_millis(2500);
    // The first one is the menu of the Mac itself.
    let mut queue: VecDeque<(Element, u8)> =
        ax::children(bar.attribute("AXChildren").as_ref()).into_iter().skip(1).map(|e| (e, 0)).collect();
    let number = |element: &Element, name: &str| {
        element.attribute(name).and_then(|v| v.downcast::<CFNumber>()).and_then(|n| n.to_i32())
    };
    let names = CFArray::from_CFTypes(&["AXMenuItemCmdChar", "AXMenuItemCmdVirtualKey", "AXChildren"].map(CFString::new));
    while let Some((element, depth)) = queue.pop_front() {
        if Instant::now() > deadline {
            break;
        }
        let Some(values) = element.attributes(&names) else { continue };
        let at = |i: isize| values.get(i).map(|v| v.clone());
        let key = ax::text(at(0).as_ref());
        let by_letter = !key.is_empty() && key.to_lowercase() == letter.to_lowercase();
        let by_code = letter.chars().count() > 1
            && at(1).and_then(|v| v.downcast::<CFNumber>()).and_then(|n| n.to_i32()) == Some(i32::from(code));
        if (by_letter || by_code) && number(&element, "AXMenuItemCmdModifiers").unwrap_or(0) == wanted {
            return Some(element);
        }
        if depth < 4 {
            queue.extend(ax::children(at(2).as_ref()).into_iter().map(|e| (e, depth + 1)));
        }
    }
    None
}

// MARK: scrolling

fn number(element: &Element, name: &str) -> Option<f64> {
    element.attribute(name).and_then(|v| v.downcast::<CFNumber>()).and_then(|n| n.to_f64())
}

/// Moves what is at a point up or down. A positive `delta_y` goes up, like the wheel.
pub async fn scroll(pid: i32, x: f64, y: f64, delta_x: i32, delta_y: i32) -> Result<String, String> {
    if delta_y == 0 && delta_x != 0 {
        return Err(NEEDS_FRONT.to_string());
    }
    let (down, amount) = (delta_y < 0, f64::from(delta_y.abs()));
    let ok = || Ok(format!("Rolei a tela para {}, em segundo plano", if down { "baixo" } else { "cima" }));
    let pages = {
        let app = app_of(pid);
        let hit = element_at(&app, x, y).or_else(|| window_of(&app)).ok_or(NEEDS_FRONT)?;
        let page = page_of(&hit);
        let mut height = 600.0;
        let mut at = Some(hit);
        for _ in 0..80 {
            let Some(here) = at else { break };
            if let Some(bar) = here.attribute("AXVerticalScrollBar").and_then(|b| Element::from_type(&b)) {
                let size = |e: &Element| ax::frame(e.attribute("AXPosition").as_ref(), e.attribute("AXSize").as_ref()).map(|f| f.height);
                let shown = size(&here).unwrap_or(height);
                height = shown.max(100.0);
                let inside = ax::children(here.attribute("AXContents").as_ref());
                let whole = inside.iter().filter_map(size).fold(0.0, f64::max);
                if let Some(before) = number(&bar, "AXValue").filter(|_| whole > shown + 1.0) {
                    let step = amount / (whole - shown);
                    let after = if down { before + step } else { before - step }.clamp(0.0, 1.0);
                    if (after - before).abs() < 0.0005 {
                        return Ok("Já está no fim: não há mais o que rolar.".to_string());
                    }
                    if set(&bar, "AXValue", CFNumber::from(after).as_CFTypeRef()) {
                        std::thread::sleep(Duration::from_millis(60));
                        if number(&bar, "AXValue").is_some_and(|now| (now - before).abs() > 0.0002) {
                            return ok();
                        }
                    }
                }
                break;
            }
            at = parent(&here);
        }
        if let Some(page) = &page {
            // A field that has the focus would take the key for itself.
            turn(page, "AXFocused");
        }
        (amount / (height * 0.9)).ceil().clamp(1.0, 5.0) as usize
    };
    for _ in 0..pages {
        send(pid, if down { PAGE_DOWN } else { PAGE_UP }, None, CGEventFlags::empty())?;
        tokio::time::sleep(Duration::from_millis(60)).await;
    }
    ok()
}

// MARK: who is in front

/// Where the task is and where the person is.
pub struct Place {
    pub target: i32,
    person: Option<i32>,
    /// The person let this app use the screen.
    pub lent: bool,
    /// It came to the front with the screen lent. The click that says yes lands over the window of the person, and until
    /// then it must not be taken as going back to it.
    pub arrived: bool,
    /// The task is over and the screen it used is on its way back to the person.
    going_back: bool,
    /// Until when the app may still come forward because of what was done in it.
    watch_until: Instant,
    ending: Option<Instant>,
    /// The field that the task last clicked on.
    pub field: Option<(f64, f64)>,
    /// A click on a plain text was already refused once in this task.
    pub refused_text: bool,
}

/// Empty while no task is behind.
pub type Spot = Arc<Mutex<Option<Place>>>;

fn front() -> Option<i32> {
    NSWorkspace::sharedWorkspace().frontmostApplication().map(|app| app.processIdentifier()).filter(|pid| *pid > 0)
}

pub fn is_front(pid: i32) -> bool {
    front() == Some(pid)
}

pub fn is_running(pid: i32) -> bool {
    NSRunningApplication::runningApplicationWithProcessIdentifier(pid).is_some_and(|app| !app.isTerminated())
}

pub fn name_of(pid: i32) -> Option<String> {
    NSRunningApplication::runningApplicationWithProcessIdentifier(pid)?.localizedName().map(|n| n.to_string())
}

/// Brings an app forward in the one way that macOS also takes from an app that is not in front.
pub fn bring(pid: i32) {
    turn(&app_of(pid), "AXFrontmost");
    if let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid) {
        app.activateWithOptions(NSApplicationActivationOptions::empty());
    }
}

/// Something is about to be done in the app, and it may jump to the front because of it.
pub fn expect_a_jump(spot: &Spot, wait: Duration) {
    if let Some(place) = spot.lock().unwrap().as_mut() {
        place.watch_until = Instant::now() + wait;
    }
}

const ON_THE_LEFT: u16 = 55;
const ON_THE_RIGHT: u16 = 54;
const HARDWARE: i32 = 1;
const MOUSE_DOWN: u32 = 1;

fn since_a_click() -> f64 {
    // SAFETY: a question to macOS, with constants that it defines.
    unsafe { CGEventSourceSecondsSinceLastEventType(HARDWARE, MOUSE_DOWN) }
}

fn ending(spot: &Spot) -> bool {
    spot.lock().unwrap().as_ref().is_some_and(|place| place.ending.is_some())
}

/// A click on that app, near the edge where the Dock lives, or ⌘ for ⌘Tab.
fn person_went_to(pid: i32, command_at: Option<Instant>) -> bool {
    if command_at.is_some_and(|at| at.elapsed() < Duration::from_millis(900)) {
        return true;
    }
    if since_a_click() > 0.8 {
        return false;
    }
    let Some(at) = CGEventSource::new(CGEventSourceStateID::CombinedSessionState)
        .and_then(CGEvent::new)
        .ok()
        .map(|e| e.location())
    else {
        return false;
    };
    let screen = core_graphics::display::CGDisplay::main().bounds();
    let edge = 90.0;
    let by_the_dock = at.x < edge || at.y > screen.size.height - edge || at.x > screen.size.width - edge || at.y < 30.0;
    let under = ax::windows_on_screen().into_iter().find(|w| w.frame.as_ref().is_some_and(|f| ax::inside(f, at.x, at.y)));
    by_the_dock || under.is_some_and(|w| w.pid == pid)
}

/// While the app behind is over the person's, what they type still goes to the document they are in.
///
/// Only looks at where a key is going, and lets go of it. Nothing that is typed is read or kept.
fn keep_the_keys(spot: Spot) -> Option<Watching> {
    let own = i64::from(std::process::id());
    let (ready, is_ready) = std::sync::mpsc::channel::<bool>();
    let over = Arc::new(AtomicBool::new(false));
    let is_over = over.clone();
    std::thread::spawn(move || {
        let tap = CGEventTap::new(
            // Here macOS has already said which app each key goes to.
            CGEventTapLocation::AnnotatedSession,
            CGEventTapPlacement::HeadInsertEventTap,
            CGEventTapOptions::Default,
            vec![CGEventType::KeyDown, CGEventType::KeyUp],
            move |_, _, event| {
                let goes_to = event.get_integer_value_field(EventField::EVENT_TARGET_UNIX_PROCESS_ID) as i32;
                let person = match spot.lock().unwrap().as_ref() {
                    Some(p) if !p.lent && p.target == goes_to && p.watch_until > Instant::now() => p.person,
                    _ => None,
                }?;
                let chose_it = unsafe { CGEventSourceSecondsSinceLastEventType(HARDWARE, MOUSE_DOWN) } < 0.8;
                let ours = event.get_integer_value_field(EventField::EVENT_SOURCE_UNIX_PROCESS_ID) == own;
                let command = event.get_flags().contains(CGEventFlags::CGEventFlagCommand);
                if person == goes_to || chose_it || ours || command {
                    return None;
                }
                event.post_to_pid(person);
                event.set_type(CGEventType::Null);
                None
            },
        );
        let source = tap.as_ref().ok().and_then(|t| t.mach_port.create_runloop_source(0).ok());
        let (Ok(tap), Some(source)) = (tap, source) else {
            let _ = ready.send(false);
            return;
        };
        let here = CFRunLoop::get_current();
        here.add_source(&source, unsafe { kCFRunLoopCommonModes });
        tap.enable();
        let _ = ready.send(true);
        let turn_for = |time: Duration| CFRunLoop::run_in_mode(unsafe { kCFRunLoopDefaultMode }, time, false);
        while !is_over.load(Ordering::Relaxed) {
            turn_for(Duration::from_millis(100));
        }
        // Keys already on their way through here still have to come out: closing at once would lose them.
        unsafe { CGEventTapEnable(tap.mach_port.as_CFTypeRef(), false) };
        turn_for(Duration::from_millis(400));
    });
    is_ready.recv_timeout(Duration::from_secs(2)).ok().filter(|on| *on)?;
    Some(Watching::until_dropped(move || over.store(true, Ordering::Relaxed)))
}

/// Starts a task in the app that is in use now.
pub fn start(spot: &Spot) {
    let Some(target) = ax::app_in_use() else { return };
    let own = std::process::id() as i32;
    *spot.lock().unwrap() = Some(Place {
        target,
        person: front().filter(|pid| *pid != own).or(Some(target)),
        lent: false,
        arrived: false,
        going_back: false,
        watch_until: Instant::now(),
        ending: None,
        field: None,
        refused_text: false,
    });
    let spot = spot.clone();
    tokio::spawn(async move { keep_in_front(spot, own).await });
}

/// The person's app stays in front: when the other one jumps over it, it goes back at once.
async fn keep_in_front(spot: Spot, own: i32) {
    let mut command_at: Option<Instant> = None;
    let _keys = keep_the_keys(spot.clone());
    loop {
        let alert = match spot.lock().unwrap().as_ref() {
            None => return,
            Some(place) if place.ending.is_some_and(|at| at.elapsed() > Duration::from_millis(1500)) => break,
            Some(place) => place.watch_until > Instant::now() || place.ending.is_some(),
        };
        tokio::time::sleep(Duration::from_millis(if alert { 15 } else { 90 })).await;
        if [ON_THE_LEFT, ON_THE_RIGHT].iter().any(|key| unsafe { CGEventSourceKeyState(HARDWARE, *key) }) {
            command_at = Some(Instant::now());
        }
        let Some(now) = front().filter(|pid| *pid != own) else { continue };
        let back = {
            let mut guard = spot.lock().unwrap();
            let Some(place) = guard.as_mut() else { return };
            if now != place.target {
                place.going_back = false;
                // Only the person changes apps while the screen is lent, and then it is theirs again.
                if place.lent && place.arrived && person_went_to(now, command_at) {
                    place.lent = false;
                }
                if !place.lent {
                    place.person = Some(now);
                }
                None
            } else if place.lent || place.person == Some(now) {
                None
            } else if let Some(over) = place.ending.filter(|_| place.going_back) {
                // An open menu can hold the app in front for a moment. Only a click or ⌘Tab from now on is a choice to stay.
                if command_at.is_some_and(|at| at > over) || since_a_click() < over.elapsed().as_secs_f64() {
                    place.going_back = false;
                    place.person = Some(now);
                    None
                } else {
                    place.person
                }
            } else if place.watch_until > Instant::now() && !person_went_to(now, command_at) {
                place.person
            } else {
                place.person = Some(now);
                None
            }
        };
        if let Some(person) = back.filter(|pid| is_running(*pid)) {
            bring(person);
            tokio::time::sleep(Duration::from_millis(if ending(&spot) { 200 } else { 60 })).await;
        }
    }
    let mut guard = spot.lock().unwrap();
    if guard.as_ref().is_some_and(|p| p.ending.is_some()) {
        *guard = None;
    }
}

/// The task is over. Says in which app it was, when it is not in front.
pub fn end(spot: &Spot) -> Option<i32> {
    let (target, back) = {
        let mut guard = spot.lock().unwrap();
        let place = guard.as_mut().filter(|p| p.ending.is_none())?;
        place.ending = Some(Instant::now());
        let back = place.lent.then_some(place.person).flatten().filter(|pid| *pid != place.target);
        place.lent = false;
        place.going_back = back.is_some();
        place.watch_until = Instant::now() + Duration::from_millis(1500);
        (place.target, back)
    };
    if let Some(person) = back.filter(|pid| is_running(*pid)) {
        bring(person);
        return Some(target);
    }
    (is_running(target) && !is_front(target)).then_some(target)
}

fn running_now(file: &str) -> Option<i32> {
    let wanted = file.trim_end_matches(".app").to_lowercase();
    let running = NSWorkspace::sharedWorkspace().runningApplications();
    (0..running.count())
        .map(|i| running.objectAtIndex(i))
        .find(|app| {
            let name = app.bundleURL().and_then(|u| u.lastPathComponent()).map(|n| n.to_string().to_lowercase());
            app.processIdentifier() > 0 && name.is_some_and(|n| n.trim_end_matches(".app") == wanted)
        })
        .map(|app| app.processIdentifier())
}

/// The app is open with a window to work in. Asked to open again, Chrome jumps to the front.
pub fn has_a_window(file: &str) -> bool {
    let is_window = |f: &crate::models::Rect| f.width > 100.0 && f.height > 60.0;
    running_now(file).is_some_and(|pid| ax::windows_on_screen().iter().any(|w| w.pid == pid && w.frame.as_ref().is_some_and(is_window)))
}

/// The app that `open` has just opened, by the name of its file. It can take a while the first time.
pub async fn running_as(file: &str) -> Option<i32> {
    for _ in 0..60 {
        let found = running_now(file);
        if found.is_some() {
            return found;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    None
}

/// The file of the app that opens web pages on this Mac.
pub fn default_browser() -> Option<String> {
    let url = objc2_foundation::NSURL::URLWithString(&objc2_foundation::NSString::from_str("https://example.com"))?;
    let app = NSWorkspace::sharedWorkspace().URLForApplicationToOpenURL(&url)?;
    app.lastPathComponent().map(|n| n.to_string())
}
