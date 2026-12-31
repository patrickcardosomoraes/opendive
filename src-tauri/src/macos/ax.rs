//! Reads the front app and its controls straight from the macOS Accessibility API.
//!
//! The first version asked System Events through a script: one message between processes for every
//! property of every control. Here each control costs one message, and there is a time limit.

use crate::models::{Rect, UiElement, VisibleWindow};
use core_foundation::array::{CFArray, CFArrayRef};
use core_foundation::base::{CFType, CFTypeRef, TCFType};
use core_foundation::dictionary::{CFDictionary, CFDictionaryRef};
use core_foundation::number::CFNumber;
use core_foundation::string::{CFString, CFStringRef};
use core_graphics::geometry::{CGPoint, CGSize};
use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication, NSWorkspace};
use std::collections::VecDeque;
use std::ffi::c_void;
use std::time::{Duration, Instant};

type AXUIElementRef = CFTypeRef;

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXUIElementCreateApplication(pid: i32) -> AXUIElementRef;
    fn AXUIElementCopyAttributeValue(el: AXUIElementRef, name: CFStringRef, out: *mut CFTypeRef) -> i32;
    fn AXUIElementCopyMultipleAttributeValues(
        el: AXUIElementRef,
        names: CFArrayRef,
        options: u32,
        out: *mut CFArrayRef,
    ) -> i32;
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

const ROLES: [&str; 13] = [
    "AXButton", "AXTextField", "AXTextArea", "AXLink", "AXMenuItem", "AXCheckBox", "AXRadioButton",
    "AXPopUpButton", "AXTabButton", "AXComboBox", "AXStaticText", "AXSearchField", "AXMenuButton",
];

pub struct Inspection {
    pub active_app: String,
    pub bundle_id: String,
    pub window_title: String,
    pub elements: Vec<UiElement>,
    pub windows: Vec<VisibleWindow>,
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
    unsafe { AXUIElementSetMessagingTimeout(app.0.as_CFTypeRef(), 0.4) };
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

    Ok(Inspection {
        active_app,
        bundle_id,
        window_title,
        elements: window.map(|w| read_controls(w, max_elements)).unwrap_or_default(),
        windows: windows.into_iter().map(|w| w.window).collect(),
    })
}

fn read_controls(window: Element, max_elements: usize) -> Vec<UiElement> {
    let names: Vec<CFString> = [
        "AXRole", "AXTitle", "AXDescription", "AXValue", "AXPosition", "AXSize", "AXChildren",
    ]
    .iter()
    .map(|n| CFString::new(n))
    .collect();
    let names = CFArray::from_CFTypes(&names);

    let deadline = Instant::now() + TIME_LIMIT;
    let mut found = Vec::new();
    let mut queue = VecDeque::from([window]);
    let mut seen = 0;
    while let Some(node) = queue.pop_front() {
        seen += 1;
        if found.len() >= max_elements || seen > MAX_NODES || Instant::now() > deadline {
            break;
        }
        let Some(values) = node.attributes(&names) else { continue };
        let at = |i: isize| values.get(i).map(|v| v.clone());

        let role = text(at(0).as_ref());
        if ROLES.contains(&role.as_str()) {
            let value: String = text(at(3).as_ref()).chars().take(160).collect();
            let title = [text(at(1).as_ref()), text(at(2).as_ref())]
                .into_iter()
                .find(|t| !t.is_empty())
                .unwrap_or_else(|| value.clone());
            if let Some(bounds) = frame(at(4).as_ref(), at(5).as_ref()) {
                if !title.is_empty() && bounds.width > 4.0 && bounds.height > 4.0 {
                    found.push(UiElement {
                        id: format!("ax-{}", found.len() + 1),
                        role,
                        title: title.chars().take(120).collect(),
                        value: (!value.is_empty()).then_some(value),
                        bounds,
                    });
                }
            }
        }
        queue.extend(children(at(6).as_ref()).into_iter().take(60));
    }
    found
}
