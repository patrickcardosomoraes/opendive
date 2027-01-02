//! Turns the window of the bar into a floating panel, the kind that Spotlight uses: it takes clicks
//! and the keyboard while the app that the person is in stays the app in front. A common window
//! brings its whole app forward instead. With Stage Manager on, that even puts the other window
//! away, and a yes to "click here" would find nothing to click.

use objc2::runtime::{AnyClass, AnyObject, NSObjectProtocol};
use objc2::{define_class, msg_send, sel, ClassType, MainThreadMarker};
use objc2_app_kit::{NSPanel, NSScreen, NSWindow, NSWindowCollectionBehavior, NSWindowStyleMask};
use objc2_foundation::NSRect;
use std::ffi::c_void;

define_class!(
    // SAFETY: adds no state of its own, and only answers questions that AppKit asks about a window.
    #[unsafe(super(NSPanel))]
    #[name = "OpenDiveBar"]
    struct BarPanel;

    impl BarPanel {
        /// Without a title bar, the answer would be no, and nothing could be written in it.
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key_window(&self) -> bool {
            true
        }

        #[unsafe(method(canBecomeMainWindow))]
        fn can_become_main_window(&self) -> bool {
            false
        }

        /// macOS keeps the top of a window below the menu bar. Here that top is usually empty, far
        /// above the bar, and the bar itself is kept in sight by placement.rs.
        #[unsafe(method(constrainFrameRect:toScreen:))]
        fn constrain_frame(&self, frame: NSRect, _screen: Option<&NSScreen>) -> NSRect {
            frame
        }
    }
);

define_class!(
    // SAFETY: adds no state of its own, and only answers questions that AppKit asks about a window.
    #[unsafe(super(NSPanel))]
    #[name = "OpenDiveArrow"]
    struct ArrowPanel;

    impl ArrowPanel {
        /// The arrow is only looked at. With the keyboard, it would take letters from the person.
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key_window(&self) -> bool {
            false
        }

        #[unsafe(method(canBecomeMainWindow))]
        fn can_become_main_window(&self) -> bool {
            false
        }
    }
);

/// Makes the window of the arrow one that never takes the keyboard nor brings the app forward.
///
/// # Safety
/// `window` is a live NSWindow, on the main thread, that nothing observes by key.
pub unsafe fn only_to_look_at(window: *mut c_void) {
    let (Some(_), Some(object)) = (MainThreadMarker::new(), window.cast::<AnyObject>().as_ref()) else { return };
    if NSPanel::class().instance_size() > NSWindow::class().instance_size() {
        return;
    }
    AnyObject::set_class(object, ArrowPanel::class());
    let Some(window) = window.cast::<NSWindow>().as_ref() else { return };
    window.setStyleMask(window.styleMask() | NSWindowStyleMask::NonactivatingPanel);
    window.setHidesOnDeactivate(false);
    let prevents = sel!(_setPreventsActivation:);
    if window.respondsToSelector(prevents) {
        let _: () = msg_send![window, _setPreventsActivation: true];
    }
}

/// False when this macOS does not allow it, and then the bar goes on as a common window.
///
/// # Safety
/// `window` is a live NSWindow, on the main thread, that nothing observes by key.
pub unsafe fn float(window: *mut c_void) -> bool {
    let (Some(_), Some(object)) = (MainThreadMarker::new(), window.cast::<AnyObject>().as_ref()) else { return false };
    // The object keeps the memory it was made with, so the new class cannot need more of it.
    if NSPanel::class().instance_size() > NSWindow::class().instance_size() {
        return false;
    }
    let panel_class: &AnyClass = BarPanel::class();
    AnyObject::set_class(object, panel_class);
    let Some(window) = window.cast::<NSWindow>().as_ref() else { return false };
    window.setStyleMask(window.styleMask() | NSWindowStyleMask::NonactivatingPanel);
    window.setHidesOnDeactivate(false);
    let _: () = msg_send![window, setBecomesKeyOnlyIfNeeded: false];
    // Changing the style after the window exists does not reach the part of macOS that decides which
    // app comes forward on a click. This is what AppKit itself calls when a panel is created.
    let prevents = sel!(_setPreventsActivation:);
    if window.respondsToSelector(prevents) {
        let _: () = msg_send![window, _setPreventsActivation: true];
    }
    // With Stage Manager, it stays on screen whatever set of windows is in front.
    window.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::CanJoinAllApplications
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::IgnoresCycle,
    );
    true
}

/// Puts the window of the arrow on screen once, with nothing to see. Every time a window enters the screen, macOS can
/// drop the letters that the person is typing in that quarter of a second, so it enters here and only ever changes
/// from clear to drawn.
///
/// # Safety
/// `window` is a live NSWindow.
pub unsafe fn wait_unseen(window: *mut c_void) {
    if let (Some(_), Some(window)) = (MainThreadMarker::new(), window.cast::<NSWindow>().as_ref()) {
        if std::env::var_os("OD_ENTRA").is_some() { return; }
        window.setAlphaValue(0.0);
        window.setIgnoresMouseEvents(true);
        window.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::CanJoinAllApplications
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        window.orderFrontRegardless();
    }
}

/// Makes it seen or unseen, without leaving the screen.
///
/// # Safety
/// `window` is a live NSWindow.
pub unsafe fn set_seen(window: *mut c_void, seen: bool) {
    if let (Some(_), Some(window)) = (MainThreadMarker::new(), window.cast::<NSWindow>().as_ref()) {
        super::behind::diga(if seen { "mostra a setinha" } else { "esconde a setinha" });
        if std::env::var_os("OD_ENTRA").is_some() {
            if seen { window.setIgnoresMouseEvents(true); window.orderFrontRegardless(); } else { window.orderOut(None); }
            return;
        }
        if seen && !window.isVisible() {
            window.orderFrontRegardless();
        }
        window.setAlphaValue(if seen { 1.0 } else { 0.0 });
    }
}

/// The keyboard comes to the bar, and the app in front stays in front.
///
/// # Safety
/// `window` is a live NSWindow.
pub unsafe fn take_keyboard(window: *mut c_void) {
    super::behind::diga("barra pega o teclado");
    if let (Some(_), Some(window)) = (MainThreadMarker::new(), window.cast::<NSWindow>().as_ref()) {
        window.makeKeyAndOrderFront(None);
    }
}

/// Hands the keyboard to the app in front, and says whether the bar had it. macOS only does it when the panel leaves the screen, so
/// it leaves and comes back in the same instant, before anything is drawn.
///
/// # Safety
/// `window` is a live NSWindow.
pub unsafe fn give_keyboard(window: *mut c_void) -> bool {
    super::behind::diga("devolve o teclado");
    let (Some(_), Some(window)) = (MainThreadMarker::new(), window.cast::<NSWindow>().as_ref()) else { return false };
    let had = window.isKeyWindow();
    if had {
        window.orderOut(None);
        window.orderFrontRegardless();
    }
    had
}
