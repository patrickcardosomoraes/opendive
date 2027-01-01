//! Keeps the bar where the person can reach it, whatever happens to the screens.

use crate::sheet::Sheet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, Monitor, WebviewWindow};

/// Space between the bar and the edge of the screen when it comes back.
const EDGE: f64 = 8.0;
/// With less than this in sight there is nothing to click or drag.
const IN_SIGHT: (f64, f64) = (110.0, 26.0);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Where to put a bar that no screen shows. The first screen is the main one.
pub fn back_in_sight(bar: Area, screens: &[Area]) -> Option<(f64, f64)> {
    let shows = |s: &Area| {
        let width = (bar.x + bar.width).min(s.x + s.width) - bar.x.max(s.x);
        let height = (bar.y + bar.height).min(s.y + s.height) - bar.y.max(s.y);
        width >= IN_SIGHT.0 && height >= IN_SIGHT.1
    };
    let main = screens.first()?;
    if screens.iter().any(shows) {
        return None;
    }
    let inside = |at: f64, size: f64, start: f64, room: f64| {
        // Taller than the screen: the top wins, with the button that closes it.
        at.min(start + room - EDGE - size).max(start + EDGE)
    };
    Some((
        inside(bar.x, bar.width, main.x, main.width),
        inside(bar.y, bar.height, main.y, main.height),
    ))
}

fn area_of(monitor: &Monitor) -> Area {
    let scale = monitor.scale_factor();
    let work = monitor.work_area();
    let (at, size) = (work.position.to_logical::<f64>(scale), work.size.to_logical::<f64>(scale));
    Area { x: at.x, y: at.y, width: size.width, height: size.height }
}

/// Where the window has to go for a screen to show the bar. Nothing when one already does.
fn way_back(window: &WebviewWindow) -> Option<(f64, f64)> {
    let sheet = window.state::<Sheet>();
    if sheet.is_held() {
        return None;
    }
    let (Ok(at), Ok(size), Ok(scale)) = (window.outer_position(), window.outer_size(), window.scale_factor()) else {
        return None;
    };
    let main = window.primary_monitor().ok().flatten();
    let others = window.available_monitors().unwrap_or_default();
    let screens: Vec<Area> = main.iter().chain(&others).map(area_of).collect();
    let (at, size) = (at.to_logical::<f64>(scale), size.to_logical::<f64>(scale));
    let bar = sheet.bar_on_screen(Area { x: at.x, y: at.y, width: size.width, height: size.height });
    back_in_sight(bar, &screens).map(|(x, y)| (at.x + x - bar.x, at.y + y - bar.y))
}

/// Only on the main thread. Does nothing while a screen shows the bar.
fn keep_in_sight(window: &WebviewWindow) {
    if let Some((x, y)) = way_back(window) {
        move_to(window, x, y);
    }
}

/// Only on the main thread.
fn move_to(window: &WebviewWindow, x: f64, y: f64) {
    #[cfg(target_os = "macos")]
    if let Ok(ns) = window.ns_window() {
        unsafe { crate::macos::glass::move_to(ns, x, y) };
    }
    #[cfg(not(target_os = "macos"))]
    let _ = window.set_position(tauri::LogicalPosition::new(x, y));
}

/// Size and place together, only on the main thread. The page already chose a place inside a screen.
/// Checking it here would be wrong: what is drawn is only known again after the page moves too.
pub fn place(window: &WebviewWindow, at: Option<(f64, f64)>, size: (f64, f64), fade: bool) {
    #[cfg(target_os = "macos")]
    if let (Some((x, y)), Ok(ns)) = (at, window.ns_window()) {
        unsafe { crate::macos::glass::place(ns, x, y, size.0, size.1, fade) };
        return;
    }
    let _ = fade;
    let _ = window.set_size(tauri::LogicalSize::new(size.0, size.1));
    if let Some((x, y)) = at {
        let _ = window.set_position(tauri::LogicalPosition::new(x, y));
    }
}

