//! Reads the front app and its controls straight from the macOS Accessibility API.
//!
//! The first version asked System Events through a script: one message between processes for every
//! property of every control. Here each control costs one message, and there is a time limit.

use crate::models::{Rect, UiElement, VisibleWindow, WebPage};
use core_foundation::array::{CFArray, CFArrayRef};
use core_foundation::base::{CFType, CFTypeRef, TCFType};
use core_foundation::boolean::CFBoolean;
use core_foundation::dictionary::{CFDictionary, CFDictionaryRef};
use core_foundation::number::CFNumber;
use core_foundation::string::{CFString, CFStringRef};
use core_graphics::geometry::{CGPoint, CGSize};
use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication, NSWorkspace};
use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::Mutex;
use std::time::{Duration, Instant};

type AXUIElementRef = CFTypeRef;

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXUIElementCreateApplication(pid: i32) -> AXUIElementRef;
    fn AXUIElementCreateSystemWide() -> AXUIElementRef;
    fn AXUIElementCopyAttributeValue(el: AXUIElementRef, name: CFStringRef, out: *mut CFTypeRef) -> i32;
    fn AXUIElementCopyMultipleAttributeValues(
        el: AXUIElementRef,
        names: CFArrayRef,
        options: u32,
        out: *mut CFArrayRef,
    ) -> i32;
    fn AXUIElementSetAttributeValue(el: AXUIElementRef, name: CFStringRef, value: CFTypeRef) -> i32;
    fn AXUIElementSetMessagingTimeout(el: AXUIElementRef, seconds: f32) -> i32;
    fn AXUIElementGetTypeID() -> usize;
    fn AXValueGetTypeID() -> usize;
    fn AXValueGetValue(value: CFTypeRef, kind: u32, out: *mut c_void) -> bool;
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGWindowListCopyWindowInfo(option: u32, relative_to: u32) -> CFArrayRef;
}

const AX_POINT: u32 = 1;
const AX_SIZE: u32 = 2;
/// On screen only, without the desktop.
const ON_SCREEN: u32 = 1 | 16;
/// Reading a huge page must not hold the task: what was found until then is enough to act.
const TIME_LIMIT: Duration = Duration::from_millis(450);
const MAX_NODES: usize = 1500;
/// A web page has much more to read than a window, and its text is usually the answer.
const PAGE_TIME_LIMIT: Duration = Duration::from_millis(900);
const PAGE_MAX_NODES: usize = 4000;
const PAGE_MAX_TEXT: usize = 5000;
/// With a page open, tabs and bookmarks cannot take the place of what is in it.
const BROWSER_CONTROLS: usize = 18;

/// These only describe their pages to who asks for it.
const CHROMIUM: [&str; 9] = [
    "com.google.Chrome", "com.microsoft.edgemac", "com.brave.Browser", "company.thebrowser.Browser",
    "company.thebrowser.dia", "com.vivaldi.Vivaldi", "com.operasoftware.Opera", "org.chromium.Chromium",
    "ai.perplexity.comet",
];

const ROLES: [&str; 13] = [
    "AXButton", "AXTextField", "AXTextArea", "AXLink", "AXMenuItem", "AXCheckBox", "AXRadioButton",
    "AXPopUpButton", "AXTabButton", "AXComboBox", "AXStaticText", "AXSearchField", "AXMenuButton",
];

pub struct Inspection {
    pub active_app: String,
    pub bundle_id: String,
    pub window_title: String,
    pub elements: Vec<UiElement>,
    pub page: Option<WebPage>,
    pub windows: Vec<VisibleWindow>,
}

/// Chrome only starts to describe its pages two seconds after the last time it was asked, so asking
/// at every look would keep the pages empty forever. Each open browser is asked once, and again only
/// when it still has nothing to show a good while later.
const ASK_AGAIN: Duration = Duration::from_secs(6);
static ASKED: Mutex<Vec<(i32, Instant)>> = Mutex::new(Vec::new());

