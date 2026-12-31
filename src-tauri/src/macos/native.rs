use crate::macos::PlatformController;
use crate::models::{
    AgentAction, PermissionStatus, Rect, ScreenContext, UiElement, VisibleWindow,
};
use async_trait::async_trait;
use base64::Engine;
use chrono::Utc;
use core_foundation::base::TCFType;
use core_foundation::boolean::CFBoolean;
use core_foundation::dictionary::{CFDictionary, CFDictionaryRef};
use core_foundation::string::{CFString, CFStringRef};
use core_graphics::display::CGDisplay;
use core_graphics::event::{
    CGEvent, CGEventFlags, CGEventTapLocation, CGEventType, CGKeyCode, CGMouseButton,
    ScrollEventUnit,
};
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
use core_graphics::geometry::CGPoint;
use serde::Deserialize;
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;
use tokio::process::Command;

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    static kAXTrustedCheckOptionPrompt: CFStringRef;
    fn AXIsProcessTrusted() -> bool;
    fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> bool;
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
}

const BUNDLE_ID: &str = "dev.opendive.desktop";

pub struct MacOsController {
    /// Permissions already requested since the app opened.
    asked: Mutex<HashSet<String>>,
}

impl MacOsController {
    pub fn new() -> Self {
        Self {
            asked: Mutex::new(HashSet::new()),
        }
    }

    /// Asks macOS for the permission, which also puts the app in the list in System Settings.
    ///
    /// The local signature changes with every build, so a permission given to an older version
    /// still shows as on but is worth nothing, and macOS does not ask again while it is there.
    /// Clearing it first is safe: this only runs on the first request since the app opened, when
    /// the permission in the list, if any, did not work for this process.
    async fn ask(&self, permission: &str) {
        match permission {
            "screen_recording" if !self.can_see_screen() => {
                forget_permission("ScreenCapture").await;
                unsafe { CGRequestScreenCaptureAccess() };
            }
            "accessibility" if !unsafe { AXIsProcessTrusted() } => {
                forget_permission("Accessibility").await;
                ask_accessibility();
            }
            "automation" if !automation_works().await => {
                forget_permission("AppleEvents").await;
                automation_works().await;
            }
            _ => {}
        }
    }
}

fn ask_accessibility() {
    unsafe {
        let prompt = CFString::wrap_under_get_rule(kAXTrustedCheckOptionPrompt);
        let options = CFDictionary::from_CFType_pairs(&[(
            prompt.as_CFType(),
            CFBoolean::true_value().as_CFType(),
        )]);
        AXIsProcessTrustedWithOptions(options.as_concrete_TypeRef());
    }
}

/// The `.app` this process runs from. None under `tauri dev`, where permissions belong to the Terminal.
fn app_bundle() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let bundle = exe.ancestors().nth(3)?;
    (bundle.extension()? == "app").then(|| bundle.to_path_buf())
}

/// Clears this app's own entry only, and only when it is the installed app that is asking.
async fn forget_permission(service: &str) {
    if app_bundle().is_some() {
        let _ = Command::new("/usr/bin/tccutil")
            .args(["reset", service, BUNDLE_ID])
            .output()
            .await;
    }
}

