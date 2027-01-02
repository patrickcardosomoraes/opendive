use crate::install;
use crate::macos::{behind, PlatformController, NEEDS_FRONT};
use crate::safety::BROWSERS;
use crate::models::{picture_side, AgentAction, PermissionStatus, ScreenContext};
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
use std::collections::HashSet;
use std::fs;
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

/// An app that does not answer must not hold the task.
const LOOK_LIMIT: std::time::Duration = std::time::Duration::from_secs(5);

pub struct MacOsController {
    /// Permissions already requested since the app opened.
    asked: Mutex<HashSet<String>>,
    /// The app of the task, while it runs behind what the person is using.
    spot: behind::Spot,
    /// The app of the last task, to show it if the person asks.
    last: Mutex<Option<i32>>,
}

/// An app that jumps to the front because of a click goes back for this long after it.
const JUMP: Duration = Duration::from_millis(3000);
/// One that is still starting takes longer.
const SLOW_JUMP: Duration = Duration::from_secs(9);

impl MacOsController {
    pub fn new() -> Self {
        if unsafe { AXIsProcessTrusted() } {
            std::thread::spawn(super::ax::ask_open_browsers);
        }
        Self {
            asked: Mutex::new(HashSet::new()),
            spot: Default::default(),
            last: Default::default(),
        }
    }

    /// The app of a task that is going on behind. None when the keyboard and the mouse may be used.
    fn hidden_target(&self) -> Option<i32> {
        self.spot.lock().unwrap().as_ref().filter(|p| !p.lent).map(|p| p.target)
    }

    fn target(&self) -> Option<i32> {
        self.spot.lock().unwrap().as_ref().map(|p| p.target).filter(|pid| behind::is_running(*pid))
    }

    /// Follows the app that has just been opened. Another app does not inherit the screen of the first.
    async fn follow(&self, file: Option<String>) {
        let Some(file) = file else { return };
        let Some(pid) = behind::running_as(&file).await else { return };
        if let Some(place) = self.spot.lock().unwrap().as_mut() {
            place.lent &= place.target == pid;
            place.field = place.field.filter(|_| place.target == pid);
            place.target = pid;
        }
    }