fn ask_for_pages(pid: i32, again: bool) {
    let mut asked = ASKED.lock().unwrap();
    match asked.iter_mut().find(|(p, _)| *p == pid) {
        Some((_, at)) if again && at.elapsed() > ASK_AGAIN => *at = Instant::now(),
        Some(_) => return,
        None => asked.push((pid, Instant::now())),
    }
    let app = Element(unsafe { CFType::wrap_under_create_rule(AXUIElementCreateApplication(pid)) });
    unsafe { AXUIElementSetMessagingTimeout(app.0.as_CFTypeRef(), 0.4) };
    app.turn_on("AXEnhancedUserInterface");
}

/// Browsers open behind other windows are asked ahead of time: the two seconds pass while the
/// person's request is still on its way to them.
fn ask_open_browsers() {
    let running = NSWorkspace::sharedWorkspace().runningApplications();
    for app in (0..running.count()).map(|i| running.objectAtIndex(i)) {
        let is_chromium = app.bundleIdentifier().is_some_and(|b| is_chromium(&b.to_string()));
        if is_chromium && app.processIdentifier() > 0 {
            ask_for_pages(app.processIdentifier(), false);
        }
    }
}

/// Beta versions and installed pages have longer names.
fn is_chromium(bundle_id: &str) -> bool {
    CHROMIUM.iter().any(|id| bundle_id.starts_with(id)) && !bundle_id.contains(".helper")
}

/// An Accessibility object that this side owns.
struct Element(CFType);

impl Element {
    fn from_type(value: &CFType) -> Option<Self> {
        (value.type_of() == unsafe { AXUIElementGetTypeID() }).then(|| Self(value.clone()))
    }

    fn attribute(&self, name: &str) -> Option<CFType> {
        let name = CFString::new(name);
        let mut out: CFTypeRef = std::ptr::null();
        let status = unsafe {
            AXUIElementCopyAttributeValue(self.0.as_CFTypeRef(), name.as_concrete_TypeRef(), &mut out)
        };
        (status == 0 && !out.is_null()).then(|| unsafe { CFType::wrap_under_create_rule(out) })
    }

    fn turn_on(&self, name: &str) {
        let name = CFString::new(name);
        unsafe {
            AXUIElementSetAttributeValue(
                self.0.as_CFTypeRef(),
                name.as_concrete_TypeRef(),
                CFBoolean::true_value().as_CFTypeRef(),
            )
        };
    }

    /// Every property in one message.
    fn attributes(&self, names: &CFArray<CFString>) -> Option<CFArray<CFType>> {
        let mut out: CFArrayRef = std::ptr::null();
        let status = unsafe {
            AXUIElementCopyMultipleAttributeValues(
                self.0.as_CFTypeRef(),
                names.as_concrete_TypeRef(),
                0,
                &mut out,
            )
        };
        (status == 0 && !out.is_null()).then(|| unsafe { CFArray::wrap_under_create_rule(out) })
    }
}

fn text(value: Option<&CFType>) -> String {
    value
        .and_then(|v| v.downcast::<CFString>())
        .map(|s| s.to_string().trim().to_string())
        .unwrap_or_default()
}

fn children(value: Option<&CFType>) -> Vec<Element> {
    let Some(value) = value else { return Vec::new() };
    if !value.instance_of::<CFArray>() {
        return Vec::new();
    }
    let list: CFArray<CFType> = unsafe { CFArray::wrap_under_get_rule(value.as_CFTypeRef() as CFArrayRef) };
    list.iter().filter_map(|v| Element::from_type(&v)).collect()
}

fn frame(position: Option<&CFType>, size: Option<&CFType>) -> Option<Rect> {
    let (position, size) = (position?, size?);
    let ax_value = unsafe { AXValueGetTypeID() };
    if position.type_of() != ax_value || size.type_of() != ax_value {
        return None;
    }
    let mut p = CGPoint::new(0.0, 0.0);
    let mut s = CGSize::new(0.0, 0.0);
    let ok = unsafe {
        AXValueGetValue(position.as_CFTypeRef(), AX_POINT, &mut p as *mut _ as *mut c_void)
            && AXValueGetValue(size.as_CFTypeRef(), AX_SIZE, &mut s as *mut _ as *mut c_void)
    };
    ok.then_some(Rect { x: p.x, y: p.y, width: s.width, height: s.height })
}