/// macOS shows its own question the first time this runs.
async fn automation_works() -> bool {
    Command::new("/usr/bin/osascript")
        .args(["-e", "tell application \"System Events\" to get name of first process whose frontmost is true"])
        .output()
        .await
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[derive(Debug, Deserialize)]
struct JxaContextPayload {
    active_app: String,
    bundle_id: String,
    window_title: String,
    elements: Vec<JxaElement>,
    #[serde(default)]
    windows: Vec<VisibleWindow>,
}

#[derive(Debug, Deserialize)]
struct JxaElement {
    role: String,
    title: String,
    value: Option<String>,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

/// Without knowing which app is in front there is no privacy check, so there is no capture.
fn parse_inspection(success: bool, stdout: &[u8]) -> Result<JxaContextPayload, String> {
    serde_json::from_slice::<JxaContextPayload>(stdout)
        .ok()
        .filter(|p| success && !p.active_app.trim().is_empty())
        .ok_or_else(|| {
            "Não consegui ver qual app está aberto, então não olhei a tela. Confira as permissões de Acessibilidade e Automação.".to_string()
        })
}

const JXA_INSPECT_SCRIPT: &str = r#"
ObjC.import("CoreGraphics");
ObjC.import("Foundation");

function listWindows() {
  const out = [];
  try {
    const opts = $.kCGWindowListOptionOnScreenOnly | $.kCGWindowListExcludeDesktopElements;
    const list = ObjC.deepUnwrap(ObjC.castRefToObject($.CGWindowListCopyWindowInfo(opts, 0))) || [];
    for (let i = 0; i < list.length; i++) {
      const w = list[i];
      const app = String((w && w.kCGWindowOwnerName) || "");
      if (!app || Number(w.kCGWindowLayer) !== 0 || app.toLowerCase() === "opendive") continue;
      out.push({ app: app, title: String(w.kCGWindowName || "") });
    }
  } catch (e) {}
  return out;
}

function resolveTopTargetProcess(se) {
  let front = null;
  try { front = se.applicationProcesses.whose({ frontmost: true })[0]; } catch (e) {}
  if (front) {
    let fname = "";
    let fbundle = "";
    try { fname = String(front.name() || ""); } catch (e) {}
    try { fbundle = String(front.bundleIdentifier() || ""); } catch (e) {}
    const isSelf = fname.toLowerCase() === "opendive" || fbundle === "dev.opendive.desktop";
    if (!isSelf) {
      return front;
    }
  }

  // When OpenDive itself is frontmost (user clicked Executar inside OpenDive),
  // inspect WindowServer z-order (layer 0) to target the window immediately behind OpenDive.
  try {
    const opts = $.kCGWindowListOptionOnScreenOnly | $.kCGWindowListExcludeDesktopElements;
    const rawList = $.CGWindowListCopyWindowInfo(opts, 0);
    const list = ObjC.deepUnwrap(ObjC.castRefToObject(rawList)) || [];
    for (let i = 0; i < list.length; i++) {
      const w = list[i];
      if (!w || Number(w.kCGWindowLayer) !== 0) continue;
      const owner = String(w.kCGWindowOwnerName || "");
      const pid = Number(w.kCGWindowOwnerPID || 0);
      if (!owner || owner.toLowerCase() === "opendive" || owner === "Window Server") continue;
      if (pid > 0) {
        const matches = se.applicationProcesses.whose({ unixId: pid });
        if (matches && matches.length > 0) {
          return matches[0];
        }
      }
      const byName = se.applicationProcesses.whose({ name: owner });
      if (byName && byName.length > 0) {
        return byName[0];
      }
    }
  } catch (e) {}

  return front;
}

function run(argv) {
  const maxElements = argv.length > 0 ? parseInt(argv[0], 10) : 60;
  const se = Application("System Events");
  // Left empty on purpose: when the front app cannot be read, the capture must fail
  // instead of passing the privacy check as if it were the desktop.
  let activeApp = "";
  let bundleId = "";
  let windowTitle = "";
  const elements = [];

  try {
    const target = resolveTopTargetProcess(se);
    if (target) {
      activeApp = target.name() || "";
      try { bundleId = target.bundleIdentifier() || ""; } catch (e) {}
      const wins = target.windows();
      if (wins && wins.length > 0) {
        const win = wins[0];
        try { windowTitle = win.name() || ""; } catch (e) {}

        const interestingRoles = new Set([
          "AXButton", "AXTextField", "AXTextArea", "AXLink",
          "AXMenuItem", "AXCheckBox", "AXRadioButton", "AXPopUpButton",
          "AXTabButton", "AXComboBox", "AXStaticText", "AXSearchField"
        ]);

        const queue = [win];
        let visited = 0;
        while (queue.length > 0 && elements.length < maxElements && visited < 350) {
          const node = queue.shift();
          visited++;
          try {
            const role = node.role();
            if (interestingRoles.has(role)) {
              let title = "";
              let value = null;
              try { title = node.title() || node.description() || node.name() || ""; } catch (e) {}
              try {
                const rawVal = node.value();
                if (typeof rawVal === "string" && rawVal.length > 0 && rawVal.length <= 160) {
                  value = rawVal;
                }
              } catch (e) {}
              if (title || value) {
                const pos = node.position();
                const sz = node.size();
                if (pos && sz && sz[0] > 4 && sz[1] > 4) {
                  elements.push({
                    role: String(role),
                    title: String(title || value || "").slice(0, 120),
                    value: value ? String(value).slice(0, 120) : null,
                    x: Number(pos[0]),
                    y: Number(pos[1]),
                    width: Number(sz[0]),
                    height: Number(sz[1])
                  });
                }
              }
            }
            const children = node.uiElements();
            if (children && children.length > 0) {
              for (let i = 0; i < Math.min(children.length, 40); i++) {
                queue.push(children[i]);
              }
            }
          } catch (e) {}
        }
      }
    }
  } catch (e) {}

  return JSON.stringify({
    active_app: activeApp,
    bundle_id: bundleId,
    window_title: windowTitle,
    elements: elements,
    windows: listWindows()
  });
}
"#;

#[async_trait]
impl PlatformController for MacOsController {
    async fn check_permissions(&self) -> PermissionStatus {
        let accessibility = unsafe { AXIsProcessTrusted() };
        let screen_recording = self.can_see_screen();

        let automation_ok = automation_works().await;

        PermissionStatus {
            platform: "macOS".to_string(),
            is_native_macos: true,
            screen_recording,
            accessibility,
            automation_apple_events: automation_ok,
            microphone: true, // Prompted dynamically via AVFoundation / WebView getUserMedia
            emergency_shortcut: false, // Filled in by the check_permissions command
        }
    }

    fn can_see_screen(&self) -> bool {
        unsafe { CGPreflightScreenCaptureAccess() }
    }

    fn reopen_after_exit(&self) -> Result<(), String> {
        let bundle = app_bundle().ok_or("Feche o OpenDive e abra de novo.")?;
        // Waits for this process to end: two copies at once would fight over the shortcuts.
        std::process::Command::new("/bin/sh")
            .args([
                "-c",
                r#"while kill -0 "$1" 2>/dev/null; do sleep 0.1; done; exec /usr/bin/open "$2""#,
                "sh",
            ])
            .arg(std::process::id().to_string())
            .arg(bundle)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Não consegui reabrir sozinho. Feche o OpenDive e abra de novo. ({e})"))
    }

    async fn open_permission_pane(&self, permission: &str) -> Result<(), String> {
        let first_time = self.asked.lock().unwrap().insert(permission.to_string());
        if first_time {
            self.ask(permission).await;
        }

        let url = match permission {
            "screen_recording" => {
                "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture"
            }
            "accessibility" => {
                "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"
            }
            "automation" => {
                "x-apple.systempreferences:com.apple.preference.security?Privacy_Automation"
            }
            "microphone" => {
                "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone"
            }
            _ => "x-apple.systempreferences:com.apple.preference.security",
        };

        let status = Command::new("/usr/bin/open")
            .arg(url)
            .status()
            .await
            .map_err(|e| format!("Falha ao abrir Ajustes do Sistema: {e}"))?;

        if status.success() {
            Ok(())
        } else {
            Err("Não foi possível abrir o painel de privacidade do macOS.".to_string())
        }
    }

    async fn capture_context(
        &self,
        include_screenshot: bool,
        max_elements: usize,
    ) -> Result<ScreenContext, String> {
        let display = CGDisplay::main();
        let bounds = display.bounds();
        let screen_width = bounds.size.width.max(1.0) as u32;
        let screen_height = bounds.size.height.max(1.0) as u32;
        let pixel_w = display.pixels_wide().max(1) as f64;
        let scale_factor = (pixel_w / bounds.size.width.max(1.0)).clamp(1.0, 3.0);

        // 1. Inspect frontmost app & Accessibility Tree via JXA
        let jxa_out = Command::new("/usr/bin/osascript")
            .args(["-l", "JavaScript", "-e", JXA_INSPECT_SCRIPT, &max_elements.to_string()])
            .output()
            .await
            .map_err(|e| format!("Falha ao consultar Accessibility Tree: {e}"))?;

        let parsed = parse_inspection(jxa_out.status.success(), &jxa_out.stdout)?;

        let elements: Vec<UiElement> = parsed
            .elements
            .into_iter()
            .enumerate()
            .map(|(i, el)| UiElement {
                id: format!("ax-{}", i + 1),
                role: el.role,
                title: el.title,
                value: el.value,
                bounds: Rect {
                    x: el.x,
                    y: el.y,
                    width: el.width,
                    height: el.height,
                },
            })
            .collect();

        // 2. Capture compact JPEG screenshot silently via native screencapture
        let (screenshot_base64, screenshot_mime) = if include_screenshot {
            let tmp_path = std::env::temp_dir()
                .join(format!("opendive-capture-{}.jpg", uuid::Uuid::new_v4()));
            let cap_status = Command::new("/usr/sbin/screencapture")
                .args(["-x", "-t", "jpg", "-C"])
                .arg(&tmp_path)
                .status()
                .await;

            match cap_status {
                Ok(s) if s.success() => {
                    let data = fs::read(&tmp_path).ok();
                    let _ = fs::remove_file(&tmp_path);
                    match data {
                        Some(bytes) => (
                            Some(base64::engine::general_purpose::STANDARD.encode(bytes)),
                            Some("image/jpeg".to_string()),
                        ),
                        None => (None, None),
                    }
                }
                _ => {
                    let _ = fs::remove_file(&tmp_path);
                    (None, None)
                }
            }
        } else {
            (None, None)
        };

        Ok(ScreenContext {
            timestamp: Utc::now(),
            active_app: parsed.active_app,
            bundle_id: parsed.bundle_id,
            window_title: parsed.window_title,
            screen_width,
            screen_height,
            scale_factor,
            elements,
            visible_windows: parsed.windows,
            screenshot_base64,
            screenshot_mime,
        })
    }

    async fn execute_action(&self, action: &AgentAction) -> Result<String, String> {
        match action {
            AgentAction::Click {
                x,
                y,
                button,
                clicks,
                ..
            } => {
                perform_mouse_click(*x, *y, button, *clicks)?;
                Ok(format!("Clique executado em ({x:.0}, {y:.0})"))
            }
            AgentAction::TypeText { text, press_enter } => {
                // Use clipboard + Cmd+V to preserve full Unicode / Portuguese accents reliably on macOS
                let mut child = Command::new("/usr/bin/pbcopy")
                    .stdin(std::process::Stdio::piped())
                    .spawn()
                    .map_err(|e| format!("Falha ao iniciar pbcopy: {e}"))?;
                if let Some(mut stdin) = child.stdin.take() {
                    use tokio::io::AsyncWriteExt;
                    stdin
                        .write_all(text.as_bytes())
                        .await
                        .map_err(|e| format!("Falha ao escrever no clipboard: {e}"))?;
                }
                let _ = child.wait().await;
                perform_hotkey(&["cmd".to_string(), "v".to_string()])?;
                if *press_enter {
                    tokio::time::sleep(Duration::from_millis(45)).await;
                    perform_hotkey(&["enter".to_string()])?;
                }
                Ok(format!("Texto inserido ({} caracteres)", text.chars().count()))
            }
            AgentAction::PressHotkey { keys } => {
                perform_hotkey(keys)?;
                Ok(format!("Atalho executado: {}", keys.join("+")))
            }
            AgentAction::Scroll {
                x,
                y,
                delta_x,
                delta_y,
            } => {
                perform_scroll(*x, *y, *delta_x, *delta_y)?;
                Ok(format!("Scroll ({delta_x}, {delta_y}) em ({x:.0}, {y:.0})"))
            }
            AgentAction::OpenApp { app_name } => {
                let status = Command::new("/usr/bin/open")
                    .args(["-a", app_name])
                    .status()
                    .await
                    .map_err(|e| format!("Falha ao abrir app {app_name}: {e}"))?;
                if status.success() {
                    Ok(format!("Aplicativo '{app_name}' aberto/focado."))
                } else {
                    Err(format!("Não foi possível abrir o aplicativo '{app_name}'."))
                }
            }
            AgentAction::RunAppleScript { script, .. } => {
                let out = Command::new("/usr/bin/osascript")
                    .args(["-e", script])
                    .kill_on_drop(true)
                    .output()
                    .await
                    .map_err(|e| format!("Erro ao executar AppleScript: {e}"))?;
                if out.status.success() {
                    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    Ok(if stdout.is_empty() {
                        "AppleScript concluído com sucesso.".to_string()
                    } else {
                        stdout
                    })
                } else {
                    Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
                }
            }
            AgentAction::RunShell { command, .. } => {
                let out = tokio::time::timeout(
                    Duration::from_secs(20),
                    Command::new("/bin/zsh")
                        .args(["-lc", command])
                        .kill_on_drop(true)
                        .output(),
                )
                .await
                .map_err(|_| "Timeout ao executar comando no Terminal (20s).".to_string())?
                .map_err(|e| format!("Erro ao executar shell: {e}"))?;

                let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
                let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
                if out.status.success() {
                    Ok(if stdout.is_empty() {
                        "Comando concluído (exit 0).".to_string()
                    } else {
                        stdout.chars().take(1200).collect()
                    })
                } else {
                    Err(format!(
                        "Comando falhou ({}): {}",
                        out.status,
                        if stderr.is_empty() { stdout } else { stderr }
                    ))
                }
            }
            AgentAction::Wait { ms } => {
                tokio::time::sleep(Duration::from_millis((*ms).min(10_000))).await;
                Ok(format!("Aguardou {ms}ms."))
            }
            AgentAction::AnnotateOverlay { message, .. } => Ok(message.clone()),
            AgentAction::ClearOverlay => Ok("Overlay limpo.".to_string()),
            AgentAction::AskUser { question } => Ok(question.clone()),
            AgentAction::Done { summary } => Ok(summary.clone()),
        }
    }
}

fn ensure_accessibility_trusted() -> Result<(), String> {
    if unsafe { AXIsProcessTrusted() } {
        Ok(())
    } else {
        Err("Permissão de Acessibilidade pendente no macOS (Ajustes do Sistema > Privacidade e Segurança > Acessibilidade). Ative (ou remova e adicione novamente) o OpenDive para enviar cliques e atalhos.".to_string())
    }
}

fn perform_mouse_click(x: f64, y: f64, button: &str, clicks: u32) -> Result<(), String> {
    ensure_accessibility_trusted()?;
    let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState)
        .map_err(|_| "Não foi possível criar CGEventSource (verifique permissão de Acessibilidade).".to_string())?;
    let pt = CGPoint::new(x, y);

    let (down_type, up_type, mouse_btn) = if button.eq_ignore_ascii_case("right") {
        (
            CGEventType::RightMouseDown,
            CGEventType::RightMouseUp,
            CGMouseButton::Right,
        )
    } else {
        (
            CGEventType::LeftMouseDown,
            CGEventType::LeftMouseUp,
            CGMouseButton::Left,
        )
    };

    if let Ok(move_ev) = CGEvent::new_mouse_event(
        source.clone(),
        CGEventType::MouseMoved,
        pt,
        CGMouseButton::Left,
    ) {
        move_ev.post(CGEventTapLocation::HID);
    }

    for count in 1..=clicks.max(1) {
        let down = CGEvent::new_mouse_event(source.clone(), down_type, pt, mouse_btn)
            .map_err(|_| "Falha ao criar evento de mouse down.".to_string())?;
        down.set_integer_value_field(
            core_graphics::event::EventField::MOUSE_EVENT_CLICK_STATE,
            count as i64,
        );
        down.post(CGEventTapLocation::HID);

        let up = CGEvent::new_mouse_event(source.clone(), up_type, pt, mouse_btn)
            .map_err(|_| "Falha ao criar evento de mouse up.".to_string())?;
        up.set_integer_value_field(
            core_graphics::event::EventField::MOUSE_EVENT_CLICK_STATE,
            count as i64,
        );
        up.post(CGEventTapLocation::HID);
        std::thread::sleep(Duration::from_millis(35));
    }

    Ok(())
}

fn perform_scroll(x: f64, y: f64, delta_x: i32, delta_y: i32) -> Result<(), String> {
    ensure_accessibility_trusted()?;
    let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState)
        .map_err(|_| "Falha ao criar CGEventSource.".to_string())?;
    if let Ok(move_ev) = CGEvent::new_mouse_event(
        source.clone(),
        CGEventType::MouseMoved,
        CGPoint::new(x, y),
        CGMouseButton::Left,
    ) {
        move_ev.post(CGEventTapLocation::HID);
    }
    let scroll = CGEvent::new_scroll_event(source, ScrollEventUnit::PIXEL, 2, delta_y, delta_x, 0)
        .map_err(|_| "Falha ao criar evento de scroll.".to_string())?;
    scroll.post(CGEventTapLocation::HID);
    Ok(())
}