    async fn act_behind(&self, pid: i32, action: &AgentAction) -> Result<String, String> {
        ensure_accessibility_trusted()?;
        behind::expect_a_jump(&self.spot, JUMP);
        let gone = |e: tokio::task::JoinError| format!("A ação parou no meio: {e}");
        match action {
            AgentAction::Click { button, .. } if button.eq_ignore_ascii_case("right") => Err(NEEDS_FRONT.to_string()),
            AgentAction::Click { x, y, clicks, .. } => {
                let (x, y, clicks) = (*x, *y, *clicks);
                let mut done = tokio::task::spawn_blocking(move || behind::press(pid, x, y, clicks)).await.map_err(gone)?;
                if let Some(place) = self.spot.lock().unwrap().as_mut() {
                    place.field = done.as_ref().is_ok_and(|d| d == behind::FIELD_READY).then_some((x, y));
                    if done.as_ref().is_err_and(|e| e == behind::JUST_TEXT) && std::mem::replace(&mut place.refused_text, true) {
                        // The model insists: then only the mouse can tell.
                        done = Err(NEEDS_FRONT.to_string());
                    }
                }
                done
            }
            AgentAction::TypeText { text, press_enter } => {
                if let Some(keys) = keypad_codes(text).filter(|_| behind::is_app(pid, CALCULATOR)) {
                    let none = CGEventFlags::empty();
                    // Esc clears what was there.
                    let clear = text.contains(['+', '-', '*', '/']).then_some((53, none));
                    let pad = keys.into_iter().chain(press_enter.then_some(76)).map(|k| (k, CGEventFlags::CGEventFlagNumericPad));
                    let only_zeros = !text.contains(|c| ('1'..='9').contains(&c));
                    behind::type_codes(pid, clear.into_iter().chain(pad).collect(), only_zeros).await?;
                    return Ok(format!("Conta digitada ({} teclas), em segundo plano", text.chars().count()));
                }
                let last = self.spot.lock().unwrap().as_ref().and_then(|p| p.field);
                behind::write(pid, text.clone(), *press_enter, last).await
            }
            AgentAction::PressHotkey { keys } => {
                let (code, flags) = read_hotkey(keys)?;
                let letter = keys.last().map(|k| k.to_lowercase()).unwrap_or_default();
                tokio::task::spawn_blocking(move || behind::shortcut(pid, code, &letter, flags)).await.map_err(gone)?
            }
            AgentAction::Scroll { x, y, delta_x, delta_y } => behind::scroll(pid, *x, *y, *delta_x, *delta_y).await,
            _ => Err(NEEDS_FRONT.to_string()),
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

/// Clears this app's own entry only, and only when it is the installed app that is asking.
async fn forget_permission(service: &str) {
    if install::app_bundle().is_some() {
        let _ = Command::new("/usr/bin/tccutil")
            .args(["reset", service, BUNDLE_ID])
            .output()
            .await;
    }
}

#[async_trait]
impl PlatformController for MacOsController {
    async fn check_permissions(&self) -> PermissionStatus {
        let accessibility = unsafe { AXIsProcessTrusted() };
        let screen_recording = self.can_see_screen();

        PermissionStatus {
            platform: "macOS".to_string(),
            is_native_macos: true,
            screen_recording,
            accessibility,
            // Only scripts need it now, and macOS asks by itself the first time.
            automation_apple_events: true,
            microphone: true, // Prompted dynamically via AVFoundation / WebView getUserMedia
            emergency_shortcut: false, // Filled in by the check_permissions command
            outside_applications: false, // This one too
        }
    }

    fn watch_person(&self, tell: super::Acts) -> Result<super::Watching, String> {
        super::watch::start(tell)
    }

    fn can_see_screen(&self) -> bool {
        unsafe { CGPreflightScreenCaptureAccess() }
    }

    fn reopen_after_exit(&self) -> Result<(), String> {
        let bundle = install::app_bundle().ok_or("Feche o OpenDive e abra de novo.")?;
        install::open_after_exit(&bundle)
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

        let target = self.target();
        let reading = tokio::task::spawn_blocking(move || super::ax::inspect(max_elements, target));
        let seen = tokio::time::timeout(LOOK_LIMIT, reading)
            .await
            .map_err(|_| "O app da frente demorou demais para responder. Tente de novo.".to_string())?
            .map_err(|e| format!("Falha ao ler a tela: {e}"))??;

        let screenshot = if include_screenshot {
            let side = picture_side(screen_width, screen_height);
            match target {
                // Only the windows of the app where the task is: what the person is doing is not shown to the AI.
                Some(pid) => picture_of(pid, seen.work_frame.as_ref(), side).await,
                None => take_picture(side).await,
            }
        } else {
            None
        };

        Ok(ScreenContext {
            timestamp: Utc::now(),
            active_app: seen.active_app,
            bundle_id: seen.bundle_id,
            window_title: seen.window_title,
            screen_width,
            screen_height,
            scale_factor,
            elements: seen.elements,
            page: seen.page,
            visible_windows: seen.windows,
            focus: seen.focus,
            work_frame: seen.work_frame,
            behind: self.is_behind(),
            screenshot_mime: screenshot.as_ref().map(|_| "image/jpeg".to_string()),
            screenshot_base64: screenshot
                .map(|bytes| base64::engine::general_purpose::STANDARD.encode(bytes)),
        })
    }

    fn go_behind(&self) {
        behind::start(&self.spot);
    }

    fn come_back(&self) -> Option<String> {
        let left = behind::end(&self.spot);
        *self.last.lock().unwrap() = left;
        left.and_then(behind::name_of)
    }

    fn is_behind(&self) -> bool {
        self.hidden_target().is_some()
    }

    async fn borrow_screen(&self) -> Result<(), String> {
        let pid = self.hidden_target().ok_or("A tarefa não está em segundo plano.")?;
        if let Some(place) = self.spot.lock().unwrap().as_mut() {
            place.lent = true;
        }
        for attempt in 0..25 {
            if attempt % 8 == 0 {
                behind::bring(pid);
            }
            tokio::time::sleep(Duration::from_millis(60)).await;
            if behind::is_front(pid) {
                // The window inside the app takes the keyboard a moment later.
                tokio::time::sleep(Duration::from_millis(150)).await;
                return Ok(());
            }
        }
        if let Some(place) = self.spot.lock().unwrap().as_mut() {
            place.lent = false;
        }
        Err("Não consegui trazer o app para a frente. Clique nele e peça de novo.".to_string())
    }

    fn is_in_sight(&self, x: f64, y: f64) -> bool {
        let Some(pid) = self.target() else { return false };
        let shown = super::ax::windows_on_screen();
        shown.iter().find(|w| w.frame.as_ref().is_some_and(|f| super::ax::inside(f, x, y))).is_some_and(|w| w.pid == pid)
    }

    async fn show_last_app(&self) -> Result<(), String> {
        let pid = self.last.lock().unwrap().filter(|pid| behind::is_running(*pid)).ok_or("Esse app já foi fechado.")?;
        *self.spot.lock().unwrap() = None;
        behind::bring(pid);
        Ok(())
    }

    async fn execute_action(&self, action: &AgentAction) -> Result<String, String> {
        behind::diga(match action {
            AgentAction::Click { .. } => "ação: clique",
            AgentAction::TypeText { .. } => "ação: escrever",
            AgentAction::OpenApp { .. } => "ação: abrir app",
            _ => "ação: outra",
        });
        let on_the_app = matches!(
            action,
            AgentAction::Click { .. } | AgentAction::TypeText { .. } | AgentAction::PressHotkey { .. } | AgentAction::Scroll { .. }
        );
        // With the screen lent, what the person had copied stays theirs: no pasting.
        if let (AgentAction::TypeText { .. }, Some(pid)) = (action, self.target()) {
            return self.act_behind(pid, action).await;
        }
        if let Some(pid) = self.hidden_target().filter(|_| on_the_app) {
            if !behind::is_running(pid) {
                return Err("O app em que eu estava trabalhando foi fechado.".to_string());
            }
            return self.act_behind(pid, action).await;
        }
        let quietly = self.spot.lock().unwrap().is_some();
        if quietly {
            behind::expect_a_jump(&self.spot, if on_the_app { JUMP } else { SLOW_JUMP });
        }
        match action {
            AgentAction::Click {
                x,
                y,
                button,
                clicks,
                ..
            } => {
                ensure_accessibility_trusted()?;
                if *clicks <= 1 && !button.eq_ignore_ascii_case("right") {
                    let (x, y) = (*x, *y);
                    let pressed = tokio::task::spawn_blocking(move || super::ax::press_at(x, y)).await.ok().flatten();
                    match pressed {
                        Some(true) => return Ok(format!("Botão acionado em ({x:.0}, {y:.0})")),
                        Some(false) => return Err("Este botão está desativado agora.".to_string()),
                        None => {}
                    }
                }
                super::ax::bring_forward(*x, *y).await;
                perform_mouse_click(*x, *y, button, *clicks)?;
                Ok(format!("Clique executado em ({x:.0}, {y:.0})"))
            }
            AgentAction::TypeText { text, press_enter } => {
                super::ax::hand_over_focus().await?;
                // The Calculator takes keys, and not always a whole sum pasted at once.
                if let Some(keys) = keypad_codes(text).filter(|_| super::ax::front_bundle().as_deref() == Some(CALCULATOR)) {
                    if text.contains(['+', '-', '*', '/']) {
                        press_code(53, CGEventFlags::empty())?; // Esc clears what was there
                        tokio::time::sleep(Duration::from_millis(40)).await;
                    }
                    for code in keys.into_iter().chain(press_enter.then_some(76)) {
                        press_code(code, CGEventFlags::CGEventFlagNumericPad)?;
                        tokio::time::sleep(Duration::from_millis(18)).await;
                    }
                    return Ok(format!("Conta digitada ({} teclas)", text.chars().count()));
                }
                copy_text(text).await?;
                perform_hotkey(&["cmd".to_string(), "v".to_string()])?;
                if *press_enter {
                    tokio::time::sleep(Duration::from_millis(45)).await;
                    perform_hotkey(&["enter".to_string()])?;
                }
                Ok(format!("Texto inserido ({} caracteres)", text.chars().count()))
            }
            AgentAction::PressHotkey { keys } => {
                super::ax::hand_over_focus().await?;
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
                let name = crate::quick::app_file_name(app_name).unwrap_or(app_name);
                let mut file = name.to_string();
                let mut opened = quietly && behind::has_a_window(name) || open_with(&["-a", name], quietly).await;
                if !opened {
                    if let Some(path) = app_shown_as(app_name) {
                        opened = open_with(&[path.to_string_lossy().as_ref()], quietly).await;
                        file = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    }
                }
                if opened {
                    if quietly {
                        self.follow(Some(file)).await;
                    }
                    Ok(format!("Aplicativo '{app_name}' aberto/focado."))
                } else {
                    Err(format!("Não foi possível abrir o aplicativo '{app_name}'."))
                }
            }
            AgentAction::OpenUrl { url, app_name } => {
                let browser = app_name
                    .as_deref()
                    .and_then(|name| BROWSERS.iter().find(|b| b.eq_ignore_ascii_case(name)));
                if let Some(browser) = browser {
                    if open_with(&["-a", browser, url], quietly).await {
                        if quietly {
                            self.follow(Some(browser.to_string())).await;
                        }
                        return Ok(format!("Página aberta no {browser}."));
                    }
                }
                if open_with(&[url], quietly).await {
                    if quietly {
                        self.follow(behind::default_browser()).await;
                    }
                    Ok("Página aberta no navegador padrão.".to_string())
                } else {
                    Err("Não consegui abrir esta página.".to_string())
                }
            }
            AgentAction::Look => Ok(String::new()),
            AgentAction::RunAppleScript { script, .. } => {
                // The first time, macOS asks the person whether one app may control the other, and the script waits.
                let out = tokio::time::timeout(
                    SCRIPT_LIMIT,
                    Command::new("/usr/bin/osascript").args(["-e", script]).kill_on_drop(true).output(),
                )
                .await
                .map_err(|_| "O comando não respondeu em 60 segundos. Se o macOS perguntou se o OpenDive pode controlar o outro app, responda e peça de novo.".to_string())?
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
                        .env("LC_CTYPE", "UTF-8")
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

pub use super::ax::{keyboard_is_ours, wake_front_window};

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    static kCFURLLocalizedNameKey: CFStringRef;
    fn CFURLCopyResourcePropertyForKey(
        url: core_foundation::url::CFURLRef,
        key: CFStringRef,
        value: *mut core_foundation::base::CFTypeRef,
        error: *mut core_foundation::base::CFTypeRef,
    ) -> u8;
}

/// The app that the Finder shows with this name, in the language of the Mac.
fn app_shown_as(name: &str) -> Option<std::path::PathBuf> {
    let wanted = name.trim().to_lowercase();
    let shown = |path: &std::path::Path| -> Option<String> {
        let url = core_foundation::url::CFURL::from_path(path, true)?;
        let mut value: core_foundation::base::CFTypeRef = std::ptr::null();
        let found = unsafe {
            CFURLCopyResourcePropertyForKey(url.as_concrete_TypeRef(), kCFURLLocalizedNameKey, &mut value, std::ptr::null_mut())
        };
        if found == 0 || value.is_null() {
            return None;
        }
        Some(unsafe { CFString::wrap_under_create_rule(value as CFStringRef) }.to_string())
    };
    let mine = dirs::home_dir().unwrap_or_default().join("Applications");
    ["/Applications", "/System/Applications", "/System/Applications/Utilities", "/Applications/Utilities"]
        .iter()
        .map(std::path::PathBuf::from)
        .chain([mine])
        .filter_map(|folder| fs::read_dir(folder).ok())
        .flat_map(|entries| entries.flatten())
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "app"))
        .find(|path| {
            shown(path).is_some_and(|label| {
                let label = label.to_lowercase();
                label.strip_suffix(".app").unwrap_or(&label) == wanted
            })
        })
}

/// Main screen, no sound, no cursor. The full-size file only lives in a private temporary folder.
/// The address goes as one argument to `open`, never through a shell. `open` waits for the app to
/// start, which can take long the first time: after a while the task goes on and looks at the screen.
/// Quietly, the app opens behind what the person is using.
async fn open_with(args: &[&str], quietly: bool) -> bool {
    let mut open = Command::new("/usr/bin/open");
    open.args(quietly.then_some("-g")).args(args).stdin(std::process::Stdio::null()).kill_on_drop(false);
    match tokio::time::timeout(std::time::Duration::from_secs(6), open.output()).await {
        Ok(done) => done.is_ok_and(|o| o.status.success()),
        Err(_) => true,
    }
}

async fn take_picture(max_side: u32) -> Option<Vec<u8>> {
    let file = std::env::temp_dir().join(format!("opendive-capture-{}.jpg", uuid::Uuid::new_v4()));
    let taken = Command::new("/usr/sbin/screencapture")
        .args(["-x", "-m", "-t", "jpg"])
        .arg(&file)
        .kill_on_drop(true)
        .status()
        .await
        .is_ok_and(|s| s.success());
    let copy = file.clone();
    let picture = tokio::task::spawn_blocking(move || super::shot::shrink(&copy, max_side))
        .await
        .ok()
        .flatten();
    let _ = fs::remove_file(&file);
    if taken { picture } else { None }
}

/// The windows of one app in their places on an empty screen, so that a point in the picture is the same
/// point on the screen. It also works with another window over them.
async fn picture_of(pid: i32, frame: Option<&crate::models::Rect>, max_side: u32) -> Option<Vec<u8>> {
    let all = super::ax::windows_of(pid);
    let on_screen: HashSet<i32> = super::ax::windows_on_screen().into_iter().map(|w| w.number).collect();
    let near = |a: f64, b: f64| (a - b).abs() < 3.0;
    let is_it = |f: &crate::models::Rect| frame.is_some_and(|w| near(f.width, w.width) && near(f.height, w.height));
    // Front to back: the window of the task, and up to two others that may be a panel of it.
    let mut chosen: Vec<_> = all
        .iter()
        .filter_map(|w| w.frame.as_ref().map(|f| (w.number, f)))
        .filter(|(number, f)| f.width > 60.0 && f.height > 30.0 && (on_screen.contains(number) || is_it(f)))
        .take(3)
        .collect();
    if let (Some(at), false) = (frame, chosen.iter().any(|(_, f)| is_it(f))) {
        chosen.extend(all.iter().filter_map(|w| w.frame.as_ref().map(|f| (w.number, f))).find(|(_, f)| near(f.width, at.width)));
    }
    let mut pictures = Vec::new();
    for (number, place) in chosen.into_iter().rev() {
        let file = std::env::temp_dir().join(format!("opendive-capture-{}.png", uuid::Uuid::new_v4()));
        let taken = Command::new("/usr/sbin/screencapture")
            .args(["-x", "-o", &format!("-l{number}"), "-t", "png"])
            .arg(&file)
            .kill_on_drop(true)
            .status()
            .await
            .is_ok_and(|s| s.success());
        // A window set aside by Stage Manager is small there, and the app still says its real place.
        let place = frame.filter(|w| is_it(place) || !on_screen.contains(&number) && near(w.width, place.width)).unwrap_or(place);
        if let Ok(bytes) = fs::read(&file) {
            if taken {
                pictures.push((bytes, place.clone()));
            }
        }
        let _ = fs::remove_file(&file);
    }
    let screen = CGDisplay::main().bounds().size;
    tokio::task::spawn_blocking(move || super::shot::lay_out(&pictures, (screen.width, screen.height), max_side)).await.ok().flatten()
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
    let (code, flags) = read_hotkey(keys)?;
    press_code(code, flags)
}

fn read_hotkey(keys: &[String]) -> Result<(CGKeyCode, CGEventFlags), String> {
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
    Ok((code, flags))
}

/// The keys of a sum on the numeric keypad, the same on every keyboard. None when there is more in it.
fn keypad_codes(text: &str) -> Option<Vec<CGKeyCode>> {
    let code = |c: char| {
        Some(match c {
            '0'..='7' => 82 + c as CGKeyCode - '0' as CGKeyCode,
            '8' => 91,
            '9' => 92,
            '*' => 67,
            '+' => 69,
            '/' => 75,
            '-' => 78,
            _ => return None,
        })
    };
    let codes: Option<Vec<_>> = text.chars().filter(|c| *c != ' ').map(code).collect();
    codes.filter(|c| !c.is_empty())
}

fn press_code(code: CGKeyCode, flags: CGEventFlags) -> Result<(), String> {
    ensure_accessibility_trusted()?;
    let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState)
        .map_err(|_| "Falha ao criar CGEventSource.".to_string())?;
    let down = CGEvent::new_keyboard_event(source.clone(), code, true)
        .map_err(|_| "Falha ao criar keydown.".to_string())?;
    down.set_flags(flags);
    down.post(CGEventTapLocation::HID);

    let up = CGEvent::new_keyboard_event(source.clone(), code, false)
        .map_err(|_| "Falha ao criar keyup.".to_string())?;
    up.set_flags(flags);
    up.post(CGEventTapLocation::HID);

    // The last event says ⌘ was down, and macOS goes on believing it: the next clicks and letters
    // would arrive as ⌘ clicks and shortcuts. Only the release of the key itself ends it.
    for (flag, key) in [
        (CGEventFlags::CGEventFlagCommand, 55),
        (CGEventFlags::CGEventFlagShift, 56),
        (CGEventFlags::CGEventFlagAlternate, 58),
        (CGEventFlags::CGEventFlagControl, 59),
    ] {
        if flags.contains(flag) {
            let release = CGEvent::new_keyboard_event(source.clone(), key, false)
                .map_err(|_| "Falha ao soltar a tecla do atalho.".to_string())?;
            release.set_flags(CGEventFlags::empty());
            release.post(CGEventTapLocation::HID);
        }
    }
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

const CALCULATOR: &str = "com.apple.calculator";
const SCRIPT_LIMIT: Duration = Duration::from_secs(60);

/// A clipboard tool that reads and writes UTF-8. An app opened from the Finder has no language set, and
/// then these tools use the old Mac encoding. Real case, Jan 1: "versão" was pasted as "vers√£o".
fn clipboard(tool: &str) -> Command {
    let mut command = Command::new(tool);
    command.env("LC_ALL", "en_US.UTF-8");
    command
}

/// Typing goes through the clipboard and Cmd+V, so that accents do not depend on the keyboard.
async fn copy_text(text: &str) -> Result<(), String> {
    use tokio::io::AsyncWriteExt;
    let failed = |e: std::io::Error| format!("Não consegui copiar o texto para escrever: {e}");
    let mut child = clipboard("/usr/bin/pbcopy").stdin(std::process::Stdio::piped()).spawn().map_err(failed)?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(text.as_bytes()).await.map_err(failed)?;
    }
    match child.wait().await.map_err(failed)? {
        status if status.success() => Ok(()),
        status => Err(format!("Não consegui copiar o texto para escrever ({status}).")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    /// On the build machine: `cargo test types_accents -- --ignored`, in an environment with no language.
    #[tokio::test]
    #[ignore]
    async fn types_accents_without_a_language_set() {
        assert!(["LANG", "LC_ALL", "LC_CTYPE"].iter().all(|name| std::env::var_os(name).is_none()), "run it with env -u");
        let text = "versão 1.7.0, coração, às 10h, “aspas” e ação 🙂";
        copy_text(text).await.unwrap();
        let out = clipboard("/usr/bin/pbpaste").output().await.unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout), text);
    }

    /// How long a small script takes in another app, without the person in the way.
    #[tokio::test]
    #[ignore]
    async fn measures_a_script() {
        let mac = MacOsController::new();
        for script in ["tell application \"TextEdit\" to make new document", "tell application \"TextEdit\" to set text of front document to \"versão\""] {
            let start = Instant::now();
            let result = mac.execute_action(&AgentAction::RunAppleScript { script: script.into(), summary: String::new() }).await;
            println!("== script: {} ms, {result:?}", start.elapsed().as_millis());
        }
    }

    /// Run by hand or on the build machine: `cargo test measures_the_screen -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn measures_the_screen() {
        let mac = MacOsController::new();
        println!("tela liberada: {}, acessibilidade: {}", mac.can_see_screen(), unsafe { AXIsProcessTrusted() });
        for with_picture in [false, true] {
            for _ in 0..4 {
                let start = Instant::now();
                match mac.capture_context(with_picture, 45).await {
                    Ok(seen) => println!(
                        "imagem={with_picture} {} ms, app={}, controles={}, imagem={} KB",
                        start.elapsed().as_millis(),
                        seen.active_app,
                        seen.elements.len(),
                        seen.screenshot_base64.map_or(0, |b| b.len() * 3 / 4096),
                    ),
                    Err(err) => println!("imagem={with_picture} erro: {err}"),
                }
            }
        }
    }

    /// What Jev would receive from System Settings, which has no buttons in its sidebar.
    #[tokio::test]
    #[ignore]
    async fn sees_the_sections_of_system_settings() {
        let mac = MacOsController::new();
        for _ in 0..3 {
            let start = Instant::now();
            let seen = mac.capture_context(false, 45).await.unwrap();
            println!("== Ajustes: {} controles em {} ms", seen.elements.len(), start.elapsed().as_millis());
        }
        let seen = mac.capture_context(false, 45).await.unwrap();
        let sections: Vec<&str> = seen.elements.iter().filter(|e| e.role == "AXRow").map(|e| e.title.as_str()).collect();
        println!("== Ajustes: app={}, lista={sections:?}", seen.active_app);
        println!("== Jev receberia: {:?}", crate::providers::jev::buttons_of(&seen).iter().map(|b| b.title.as_str()).collect::<Vec<_>>());
        assert!(sections.contains(&"General"), "the sidebar was not read");
    }

    /// The whole path of a plain request on a real Mac, from the message to the page on screen.
    #[tokio::test]
    #[ignore]
    async fn measures_a_plain_search() {
        use crate::agent::AgentRuntime;
        use crate::config::ConfigStore;
        use crate::models::{AppConfig, SessionEvent};
        use crate::providers::MultiLlmRouter;
        use crate::safety::{AuditLogger, KillSwitch};
        let dir = tempfile::tempdir().unwrap();
        let router = MultiLlmRouter::new(ConfigStore::new(dir.path().to_path_buf()), Default::default(), std::sync::Arc::new(crate::providers::jev::Jev::new(Default::default())));
        let runtime = AgentRuntime::new(
            std::sync::Arc::new(MacOsController::new()),
            std::sync::Arc::new(router),
            AuditLogger::new(dir.path().join("audit.jsonl")),
            KillSwitch::new(),
            Default::default(),
        );
        for _ in 0..3 {
            let start = Instant::now();
            let result = runtime
                .run_goal(AppConfig::default(), "Abra o Safari e pesquise a previsão do tempo".into(), |ev| {
                    if let SessionEvent::Executed { .. } = ev {
                        println!("busca aberta em {} ms", start.elapsed().as_millis());
                    }
                })
                .await;
            println!("tarefa: {} ms, {result:?}", start.elapsed().as_millis());
            tokio::time::sleep(std::time::Duration::from_secs(3)).await;
            println!("na frente: {:?}", MacOsController::new().capture_context(false, 5).await.map(|c| (c.active_app, c.window_title)));
        }
    }

    /// Opens two pages in a row in each browser and prints what the model would get after each one.
    #[tokio::test]
    #[ignore]
    async fn reads_pages_in_each_browser() {
        use crate::agent::AgentRuntime;
        use crate::models::{AppConfig, ModelPlan};
        use crate::providers::{ModelPlanner, PlanRequest};
        use crate::safety::{AuditLogger, KillSwitch};

        struct Script(&'static str, std::sync::Mutex<Option<Instant>>);
        #[async_trait]
        impl ModelPlanner for Script {
            async fn plan_next_action(
                &self,
                _config: &AppConfig,
                request: PlanRequest<'_>,
                _on_say: tokio::sync::mpsc::UnboundedSender<String>,
            ) -> Result<(ModelPlan, String), String> {
                let places = ["Guarulhos", "Curitiba", "Campinas"];
                let turn = request.step as usize - 1;
                if turn > 0 {
                    let text = request.context.page.as_ref().map(|p| p.text.as_str()).unwrap_or_default();
                    let started = self.1.lock().unwrap().take().unwrap();
                    println!(
                        "{} {}: {} ms, certo={}, texto={} letras, controles={}, imagem={}, titulo={:?}, inicio={:?}",
                        self.0, places[turn - 1], started.elapsed().as_millis(), text.contains(places[turn - 1]),
                        text.len(), request.context.elements.len(), request.context.screenshot_base64.is_some(),
                        request.context.window_title, text.chars().take(160).collect::<String>(),
                    );
                }
                *self.1.lock().unwrap() = Some(Instant::now());
                println!("{}: rodada {}", self.0, turn + 1);
                let actions = places.get(turn).map(|place| AgentAction::OpenUrl {
                    // The last one is the kind of page that took 8 to 13 s on a real Mac.
                    url: if *place == "Campinas" {
                        "https://www.google.com/search?q=previsão+do+tempo+Campinas+sábado+2+janeiro".into()
                    } else {
                        format!("https://pt.wikipedia.org/wiki/{place}")
                    },
                    app_name: Some(self.0.into()),
                });
                Ok((ModelPlan { done: actions.is_none(), actions: actions.into_iter().collect(), ..Default::default() }, "Roteiro".into()))
            }
        }

        // One at a time: without a window of its own, the test only knows the app that was in front at the start.
        let browser: &'static str = if std::env::var("BROWSER").is_ok_and(|b| b.contains("Chrome")) { "Google Chrome" } else { "Safari" };
        {
            let dir = tempfile::tempdir().unwrap();
            let runtime = AgentRuntime::new(
                std::sync::Arc::new(MacOsController::new()),
                std::sync::Arc::new(Script(browser, Default::default())),
                AuditLogger::new(dir.path().join("audit.jsonl")),
                KillSwitch::new(),
                Default::default(),
            );
            println!("{browser}: {:?}", runtime.run_goal(AppConfig::default(), "Leia as páginas".into(), |_| {}).await);
            for line in std::fs::read_to_string(dir.path().join("audit.jsonl")).unwrap_or_default().lines() {
                let entry: serde_json::Value = serde_json::from_str(line).unwrap_or_default();
                if entry["outcome"] == "page_read" {
                    println!("{browser}: {} em {} ms", entry["summary"], entry["timing"]["lookMs"]);
                }
            }
        }
    }

    /// The task that failed on a real Mac: closing a document without saving, by the button of the
    /// panel. TextEdit has to be in front when it starts.
    #[tokio::test]
    #[ignore]
    async fn closes_a_document_without_saving() {
        use crate::agent::{AgentRuntime, ApprovalMap};
        use crate::models::{AppConfig, ModelPlan, SessionEvent};
        use crate::providers::{ModelPlanner, PlanRequest};
        use crate::safety::{AuditLogger, KillSwitch};

        struct Closer;
        #[async_trait]
        impl ModelPlanner for Closer {
            async fn plan_next_action(
                &self,
                _config: &AppConfig,
                request: PlanRequest<'_>,
                _on_say: tokio::sync::mpsc::UnboundedSender<String>,
            ) -> Result<(ModelPlan, String), String> {
                let context = request.context;
                let names: Vec<_> = context.elements.iter().map(|e| e.title.as_str()).collect();
                println!("rodada {}: janela={:?} area={:?} controles={names:?}", request.step, context.window_title, context.work_frame);
                println!("  historico: {:?}", request.history.last());
                let keys = |keys: &[&str]| AgentAction::PressHotkey { keys: keys.iter().map(|k| k.to_string()).collect() };
                let discard = context.elements.iter().find(|e| ["Delete", "Don\u{2019}t Save", "Don't Save", "Apagar"].contains(&e.title.as_str()));
                let actions = match request.step {
                    1 => vec![keys(&["cmd", "n"]), AgentAction::TypeText { text: "Teste do OpenDive".into(), press_enter: false }],
                    2 => vec![keys(&["cmd", "w"])],
                    _ => discard
                        .map(|e| AgentAction::Click {
                            x: e.bounds.x + e.bounds.width / 2.0,
                            y: e.bounds.y + e.bounds.height / 2.0,
                            button: "left".into(),
                            clicks: 1,
                            target_label: Some(e.title.clone()),
                        })
                        .into_iter()
                        .collect(),
                };
                Ok((ModelPlan { done: request.step >= 4, actions, ..Default::default() }, "Roteiro".into()))
            }
        }

        let dir = tempfile::tempdir().unwrap();
        let approvals: ApprovalMap = Default::default();
        let runtime = AgentRuntime::new(
            std::sync::Arc::new(MacOsController::new()),
            std::sync::Arc::new(Closer),
            AuditLogger::new(dir.path().join("audit.jsonl")),
            KillSwitch::new(),
            approvals.clone(),
        );
        let result = runtime
            .run_goal(AppConfig::default(), "Escreva e feche sem salvar".into(), |ev| match ev {
                SessionEvent::ApprovalNeeded { request } => {
                    println!("  pediu o sim: {}", request.action_summary);
                    let map = approvals.clone();
                    tokio::spawn(async move {
                        if let Some(yes) = map.lock().await.remove(&request.request_id) {
                            let _ = yes.send(true);
                        }
                    });
                }
                SessionEvent::Executed { action_summary, output, .. } => println!("  feito: {action_summary} -> {output}"),
                SessionEvent::Failed { message, .. } => println!("  falhou: {message}"),
                _ => {}
            })
            .await;
        println!("fim: {result:?}");
    }

    /// The three everyday tasks that run without the AI, from the request to the end told to the person.
    /// APP says which one. It has to be in front before: without the main loop of an app, this
    /// process never hears that another one came to the front.
    #[tokio::test]
    #[ignore]
    async fn everyday_tasks_without_the_ai() {
        use crate::agent::{AgentRuntime, ApprovalMap};
        use crate::models::{AppConfig, ModelPlan, SessionEvent, Turn};
        use crate::providers::{ModelPlanner, PlanRequest};
        use crate::safety::{AuditLogger, KillSwitch};

        struct Nobody;
        #[async_trait]
        impl ModelPlanner for Nobody {
            async fn plan_next_action(
                &self,
                _config: &AppConfig,
                request: PlanRequest<'_>,
                _on_say: tokio::sync::mpsc::UnboundedSender<String>,
            ) -> Result<(ModelPlan, String), String> {
                let context = request.context;
                println!("  chamou a IA: app={} ({}) janela={:?}", context.active_app, context.bundle_id, context.window_title);
                for e in &context.elements {
                    println!("    {} {:?} {:?}", e.role, e.title, e.value);
                }
                Err(format!("precisou da IA: {:?}", request.history))
            }
        }

        let mut ends = Vec::new();
        let goals: &[&str] = if std::env::var("APP").is_ok_and(|app| app == "Calculator") {
            &["Abra a Calculadora e calcule 128x47", "Abra a Calculadora e calcule 144 dividido por 12"]
        } else {
            &["Abra o Editor de Texto e escreva num documento novo: Teste do OpenDive. Não salve.", "Feche sem salvar"]
        };
        for goal in goals.iter().copied() {
            let dir = tempfile::tempdir().unwrap();
            let approvals: ApprovalMap = Default::default();
            let before = Turn { from_user: true, text: "Abra o Editor de Texto".into() };
            let runtime = AgentRuntime::new(
                std::sync::Arc::new(MacOsController::new()),
                std::sync::Arc::new(Nobody),
                AuditLogger::new(dir.path().join("audit.jsonl")),
                KillSwitch::new(),
                approvals.clone(),
            )
            .in_conversation(vec![before], Default::default());
            let start = std::time::Instant::now();
            let end = runtime
                .run_goal(AppConfig::default(), goal.into(), |ev| match ev {
                    SessionEvent::ApprovalNeeded { request } => {
                        println!("  pediu o sim: {} / {} / {:?} / {:?}", request.action_summary, request.app, request.object, request.asked_on_screen);
                        let map = approvals.clone();
                        tokio::spawn(async move {
                            if let Some(yes) = map.lock().await.remove(&request.request_id) {
                                let _ = yes.send(true);
                            }
                        });
                    }
                    SessionEvent::Executed { action_summary, output, .. } => println!("  {} ms: {action_summary}: {output}", start.elapsed().as_millis()),
                    SessionEvent::Failed { message, .. } => println!("  falhou: {message}"),
                    _ => {}
                })
                .await;
            println!("{goal}: {} ms, {end:?}", start.elapsed().as_millis());
            ends.push(end);
        }
        assert!(ends.iter().all(Result::is_ok), "{ends:?}");
    }

    #[test]
    fn a_sum_goes_by_the_numeric_keypad() {
        assert_eq!(keypad_codes("128*47"), Some(vec![83, 84, 91, 67, 86, 89]));
        assert_eq!(keypad_codes("total 5"), None);
    }

    #[test]
    fn finds_an_app_by_the_name_the_mac_shows() {
        assert!(app_shown_as("textedit").is_some_and(|path| path.ends_with("TextEdit.app")));
        assert_eq!(app_shown_as("Um app que não existe"), None);
    }
}