/// How far the mouse goes before it counts as a drag and not as a click.
#[cfg(target_os = "macos")]
const A_CLICK: f64 = 3.0;

/// Carries the bar with the mouse until the person releases it, and says how far it went. `None`
/// means it was only a click. The bar is moved here and not by macOS, which does not say when it
/// was released.
#[cfg(target_os = "macos")]
pub async fn drag(window: &WebviewWindow) -> tauri::Result<Option<(f64, f64)>> {
    use crate::macos::glass;
    let start = window.outer_position()?.to_logical::<f64>(window.scale_factor()?);
    let Some(from) = glass::mouse() else { return Ok(None) };
    window.state::<Sheet>().hold(true);
    let mut went = None;
    while glass::holds_the_button() {
        if let Some(now) = glass::mouse() {
            let (dx, dy) = (now.0 - from.0, now.1 - from.1);
            if went.is_some() || dx.hypot(dy) > A_CLICK {
                went = Some((dx, dy));
                let held = window.clone();
                window.run_on_main_thread(move || move_to(&held, start.x + dx, start.y + dy))?;
            }
        }
        tokio::time::sleep(std::time::Duration::from_millis(8)).await;
    }
    window.state::<Sheet>().hold(false);
    if went.is_none() {
        // The page took the press for itself, so macOS may leave the keyboard with the other app, and
        // what the person types next would land there.
        take_keyboard(window);
    }
    Ok(went)
}

/// The keyboard goes to the page: the window alone could have it and still lose what is typed.
fn take_keyboard(window: &WebviewWindow) {
    #[cfg(target_os = "macos")]
    {
        let bar = window.clone();
        let _ = window.run_on_main_thread(move || {
            if let Ok(ns) = bar.ns_window() {
                unsafe { crate::macos::panel::take_keyboard(ns) };
            }
        });
    }
    #[cfg(not(target_os = "macos"))]
    let _ = window.set_focus();
    let page: &tauri::Webview = window.as_ref();
    let _ = page.set_focus();
}

/// What is typed next goes to the app in front, and not to the bar. Ends when macOS says so.
pub async fn give_keyboard(window: WebviewWindow) {
    #[cfg(target_os = "macos")]
    {
        let (done, wait) = tokio::sync::oneshot::channel();
        let bar = window.clone();
        let asked = window.run_on_main_thread(move || {
            let gave = bar.ns_window().is_ok_and(|ns| unsafe { crate::macos::panel::give_keyboard(ns) });
            let _ = done.send(gave);
        });
        if asked.is_err() || !wait.await.unwrap_or(false) {
            return;
        }
        for _ in 0..25 {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            if !crate::macos::native::keyboard_is_ours() {
                return;
            }
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = window;
}

/// In the simulator the system carries the bar, and one that stopped moving counts as released.
#[cfg(not(target_os = "macos"))]
pub async fn drag(window: &WebviewWindow) -> tauri::Result<Option<(f64, f64)>> {
    let start = window.outer_position()?;
    window.state::<Sheet>().hold(true);
    window.start_dragging()?;
    let mut last = start;
    let mut still = 0;
    // The new place is only known some time after the release.
    while still < 30 {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        let now = window.outer_position()?;
        still = if now == last { still + 1 } else { 0 };
        last = now;
    }
    window.state::<Sheet>().hold(false);
    let scale = window.scale_factor()?;
    let went = (f64::from(last.x - start.x) / scale, f64::from(last.y - start.y) / scale);
    Ok((last != start).then_some(went))
}

/// Lets the mouse through wherever nothing is drawn, so the empty part of the window does not exist
/// for the person. macOS only does this for a whole window, so it follows the mouse.
#[cfg(target_os = "macos")]
pub fn watch_mouse(app: AppHandle) {
    use crate::macos::glass;
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_millis(30)).await;
            let handle = app.clone();
            let looked = app.run_on_main_thread(move || {
                let Some(window) = handle.get_webview_window("main").filter(|w| w.is_visible().unwrap_or(false)) else {
                    return;
                };
                let sheet = window.state::<Sheet>();
                // In the middle of a press, a selection may leave the bar and still belongs to it.
                if sheet.is_held() || (glass::holds_the_button() && !sheet.is_passing()) {
                    return;
                }
                let (Ok(ns), Ok(at), Ok(scale)) = (window.ns_window(), window.outer_position(), window.scale_factor())
                else {
                    return;
                };
                let at = at.to_logical::<f64>(scale);
                let takes = glass::mouse().map_or(true, |(x, y)| sheet.takes_mouse_at(x - at.x, y - at.y));
                unsafe { glass::let_mouse_through(ns, !takes) };
            });
            if looked.is_err() {
                return;
            }
        }
    });
}