fn perform_hotkey(keys: &[String]) -> Result<(), String> {
    ensure_accessibility_trusted()?;
    let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState)
        .map_err(|_| "Falha ao criar CGEventSource.".to_string())?;

    let mut flags = CGEventFlags::empty();
    let mut main_keycode: Option<CGKeyCode> = None;

    for raw in keys {
        match raw.to_lowercase().as_str() {
            "cmd" | "command" | "meta" | "super" => flags |= CGEventFlags::CGEventFlagCommand,
            "shift" => flags |= CGEventFlags::CGEventFlagShift,
            "alt" | "option" | "opt" => flags |= CGEventFlags::CGEventFlagAlternate,
            "ctrl" | "control" => flags |= CGEventFlags::CGEventFlagControl,
            other => {
                main_keycode = map_macos_keycode(other);
            }
        }
    }

    let code = main_keycode
        .ok_or_else(|| format!("Tecla principal não reconhecida no atalho: {:?}", keys))?;

    let down = CGEvent::new_keyboard_event(source.clone(), code, true)
        .map_err(|_| "Falha ao criar keydown.".to_string())?;
    down.set_flags(flags);
    down.post(CGEventTapLocation::HID);

    let up = CGEvent::new_keyboard_event(source, code, false)
        .map_err(|_| "Falha ao criar keyup.".to_string())?;
    up.set_flags(flags);
    up.post(CGEventTapLocation::HID);

    Ok(())
}