struct OnScreen {
    pid: i32,
    window: VisibleWindow,
}

/// Normal windows, front to back, without this app's own.
fn windows_on_screen() -> Vec<OnScreen> {
    let list = unsafe { CGWindowListCopyWindowInfo(ON_SCREEN, 0) };
    if list.is_null() {
        return Vec::new();
    }
    let list: CFArray<CFType> = unsafe { CFArray::wrap_under_create_rule(list) };
    let own_pid = std::process::id() as i32;
    list.iter()
        .filter_map(|item| {
            let info: CFDictionary<CFString, CFType> =
                unsafe { CFDictionary::wrap_under_get_rule(item.as_CFTypeRef() as CFDictionaryRef) };
            let get = |key: &str| info.find(CFString::new(key)).map(|v| v.clone());
            let number = |key: &str| get(key).and_then(|v| v.downcast::<CFNumber>()).and_then(|n| n.to_i32());
            let pid = number("kCGWindowOwnerPID")?;
            if number("kCGWindowLayer")? != 0 || pid == own_pid {
                return None;
            }
            let app = text(get("kCGWindowOwnerName").as_ref());
            (!app.is_empty()).then(|| OnScreen {
                pid,
                window: VisibleWindow { app, title: text(get("kCGWindowName").as_ref()) },
            })
        })
        .collect()
}

/// The app the person is using. The OpenDive bar itself may have the focus: then it is the app
/// right behind it.
fn target_pid(windows: &[OnScreen]) -> Option<i32> {
    let own_pid = std::process::id() as i32;
    let front = NSWorkspace::sharedWorkspace()
        .frontmostApplication()
        .map(|app| app.processIdentifier())
        .filter(|pid| *pid > 0 && *pid != own_pid);
    front.or_else(|| windows.first().map(|w| w.pid))
}

/// Typing goes to whoever has the focus. When that is the bar, hands the focus to the app behind it.
pub async fn hand_over_focus() -> Result<(), String> {
    let own_pid = std::process::id() as i32;
    let bar_has_focus = || {
        NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .is_some_and(|app| app.processIdentifier() == own_pid)
    };
    if !bar_has_focus() {
        return Ok(());
    }
    let none = || "Não achei o app onde escrever. Clique nele e peça de novo.".to_string();
    let pid = windows_on_screen().first().map(|w| w.pid).ok_or_else(none)?;
    let bundle_id = {
        let app = NSRunningApplication::runningApplicationWithProcessIdentifier(pid).ok_or_else(none)?;
        app.activateWithOptions(NSApplicationActivationOptions::empty());
        app.bundleIdentifier().map(|b| b.to_string())
    };
    for attempt in 0..30 {
        tokio::time::sleep(Duration::from_millis(40)).await;
        if !bar_has_focus() {
            // The window inside the app takes the keyboard a moment later.
            tokio::time::sleep(Duration::from_millis(60)).await;
            return Ok(());
        }
        // macOS may ignore the first request, but not this one, the same as a click on the Dock.
        if attempt == 10 {
            if let Some(id) = &bundle_id {
                let _ = tokio::process::Command::new("/usr/bin/open").args(["-b", id]).status().await;
            }
        }
    }
    Err("Não consegui passar o teclado para o app. Clique nele e peça de novo.".to_string())
}

