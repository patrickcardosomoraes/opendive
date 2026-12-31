//! What the window needs from macOS itself: the blurred glass behind each block, the mouse, and
//! moving size and place in a single step. Points are counted from the top left of the main screen.

use core_graphics::display::CGDisplay;
use core_graphics::event::CGEvent;
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
use objc2::rc::Retained;
use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSAnimatablePropertyContainer, NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView, NSWindow,
    NSWindowOrderingMode,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use std::cell::RefCell;
use std::ffi::c_void;

/// x, y, width, height and radius, from the top left corner of the window.
pub type Pane = (f64, f64, f64, f64, f64);

thread_local! {
    static PANES: RefCell<Vec<Retained<NSVisualEffectView>>> = const { RefCell::new(Vec::new()) };
}

/// # Safety
/// `window` is a live NSWindow.
unsafe fn window_at<'a>(window: *mut c_void) -> Option<(&'a NSWindow, MainThreadMarker)> {
    Some((window.cast::<NSWindow>().as_ref()?, MainThreadMarker::new()?))
}

/// Puts one sheet of glass behind each block. Only on the main thread, where it answers true.
///
/// # Safety
/// `window` is a live NSWindow, always the same one.
pub unsafe fn lay(window: *mut c_void, panes: &[Pane]) -> bool {
    let Some((window, mtm)) = window_at(window) else { return false };
    let Some(content) = window.contentView() else { return false };
    let content: &NSView = &content;
    let (flipped, total) = (content.isFlipped(), content.bounds().size.height);
    PANES.with_borrow_mut(|views| {
        while views.len() < panes.len() {
            let view = NSVisualEffectView::new(mtm);
            // The one that lets the most of the background through. The page adds the rest that reading needs.
            view.setMaterial(NSVisualEffectMaterial::HUDWindow);
            view.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
            // The person is usually in another app, and the glass must not go flat because of that.
            view.setState(NSVisualEffectState::Active);
            view.setWantsLayer(true);
            content.addSubview_positioned_relativeTo(&view, NSWindowOrderingMode::Below, None);
            views.push(view);
        }
        for view in views.drain(panes.len()..) {
            view.removeFromSuperview();
        }
        for (view, &(x, y, width, height, radius)) in views.iter().zip(panes) {
            let from_origin = if flipped { y } else { total - y - height };
            view.setFrame(NSRect::new(NSPoint::new(x, from_origin), NSSize::new(width, height)));
            if let Some(layer) = view.layer() {
                layer.setCornerRadius(radius.min(height / 2.0));
                layer.setMasksToBounds(true);
            }
        }
    });
    true
}

/// Size and place at once: in two steps, the content would be seen in the wrong place in between.
/// To another place it goes by fading in there. Sliding, the glass comes late and leaves a gray trail.
///
/// # Safety
/// `window` is a live NSWindow.
pub unsafe fn place(window: *mut c_void, x: f64, y: f64, width: f64, height: f64, fade: bool) {
    let Some((window, _)) = window_at(window) else { return };
    let from_bottom = CGDisplay::main().bounds().size.height - y - height;
    let frame = NSRect::new(NSPoint::new(x, from_bottom), NSSize::new(width, height));
    let from = window.frame().origin;
    let far = (from.x - x).hypot(from.y - from_bottom) > 2.0;
    if fade && far {
        window.setAlphaValue(0.0);
    }
    window.setFrame_display(frame, true);
    if fade && far {
        window.animator().setAlphaValue(1.0);
    } else if window.alphaValue() < 1.0 {
        window.setAlphaValue(1.0);
    }
}

/// Moves without the limits of the system, which keeps the top of a window below the menu bar.
/// Here that top is usually empty, far above the bar that the person is holding.
///
/// # Safety
/// `window` is a live NSWindow.
pub unsafe fn move_to(window: *mut c_void, x: f64, y: f64) {
    let Some((window, _)) = window_at(window) else { return };
    window.setFrameTopLeftPoint(NSPoint::new(x, CGDisplay::main().bounds().size.height - y));
}

/// # Safety
/// `window` is a live NSWindow.
pub unsafe fn let_mouse_through(window: *mut c_void, on: bool) {
    if let Some((window, _)) = window_at(window) {
        if window.ignoresMouseEvents() != on {
            window.setIgnoresMouseEvents(on);
        }
    }
}

pub fn mouse() -> Option<(f64, f64)> {
    let source = CGEventSource::new(CGEventSourceStateID::CombinedSessionState).ok()?;
    let at = CGEvent::new(source).ok()?.location();
    Some((at.x, at.y))
}

pub fn holds_the_button() -> bool {
    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        // Combined session state, left button.
        fn CGEventSourceButtonState(state: i32, button: u32) -> bool;
    }
    unsafe { CGEventSourceButtonState(0, 0) }
}