fn map_macos_keycode(key: &str) -> Option<CGKeyCode> {
    Some(match key {
        "a" => 0, "s" => 1, "d" => 2, "f" => 3, "h" => 4, "g" => 5, "z" => 6, "x" => 7,
        "c" => 8, "v" => 9, "b" => 11, "q" => 12, "w" => 13, "e" => 14, "r" => 15,
        "y" => 16, "t" => 17, "1" => 18, "2" => 19, "3" => 20, "4" => 21, "6" => 22,
        "5" => 23, "=" => 24, "9" => 25, "7" => 26, "-" => 27, "8" => 28, "0" => 29,
        "]" => 30, "o" => 31, "u" => 32, "[" => 33, "i" => 34, "p" => 35,
        "enter" | "return" => 36, "l" => 37, "j" => 38, "k" => 40, "n" => 45, "m" => 46,
        "tab" => 48, "space" => 49, "backspace" | "delete" => 51, "esc" | "escape" => 53,
        "left" => 123, "right" => 124, "down" => 125, "up" => 126,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_to_look_when_the_front_app_is_unknown() {
        let empty = br#"{"active_app":"","bundle_id":"","window_title":"","elements":[]}"#;
        assert!(parse_inspection(true, empty).is_err());
        assert!(parse_inspection(true, b"").is_err());

        let finder = br#"{"active_app":"Finder","bundle_id":"com.apple.finder","window_title":"","elements":[],"windows":[{"app":"1Password","title":""}]}"#;
        assert!(parse_inspection(false, finder).is_err());
        assert_eq!(parse_inspection(true, finder).unwrap().windows.len(), 1);
    }
}