/// `Err` when the front app is unknown: without it there is no privacy check, so nothing is read.
pub fn inspect(max_elements: usize) -> Result<Inspection, String> {
    let unknown = || {
        "Não consegui ver qual app está aberto, então não olhei a tela. Tente de novo com uma janela aberta.".to_string()
    };
    let windows = windows_on_screen();
    let pid = target_pid(&windows).ok_or_else(unknown)?;
    let running = NSRunningApplication::runningApplicationWithProcessIdentifier(pid);
    let active_app = running
        .as_ref()
        .and_then(|app| app.localizedName())
        .map(|n| n.to_string())
        .or_else(|| windows.iter().find(|w| w.pid == pid).map(|w| w.window.app.clone()))
        .filter(|n| !n.trim().is_empty())
        .ok_or_else(unknown)?;
    let bundle_id = running
        .and_then(|app| app.bundleIdentifier())
        .map(|b| b.to_string())
        .unwrap_or_default();

    let app = Element(unsafe { CFType::wrap_under_create_rule(AXUIElementCreateApplication(pid)) });
    // On the system-wide object the limit holds for every control, not only for the app itself.
    let everything = Element(unsafe { CFType::wrap_under_create_rule(AXUIElementCreateSystemWide()) });
    unsafe {
        AXUIElementSetMessagingTimeout(everything.0.as_CFTypeRef(), 0.4);
        AXUIElementSetMessagingTimeout(app.0.as_CFTypeRef(), 0.4);
    }
    ask_open_browsers();
    if max_elements > 0 && !is_chromium(&bundle_id) {
        // Apps made with Electron. The others ignore it.
        app.turn_on("AXManualAccessibility");
    }
    let window = ["AXFocusedWindow", "AXMainWindow"]
        .iter()
        .find_map(|name| app.attribute(name).and_then(|w| Element::from_type(&w)))
        .or_else(|| children(app.attribute("AXWindows").as_ref()).into_iter().next());

    let window_title = window
        .as_ref()
        .map(|w| text(w.attribute("AXTitle").as_ref()))
        .filter(|t| !t.is_empty())
        .or_else(|| windows.iter().find(|w| w.pid == pid).map(|w| w.window.title.clone()))
        .unwrap_or_default();

    let (elements, page) =
        window.filter(|_| max_elements > 0).map(|w| read_window(w, max_elements)).unwrap_or_default();
    if max_elements > 0 && page.is_none() && is_chromium(&bundle_id) {
        ask_for_pages(pid, true);
    }
    Ok(Inspection {
        active_app,
        bundle_id,
        window_title,
        elements,
        page,
        windows: windows.into_iter().map(|w| w.window).collect(),
    })
}

/// One node of the tree, read in one message.
struct Node {
    role: String,
    title: String,
    value: String,
    bounds: Option<Rect>,
    children: Vec<Element>,
}

struct Reader(CFArray<CFString>);

impl Reader {
    fn new() -> Self {
        let names = ["AXRole", "AXTitle", "AXDescription", "AXValue", "AXPosition", "AXSize", "AXChildren"]
            .map(CFString::new);
        Self(CFArray::from_CFTypes(&names))
    }

    fn read(&self, element: &Element) -> Option<Node> {
        let values = element.attributes(&self.0)?;
        let at = |i: isize| values.get(i).map(|v| v.clone());
        Some(Node {
            role: text(at(0).as_ref()),
            title: [text(at(1).as_ref()), text(at(2).as_ref())]
                .into_iter()
                .find(|t| !t.is_empty())
                .unwrap_or_default(),
            value: text(at(3).as_ref()),
            bounds: frame(at(4).as_ref(), at(5).as_ref()),
            children: children(at(6).as_ref()),
        })
    }
}

impl Node {
    fn control(&self, id: usize) -> Option<UiElement> {
        if !ROLES.contains(&self.role.as_str()) {
            return None;
        }
        let value: String = self.value.chars().take(160).collect();
        let title = if self.title.is_empty() { &value } else { &self.title };
        let bounds = self.bounds.clone().filter(|b| b.width > 4.0 && b.height > 4.0)?;
        (!title.is_empty()).then(|| UiElement {
            id: format!("ax-{id}"),
            role: self.role.clone(),
            title: title.chars().take(120).collect(),
            value: (!value.is_empty()).then_some(value.clone()),
            bounds,
        })
    }
}

