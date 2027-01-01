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
use core_graphics::geometry::{CGPoint, CGRect, CGSize};
use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication, NSWorkspace};
use objc2_foundation::NSString;
use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub(super) type AXUIElementRef = CFTypeRef;

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    pub(super) fn AXUIElementCreateApplication(pid: i32) -> AXUIElementRef;
    fn AXUIElementCreateSystemWide() -> AXUIElementRef;
    pub(super) fn AXUIElementGetPid(el: AXUIElementRef, pid: *mut i32) -> i32;
    fn AXUIElementCopyAttributeValue(el: AXUIElementRef, name: CFStringRef, out: *mut CFTypeRef) -> i32;
    fn AXUIElementCopyMultipleAttributeValues(
        el: AXUIElementRef,
        names: CFArrayRef,
        options: u32,
        out: *mut CFArrayRef,
    ) -> i32;
    pub(super) fn AXUIElementCopyElementAtPosition(app: AXUIElementRef, x: f32, y: f32, out: *mut CFTypeRef) -> i32;
    pub(super) fn AXUIElementSetAttributeValue(el: AXUIElementRef, name: CFStringRef, value: CFTypeRef) -> i32;
    pub(super) fn AXUIElementPerformAction(el: AXUIElementRef, name: CFStringRef) -> i32;
    pub(super) fn AXUIElementSetMessagingTimeout(el: AXUIElementRef, seconds: f32) -> i32;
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
/// Windows that answer slowly, such as System Settings, get this much more until they show something.
const MORE_TIME: Duration = Duration::from_millis(900);
const FEW_CONTROLS: usize = 30;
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
    pub focus: Option<String>,
    /// The window being worked on, or the panel that came down over it.
    pub work_frame: Option<Rect>,
}

/// Chrome only starts to describe its pages two seconds after the last time it was asked, so asking
/// at every look would keep the pages empty forever. Each open browser is asked once, and again only
/// when it still has nothing to show a good while later.
const ASK_AGAIN: Duration = Duration::from_secs(6);
const BROWSER: &str = "AXEnhancedUserInterface";
/// For apps made with Electron. The others ignore it.
const ELECTRON: &str = "AXManualAccessibility";
static ASKED: Mutex<Vec<(i32, Instant)>> = Mutex::new(Vec::new());

