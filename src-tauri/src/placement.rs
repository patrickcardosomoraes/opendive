//! Keeps the bar where the person can reach it, whatever happens to the screens.

use tauri::{AppHandle, Manager, Monitor, WebviewWindow};

/// Transparent margin around the bar, which may stay outside. The same as FRAME in windowFrame.ts.
const FRAME: f64 = 24.0;
/// With less than this in sight there is nothing to click or drag.
const IN_SIGHT: (f64, f64) = (FRAME + 120.0, FRAME + 40.0);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Where to put a window that no screen shows. The first screen is the main one.
pub fn back_in_sight(window: Area, screens: &[Area]) -> Option<(f64, f64)> {
    let shows = |s: &Area| {
        let width = (window.x + window.width).min(s.x + s.width) - window.x.max(s.x);
        let height = (window.y + window.height).min(s.y + s.height) - window.y.max(s.y);
        width >= IN_SIGHT.0 && height >= IN_SIGHT.1
    };
    let main = screens.first()?;
    if screens.iter().any(shows) {
        return None;
    }
    let inside = |at: f64, size: f64, start: f64, room: f64| {
        // Taller than the screen: the top wins, with the button that closes it.
        at.min(start + room + FRAME - size).max(start - FRAME)
    };
    Some((
        inside(window.x, window.width, main.x, main.width),
        inside(window.y, window.height, main.y, main.height),
    ))
}

fn area_of(monitor: &Monitor) -> Area {
    let scale = monitor.scale_factor();
    let work = monitor.work_area();
    let (at, size) = (work.position.to_logical::<f64>(scale), work.size.to_logical::<f64>(scale));
    Area { x: at.x, y: at.y, width: size.width, height: size.height }
}

/// Only on the main thread. Does nothing while a screen shows the bar.
pub fn keep_in_sight(window: &WebviewWindow) {
    let (Ok(at), Ok(size), Ok(scale)) = (window.outer_position(), window.outer_size(), window.scale_factor()) else {
        return;
    };
    let main = window.primary_monitor().ok().flatten();
    let others = window.available_monitors().unwrap_or_default();
    let screens: Vec<Area> = main.iter().chain(&others).map(area_of).collect();
    let (at, size) = (at.to_logical::<f64>(scale), size.to_logical::<f64>(scale));
    let bar = Area { x: at.x, y: at.y, width: size.width, height: size.height };
    if let Some((x, y)) = back_in_sight(bar, &screens) {
        let _ = window.set_position(tauri::LogicalPosition::new(x, y));
    }
}

#[cfg(target_os = "macos")]
fn holds_the_button() -> Option<bool> {
    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        // Combined session state, left button.
        fn CGEventSourceButtonState(state: i32, button: u32) -> bool;
    }
    Some(unsafe { CGEventSourceButtonState(0, 0) })
}

/// Unknown outside of macOS: there a bar that stopped moving counts as released.
#[cfg(not(target_os = "macos"))]
fn holds_the_button() -> Option<bool> {
    None
}

pub async fn drag_ended(window: &WebviewWindow) -> tauri::Result<bool> {
    let start = window.outer_position()?;
    let mut last = start;
    let mut still = 0;
    // Nobody holds a button for this long: something else swallowed the release.
    for _ in 0..1200 {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        let now = window.outer_position()?;
        still = if now == last { still + 1 } else { 0 };
        last = now;
        // One more look after the release, so the last movement is already in.
        let released = match holds_the_button() {
            Some(held) => !held && still >= 1,
            None => still >= 30,
        };
        if released {
            break;
        }
    }
    Ok(last != start)
}

/// Shows the bar and makes sure it is on a screen.
pub fn show(window: &WebviewWindow) {
    let _ = window.show();
    let _ = window.unminimize();
    keep_in_sight(window);
    let _ = window.set_focus();
}

/// macOS does not tell the app that a screen was unplugged, so it looks from time to time.
pub fn watch(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(3)).await;
            let handle = app.clone();
            let looked = app.run_on_main_thread(move || {
                if let Some(window) = handle.get_webview_window("main").filter(|w| w.is_visible().unwrap_or(false)) {
                    keep_in_sight(&window);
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
        Area { x, y, width: 548.0, height: 499.0 }
    }

    /// Real case, Dec 31: the bar at (773, 1110) on a screen of 1470 x 956.
    #[test]
    fn comes_back_when_the_screen_it_was_on_is_gone() {
        let lost = bar(773.0, 1110.0);
        assert_eq!(back_in_sight(lost, &[MACBOOK, MACBOOK, EXTERNAL_BELOW]), None);
        let (x, y) = back_in_sight(lost, &[MACBOOK, MACBOOK]).unwrap();
        assert_eq!((x, y), (773.0, 411.0));
        assert_eq!(back_in_sight(bar(x, y), &[MACBOOK]), None);
    }

    #[test]
    fn comes_back_from_every_side() {
        for lost in [bar(-3000.0, 200.0), bar(5000.0, 200.0), bar(300.0, -900.0), bar(1460.0, 870.0)] {
            let (x, y) = back_in_sight(lost, &[MACBOOK]).unwrap();
            assert!(x >= -FRAME && x + 548.0 <= 1470.0 + FRAME && y >= 33.0 - FRAME && y + 499.0 <= 886.0 + FRAME);
        }
    }

    #[test]
    fn leaves_alone_a_bar_that_can_be_reached() {
        assert_eq!(back_in_sight(bar(-300.0, 700.0), &[MACBOOK]), None);
        assert_eq!(back_in_sight(bar(5000.0, 5000.0), &[]), None);
    }
}