fn read_window(window: Element, max_elements: usize) -> (Vec<UiElement>, Option<WebPage>) {
    let reader = Reader::new();
    let deadline = Instant::now() + TIME_LIMIT;
    let mut found = Vec::new();
    let mut page = None;
    let mut queue = VecDeque::from([window]);
    let mut seen = 0;
    while let Some(element) = queue.pop_front() {
        seen += 1;
        if found.len() >= max_elements || seen > MAX_NODES || Instant::now() > deadline {
            break;
        }
        let Some(node) = reader.read(&element) else { continue };
        if node.role == "AXWebArea" {
            // The first one is the tab in front. What is inside it is read apart.
            page.get_or_insert((element, node));
            continue;
        }
        found.extend(node.control(found.len() + 1));
        queue.extend(node.children.into_iter().take(60));
    }
    let Some((element, node)) = page else { return (found, None) };
    found.truncate(BROWSER_CONTROLS.min(max_elements));
    let page = read_page(&reader, &element, node, &mut found, max_elements);
    (found, Some(page))
}

/// Reads the page in the order a person would, from the part on screen down.
fn read_page(
    reader: &Reader,
    area: &Element,
    root: Node,
    controls: &mut Vec<UiElement>,
    max_elements: usize,
) -> WebPage {
    let loaded = area.attribute("AXLoaded").and_then(|v| v.downcast::<CFBoolean>()).map(bool::from);
    // The page can be taller than the window: its parent is the part that shows.
    let shown = area
        .attribute("AXParent")
        .and_then(|p| Element::from_type(&p))
        .and_then(|p| reader.read(&p))
        .and_then(|p| p.bounds);
    let is_above = |b: &Rect| shown.as_ref().is_some_and(|s| b.y + b.height < s.y);
    let is_shown = |b: &Rect| {
        shown.as_ref().is_none_or(|s| {
            b.y + b.height > s.y && b.y < s.y + s.height && b.x + b.width > s.x && b.x < s.x + s.width
        })
    };

    let deadline = Instant::now() + PAGE_TIME_LIMIT;
    let mut lines = PageLines::default();
    let mut stack: Vec<Element> = root.children.into_iter().rev().collect();
    let mut seen = 0;
    while let Some(element) = stack.pop() {
        seen += 1;
        if lines.is_full() || seen > PAGE_MAX_NODES || Instant::now() > deadline {
            break;
        }
        let Some(node) = reader.read(&element) else { continue };
        if let Some(bounds) = &node.bounds {
            match node.role.as_str() {
                "AXStaticText" if !is_above(bounds) => {
                    lines.add(if node.value.is_empty() { &node.title } else { &node.value }, bounds.y);
                }
                // A weather icon, a chart: the description says what a sighted person sees.
                "AXImage" if !is_above(bounds) => lines.add(&node.title, bounds.y),
                "AXStaticText" | "AXImage" => {}
                _ if controls.len() < max_elements && is_shown(bounds) => {
                    controls.extend(node.control(controls.len() + 1));
                }
                _ => {}
            }
        }
        stack.extend(node.children.into_iter().take(400).rev());
    }
    WebPage { text: lines.text, loading: loaded == Some(false) }
}

/// Pieces at the same height stay on one line, so "seg." stays beside its temperature.
#[derive(Default)]
struct PageLines {
    text: String,
    last: String,
    last_y: f64,
}

impl PageLines {
    fn add(&mut self, piece: &str, y: f64) {
        let piece = piece.split_whitespace().collect::<Vec<_>>().join(" ");
        // Pages repeat the same words for screen readers.
        if piece.is_empty() || piece == self.last {
            return;
        }
        if !self.text.is_empty() {
            self.text.push(if (y - self.last_y).abs() < 6.0 { ' ' } else { '\n' });
        }
        self.text.push_str(&piece);
        self.last = piece;
        self.last_y = y;
    }

    fn is_full(&self) -> bool {
        self.text.len() >= PAGE_MAX_TEXT
    }
}

#[cfg(test)]
mod tests {
    use super::PageLines;

    #[test]
    fn keeps_what_is_side_by_side_on_one_line() {
        let mut lines = PageLines::default();
        for (piece, y) in [("seg.", 10.0), ("seg.", 10.0), ("Tempestades  esparsas", 12.0), ("29°", 40.0)] {
            lines.add(piece, y);
        }
        assert_eq!(lines.text, "seg. Tempestades esparsas\n29°");
    }
}