fn ask_for_pages(pid: i32, how: &str, again: bool) {
    let mut asked = ASKED.lock().unwrap();
    match asked.iter_mut().find(|(p, _)| *p == pid) {
        Some((_, at)) if again && at.elapsed() > ASK_AGAIN => *at = Instant::now(),
        Some(_) => return,
        None => asked.push((pid, Instant::now())),
    }
    let app = Element(unsafe { CFType::wrap_under_create_rule(AXUIElementCreateApplication(pid)) });
    unsafe { AXUIElementSetMessagingTimeout(app.0.as_CFTypeRef(), 0.4) };
    let said = app.turn_on(how);
    if std::env::var_os("OPENDIVE_DIAG").is_some() {
        eprintln!("diag {:?} pedi {how} a {pid} de novo={again}: {said}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis());
    }
    if said == CANNOT_COMPLETE {
        // Too busy to hear it. The next look asks again.
        asked.retain(|(p, _)| *p != pid);
    }
}

/// Browsers open behind other windows are asked ahead of time: the two seconds pass while the
/// person's request is still on its way to them.
fn ask_open_browsers() {
    let running = NSWorkspace::sharedWorkspace().runningApplications();
    for app in (0..running.count()).map(|i| running.objectAtIndex(i)) {
        let is_chromium = app.bundleIdentifier().is_some_and(|b| is_chromium(&b.to_string()));
        if is_chromium && app.processIdentifier() > 0 {
            ask_for_pages(app.processIdentifier(), BROWSER, false);
        }
    }
}

/// Beta versions and installed pages have longer names.
pub(super) fn is_chromium(bundle_id: &str) -> bool {
    CHROMIUM.iter().any(|id| bundle_id.starts_with(id)) && !bundle_id.contains(".helper")
}

/// An Accessibility object that this side owns.
pub(super) struct Element(pub(super) CFType);

impl Element {
    pub(super) fn from_type(value: &CFType) -> Option<Self> {
        (value.type_of() == unsafe { AXUIElementGetTypeID() }).then(|| Self(value.clone()))
    }

    pub(super) fn attribute(&self, name: &str) -> Option<CFType> {
        let name = CFString::new(name);
        let mut out: CFTypeRef = std::ptr::null();
        let status = unsafe {
            AXUIElementCopyAttributeValue(self.0.as_CFTypeRef(), name.as_concrete_TypeRef(), &mut out)
        };
        (status == 0 && !out.is_null()).then(|| unsafe { CFType::wrap_under_create_rule(out) })
    }

    pub(super) fn turn_on(&self, name: &str) -> i32 {
        let name = CFString::new(name);
        unsafe {
            AXUIElementSetAttributeValue(
                self.0.as_CFTypeRef(),
                name.as_concrete_TypeRef(),
                CFBoolean::true_value().as_CFTypeRef(),
            )
        }
    }

    /// Every property in one message.
    pub(super) fn attributes(&self, names: &CFArray<CFString>) -> Option<CFArray<CFType>> {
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

pub(super) fn text(value: Option<&CFType>) -> String {
    value
        .and_then(|v| v.downcast::<CFString>())
        .map(|s| s.to_string().trim().to_string())
        .unwrap_or_default()
}

fn is_on(value: &CFType) -> Option<bool> {
    let number = value.downcast::<CFNumber>().and_then(|n| n.to_i32()).map(|n| n != 0);
    number.or_else(|| value.downcast::<CFBoolean>().map(bool::from))
}

pub(super) fn children(value: Option<&CFType>) -> Vec<Element> {
    let Some(value) = value else { return Vec::new() };
    if !value.instance_of::<CFArray>() {
        return Vec::new();
    }
    let list: CFArray<CFType> = unsafe { CFArray::wrap_under_get_rule(value.as_CFTypeRef() as CFArrayRef) };
    list.iter().filter_map(|v| Element::from_type(&v)).collect()
}

pub(super) fn frame(position: Option<&CFType>, size: Option<&CFType>) -> Option<Rect> {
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

pub(super) struct OnScreen {
    pub(super) pid: i32,
    pub(super) number: i32,
    pub(super) frame: Option<Rect>,
    window: VisibleWindow,
}

/// Normal windows, front to back, without this app's own.
pub(super) fn windows_on_screen() -> Vec<OnScreen> {
    windows(ON_SCREEN)
}

/// The windows of one app, also the ones set aside by Stage Manager or on another desktop.
pub(super) fn windows_of(pid: i32) -> Vec<OnScreen> {
    windows(0).into_iter().filter(|w| w.pid == pid).collect()
}

fn windows(which: u32) -> Vec<OnScreen> {
    let list = unsafe { CGWindowListCopyWindowInfo(which, 0) };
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
            let frame = get("kCGWindowBounds")
                .filter(|v| v.instance_of::<CFDictionary>())
                .and_then(|v| CGRect::from_dict_representation(&unsafe {
                    CFDictionary::wrap_under_get_rule(v.as_CFTypeRef() as CFDictionaryRef)
                }))
                .map(|r| Rect { x: r.origin.x, y: r.origin.y, width: r.size.width, height: r.size.height });
            (!app.is_empty()).then(|| OnScreen {
                pid,
                number: number("kCGWindowNumber").unwrap_or(0),
                frame,
                window: VisibleWindow { app, title: text(get("kCGWindowName").as_ref()) },
            })
        })
        .collect()
}

/// The app the person is using. The OpenDive bar itself may have the focus: then it is the app
/// right behind it.
pub fn app_in_use() -> Option<i32> {
    target_pid(&windows_on_screen())
}

fn target_pid(windows: &[OnScreen]) -> Option<i32> {
    let own_pid = std::process::id() as i32;
    let front = NSWorkspace::sharedWorkspace()
        .frontmostApplication()
        .map(|app| app.processIdentifier())
        .filter(|pid| *pid > 0 && *pid != own_pid);
    front.or_else(|| windows.first().map(|w| w.pid))
}

/// What a mouse can also do through Accessibility, with nothing in the way of it.
const PRESSABLE: [&str; 6] =
    ["AXButton", "AXCheckBox", "AXRadioButton", "AXMenuButton", "AXPopUpButton", "AXDisclosureTriangle"];

pub(super) fn inside(frame: &Rect, x: f64, y: f64) -> bool {
    x >= frame.x && x < frame.x + frame.width && y >= frame.y && y < frame.y + frame.height
}

/// Presses the button at a point of the app that is there, even with the bar over it. `None` when
/// it is not a button of a normal window: pages listen to the mouse itself.
pub fn press_at(x: f64, y: f64) -> Option<bool> {
    let windows = windows_on_screen();
    let pid = windows.iter().find(|w| w.frame.as_ref().is_some_and(|f| inside(f, x, y)))?.pid;
    let app = Element(unsafe { CFType::wrap_under_create_rule(AXUIElementCreateApplication(pid)) });
    unsafe { AXUIElementSetMessagingTimeout(app.0.as_CFTypeRef(), 1.0) };
    // The same tree that gave the position. Asking what is at a point does not reach save panels,
    // which macOS draws from another process.
    let button = ["AXFocusedWindow", "AXMainWindow"]
        .iter()
        .filter_map(|name| app.attribute(name).and_then(|w| Element::from_type(&w)))
        .find_map(|window| button_at(window, x, y))?;
    if button.attribute("AXEnabled").and_then(|v| v.downcast::<CFBoolean>()).map(bool::from) == Some(false) {
        return Some(false);
    }
    unsafe { AXUIElementSetMessagingTimeout(button.0.as_CFTypeRef(), 1.0) };
    let press = CFString::new("AXPress");
    let status = unsafe { AXUIElementPerformAction(button.0.as_CFTypeRef(), press.as_concrete_TypeRef()) };
    #[cfg(test)]
    println!("  AXPress: {status}");
    // Busy with what it opened, the app may not answer in time. What changes on screen tells the rest.
    (status == 0 || status == CANNOT_COMPLETE).then_some(true)
}

/// What the person clicked on, by the same name that a later look gives to it.
pub struct Hit {
    pub role: String,
    pub title: String,
    /// A password field.
    pub secret: bool,
    /// It is this app's own window.
    pub own: bool,
}

pub fn named_at(x: f64, y: f64) -> Option<Hit> {
    let everything = Element(unsafe { CFType::wrap_under_create_rule(AXUIElementCreateSystemWide()) });
    unsafe { AXUIElementSetMessagingTimeout(everything.0.as_CFTypeRef(), 0.4) };
    let mut out: CFTypeRef = std::ptr::null();
    let status = unsafe { AXUIElementCopyElementAtPosition(everything.0.as_CFTypeRef(), x as f32, y as f32, &mut out) };
    if status != 0 || out.is_null() {
        return None;
    }
    let mut element = Element(unsafe { CFType::wrap_under_create_rule(out) });
    let mut pid = 0;
    unsafe { AXUIElementGetPid(element.0.as_CFTypeRef(), &mut pid) };
    let own = pid == std::process::id() as i32;
    let reader = Reader::new();
    let mut words = None;
    // The point usually falls on the text or the picture inside of a link or a button.
    for _ in 0..8 {
        if own {
            break;
        }
        if text(element.attribute("AXSubrole").as_ref()) == "AXSecureTextField" {
            return Some(Hit { role: "AXTextField".into(), title: String::new(), secret: true, own });
        }
        if let Some(control) = reader.read(&element).and_then(|n| n.control(1)) {
            let hit = Hit { role: control.role, title: control.title, secret: false, own };
            if hit.role != "AXStaticText" {
                return Some(hit);
            }
            words.get_or_insert(hit);
        }
        match element.attribute("AXParent").and_then(|p| Element::from_type(&p)) {
            Some(parent) => element = parent,
            None => break,
        }
    }
    words.or(Some(Hit { role: String::new(), title: String::new(), secret: false, own }))
}

/// The field that has the keyboard, with its text. A password field never gives its own.
pub struct Field {
    element: Element,
    pub secret: bool,
    pub text: String,
}

impl Field {
    pub fn focused() -> Option<Self> {
        let pid = NSWorkspace::sharedWorkspace().frontmostApplication()?.processIdentifier();
        if pid <= 0 || pid == std::process::id() as i32 {
            return None;
        }
        let app = Element(unsafe { CFType::wrap_under_create_rule(AXUIElementCreateApplication(pid)) });
        unsafe { AXUIElementSetMessagingTimeout(app.0.as_CFTypeRef(), 0.4) };
        let element = app.attribute("AXFocusedUIElement").and_then(|e| Element::from_type(&e))?;
        let role = text(element.attribute("AXRole").as_ref());
        if !["AXTextField", "AXTextArea", "AXComboBox", "AXSearchField"].contains(&role.as_str()) {
            return None;
        }
        let secret = text(element.attribute("AXSubrole").as_ref()) == "AXSecureTextField";
        let mut field = Self { element, secret, text: String::new() };
        field.refresh();
        Some(field)
    }

    /// Keeps the last text when the field is already gone.
    pub fn refresh(&mut self) {
        if self.secret {
            return;
        }
        if let Some(now) = self.element.attribute("AXValue").and_then(|v| v.downcast::<CFString>()) {
            self.text = now.to_string();
        }
    }

    pub fn is_same(&self, other: &Self) -> bool {
        self.element.0 == other.element.0
    }
}

/// The smallest button under a point, outside of web pages.
pub(super) fn button_at(window: Element, x: f64, y: f64) -> Option<Element> {
    let reader = Reader::new();
    let deadline = Instant::now() + TIME_LIMIT;
    let mut best: Option<(f64, Element)> = None;
    let mut queue = VecDeque::from([window]);
    let mut seen = 0;
    while let Some(element) = queue.pop_front() {
        seen += 1;
        if seen > MAX_NODES || Instant::now() > deadline {
            break;
        }
        let Some(node) = reader.read(&element) else { continue };
        if node.role == "AXWebArea" {
            continue;
        }
        if node.role == "AXSheet" {
            // A button of the window under it does not answer.
            best = None;
            queue.clear();
        }
        if let Some(b) = node.bounds.as_ref().filter(|b| PRESSABLE.contains(&node.role.as_str()) && inside(b, x, y)) {
            let area = b.width * b.height;
            if best.as_ref().is_none_or(|(smallest, _)| area < *smallest) {
                best = Some((area, element));
            }
        }
        queue.extend(node.children.into_iter().take(60));
    }
    best.map(|(_, button)| button)
}

pub(super) const CANNOT_COMPLETE: i32 = -25204;

/// Whether what is typed now lands on OpenDive. A floating panel has the keyboard without its app
/// being the one in front.
pub fn keyboard_is_ours() -> bool {
    let everything = Element(unsafe { CFType::wrap_under_create_rule(AXUIElementCreateSystemWide()) });
    unsafe { AXUIElementSetMessagingTimeout(everything.0.as_CFTypeRef(), 0.4) };
    let Some(app) = everything.attribute("AXFocusedApplication").and_then(|v| Element::from_type(&v)) else {
        return false;
    };
    let mut pid = 0;
    unsafe { AXUIElementGetPid(app.0.as_CFTypeRef(), &mut pid) == 0 && pid == std::process::id() as i32 }
}

/// The app in front.
pub fn front_bundle() -> Option<String> {
    let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
    app.bundleIdentifier().map(|id| id.to_string())
}

/// The first click on a window behind only brings it to the front, and the button in it does not
/// get it. After the person's yes, the window in front is the bar.
pub async fn bring_forward(x: f64, y: f64) {
    let Some(pid) = windows_on_screen()
        .into_iter()
        .find(|w| w.frame.as_ref().is_some_and(|f| inside(f, x, y)))
        .map(|w| w.pid)
    else {
        return;
    };
    let is_front = || {
        NSWorkspace::sharedWorkspace().frontmostApplication().is_some_and(|app| app.processIdentifier() == pid)
    };
    if is_front() {
        return;
    }
    if let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid) {
        app.activateWithOptions(NSApplicationActivationOptions::empty());
    }
    for _ in 0..12 {
        tokio::time::sleep(Duration::from_millis(40)).await;
        if is_front() {
            tokio::time::sleep(Duration::from_millis(60)).await;
            return;
        }
    }
}

/// Wakes the window in front, so that the next click of the person already acts on what is in it.
/// After the bar gives the keyboard back, no window has it until macOS is asked.
pub async fn wake_front_window() {
    let own_pid = std::process::id() as i32;
    let front = || NSWorkspace::sharedWorkspace().frontmostApplication().map(|app| app.processIdentifier());
    let Some(pid) = front().filter(|pid| *pid != own_pid).or_else(|| windows_on_screen().first().map(|w| w.pid)) else { return };
    if let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid) {
        app.activateWithOptions(NSApplicationActivationOptions::empty());
    }
    let has_keyboard = || {
        let app = Element(unsafe { CFType::wrap_under_create_rule(AXUIElementCreateApplication(pid)) });
        unsafe { AXUIElementSetMessagingTimeout(app.0.as_CFTypeRef(), 0.3) };
        if app.attribute("AXFocusedWindow").is_some() {
            return true;
        }
        if let Some(window) = app.attribute("AXMainWindow").and_then(|w| Element::from_type(&w)) {
            // Each element has its own limit, and an app that is busy must not hold the demonstration.
            unsafe { AXUIElementSetMessagingTimeout(window.0.as_CFTypeRef(), 0.3) };
            let raise = CFString::new("AXRaise");
            unsafe { AXUIElementPerformAction(window.0.as_CFTypeRef(), raise.as_concrete_TypeRef()) };
        }
        false
    };
    let deadline = Instant::now() + Duration::from_millis(900);
    while Instant::now() < deadline {
        if front() == Some(pid) && has_keyboard() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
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
/// With a target, it reads that app, and only its windows, whatever is in front of it.
pub fn inspect(max_elements: usize, target: Option<i32>) -> Result<Inspection, String> {
    let unknown = || {
        "Não consegui ver qual app está aberto, então não olhei a tela. Tente de novo com uma janela aberta.".to_string()
    };
    let windows = match target {
        Some(pid) => windows_of(pid),
        None => windows_on_screen(),
    };
    // With no window open, what the person sees is the desktop, which belongs to the Finder.
    let desktop = || {
        let finder = NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str("com.apple.finder"));
        finder.firstObject().map(|app| app.processIdentifier()).filter(|pid| *pid > 0)
    };
    let pid = target.or_else(|| target_pid(&windows)).or_else(desktop).ok_or_else(unknown)?;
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
        ask_for_pages(pid, ELECTRON, false);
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

    let focus = Some(&app)
        .filter(|_| max_elements > 0)
        .and_then(|app| app.attribute("AXFocusedUIElement"))
        .and_then(|e| Element::from_type(&e))
        .map(|e| {
            let at = frame(e.attribute("AXPosition").as_ref(), e.attribute("AXSize").as_ref());
            format!("{} {:?}", text(e.attribute("AXRole").as_ref()), at.map(|r| (r.x as i64, r.y as i64)))
        });
    let own_frame = window
        .as_ref()
        .filter(|_| max_elements > 0)
        .and_then(|w| frame(w.attribute("AXPosition").as_ref(), w.attribute("AXSize").as_ref()));
    let (elements, page, sheet) =
        window
            .filter(|_| max_elements > 0)
            .map(|w| read_window(w, max_elements, bundle_id == SYSTEM_SETTINGS))
            .unwrap_or_default();
    if max_elements > 0 && page.is_none() {
        if std::env::var_os("OPENDIVE_DIAG").is_some() {
            eprintln!("diag sem página em {bundle_id}: {} controles, janelas {}", elements.len(), children(app.attribute("AXWindows").as_ref()).len());
        }
        ask_for_pages(pid, if is_chromium(&bundle_id) { BROWSER } else { ELECTRON }, true);
    }
    Ok(Inspection {
        active_app,
        bundle_id,
        window_title,
        elements,
        page,
        windows: windows.into_iter().map(|w| w.window).collect(),
        focus,
        work_frame: sheet.or(own_frame),
    })
}

/// One node of the tree, read in one message.
pub(super) struct Node {
    pub(super) role: String,
    title: String,
    value: String,
    checked: Option<bool>,
    pub(super) bounds: Option<Rect>,
    pub(super) children: Vec<Element>,
}

pub(super) struct Reader(CFArray<CFString>);

impl Reader {
    pub(super) fn new() -> Self {
        let names = ["AXRole", "AXTitle", "AXDescription", "AXValue", "AXPosition", "AXSize", "AXChildren"]
            .map(CFString::new);
        Self(CFArray::from_CFTypes(&names))
    }

    pub(super) fn read(&self, element: &Element) -> Option<Node> {
        let values = element.attributes(&self.0)?;
        let at = |i: isize| values.get(i).map(|v| v.clone());
        Some(Node {
            role: text(at(0).as_ref()),
            title: [text(at(1).as_ref()), text(at(2).as_ref())]
                .into_iter()
                .find(|t| !t.is_empty())
                .unwrap_or_default(),
            value: text(at(3).as_ref()),
            checked: at(3).as_ref().and_then(is_on),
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
            checked: self.checked.filter(|_| ["AXCheckBox", "AXRadioButton"].contains(&self.role.as_str())),
            bounds,
        })
    }
}

/// The names of the sections are plain text inside the rows of a list. Called rows, they can be told
/// from the text of the window.
const SYSTEM_SETTINGS: &str = "com.apple.systempreferences";

fn read_window(window: Element, max_elements: usize, has_sections: bool) -> (Vec<UiElement>, Option<WebPage>, Option<Rect>) {
    let reader = Reader::new();
    let deadline = Instant::now() + TIME_LIMIT;
    let mut found = Vec::new();
    let mut page = None;
    let mut sheet = None;
    let mut queue = VecDeque::from([(window, false)]);
    let mut seen = 0;
    while let Some((element, in_list)) = queue.pop_front() {
        seen += 1;
        let limit = if page.is_some() || found.len() >= FEW_CONTROLS { deadline } else { deadline + MORE_TIME };
        if found.len() >= max_elements || seen > MAX_NODES || Instant::now() > limit {
            break;
        }
        let Some(node) = reader.read(&element) else { continue };
        if node.role == "AXWebArea" {
            // The first one is the tab in front. What is inside it is read apart.
            page.get_or_insert((element, node));
            continue;
        }
        if node.role == "AXSheet" {
            // Nothing else in the window answers while it is open, so its buttons come first.
            sheet = node.bounds.clone();
            found.clear();
            queue = node.children.into_iter().map(|c| (c, false)).collect();
            continue;
        }
        let mut control = node.control(found.len() + 1);
        if let Some(section) = control.as_mut().filter(|c| in_list && c.role == "AXStaticText") {
            section.role = "AXRow".to_string();
        }
        found.extend(control);
        let in_list = in_list || has_sections && node.role == "AXOutline";
        queue.extend(node.children.into_iter().take(60).map(|c| (c, in_list)));
    }
    let Some((element, node)) = page.filter(|_| sheet.is_none()) else { return (found, None, sheet) };
    found.truncate(BROWSER_CONTROLS.min(max_elements));
    let page = read_page(&reader, &element, node, &mut found, max_elements);
    (found, Some(page), None)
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
    let mut cut = false;
    while let Some(element) = stack.pop() {
        seen += 1;
        cut = Instant::now() > deadline;
        if cut || lines.is_full() || seen > PAGE_MAX_NODES {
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
    WebPage { text: lines.text, loading: loaded == Some(false), cut }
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