/// Shows the bar and makes sure it is on a screen.
pub fn show(window: &WebviewWindow) {
    let _ = window.show();
    let _ = window.unminimize();
    keep_in_sight(window);
    take_keyboard(window);
}

/// Something needs an answer and the bar was hidden. The keyboard stays with the app in front.
pub async fn appear(window: WebviewWindow) {
    if window.is_visible().unwrap_or(false) {
        return;
    }
    let _ = window.show();
    keep_in_sight(&window);
    give_keyboard(window).await;
}

/// macOS does not tell the app that a screen was unplugged, so it looks from time to time.
pub fn watch(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        // Only twice in a row is it really gone: once can be the middle of a move.
        let missed = Arc::new(AtomicBool::new(false));
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(3)).await;
            let (handle, missed) = (app.clone(), missed.clone());
            let looked = app.run_on_main_thread(move || {
                let Some(window) = handle.get_webview_window("main").filter(|w| w.is_visible().unwrap_or(false)) else {
                    return;
                };
                let back = way_back(&window);
                if let (true, Some((x, y))) = (missed.swap(back.is_some(), Ordering::SeqCst), back) {
                    move_to(&window, x, y);
                    // The notes may now have to open to the other side, and only the page decides that.
                    let _ = window.emit("opendive://bar-rescued", ());
                }
            });
            if looked.is_err() {
                return;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const MACBOOK: Area = Area { x: 0.0, y: 33.0, width: 1470.0, height: 853.0 };
    const EXTERNAL_BELOW: Area = Area { x: 0.0, y: 956.0, width: 1920.0, height: 1080.0 };

    fn bar(x: f64, y: f64) -> Area {
        Area { x, y, width: 206.0, height: 40.0 }
    }

    /// Real case, Dec 31: the bar at (773, 1110) on a screen of 1470 x 956.
    #[test]
    fn comes_back_when_the_screen_it_was_on_is_gone() {
        let lost = bar(773.0, 1110.0);
        assert_eq!(back_in_sight(lost, &[MACBOOK, MACBOOK, EXTERNAL_BELOW]), None);
        let (x, y) = back_in_sight(lost, &[MACBOOK, MACBOOK]).unwrap();
        assert_eq!((x, y), (773.0, 838.0));
        assert_eq!(back_in_sight(bar(x, y), &[MACBOOK]), None);
    }

    #[test]
    fn comes_back_from_every_side() {
        for lost in [bar(-3000.0, 200.0), bar(5000.0, 200.0), bar(300.0, -900.0), bar(1460.0, 870.0)] {
            let (x, y) = back_in_sight(lost, &[MACBOOK]).unwrap();
            assert!(x >= 0.0 && x + 206.0 <= 1470.0 && y >= 33.0 && y + 40.0 <= 886.0);
        }
    }

    #[test]
    fn leaves_alone_a_bar_that_can_be_reached() {
        assert_eq!(back_in_sight(bar(-60.0, 700.0), &[MACBOOK]), None);
        assert_eq!(back_in_sight(bar(5000.0, 5000.0), &[]), None);
    }
}
