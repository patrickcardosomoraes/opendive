//! The little arrow that shows where a task behind is acting, drawn by macOS itself in a window of its own size.
//! Drawn by a page, its first appearance kept the system busy long enough to lose letters that the person was typing.

use super::panel::ArrowPanel;
use core_graphics::display::CGDisplay;
use objc2::rc::Retained;
use objc2::{msg_send, AnyThread, MainThreadMarker};
use objc2_app_kit::{NSAnimatablePropertyContainer, NSBackingStoreType, NSColor, NSImage, NSWindowCollectionBehavior, NSWindowStyleMask, NSWorkspace};
use objc2_foundation::{NSData, NSNumber, NSPoint, NSRect, NSSize, NSString};
use objc2_quartz_core::{CABasicAnimation, CALayer, CAMediaTiming};
use std::cell::RefCell;

/// The window, and where the tip is in it, from its top left corner.
const BOX: f64 = 120.0;
const TIP: f64 = 46.0;
/// Over common windows, like the bar.
const LEVEL: isize = 3;

struct Arrow {
    panel: Retained<ArrowPanel>,
    wave: Retained<CALayer>,
}

thread_local! {
    static ARROW: RefCell<Option<Arrow>> = const { RefCell::new(None) };
}

/// Made ahead of time, so that nothing is left to do when it is first needed.
pub fn prepare() {
    let Some(mtm) = MainThreadMarker::new() else { return };
    ARROW.with_borrow_mut(|arrow| {
        if arrow.is_none() {
            *arrow = make(mtm);
        }
    });
}

fn make(mtm: MainThreadMarker) -> Option<Arrow> {
    let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(BOX, BOX));
    let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
    let panel = mtm.alloc::<ArrowPanel>();
    // SAFETY: the designated initializer of NSWindow, on the main thread.
    let panel: Retained<ArrowPanel> =
        unsafe { msg_send![panel, initWithContentRect: frame, styleMask: style, backing: NSBackingStoreType::Buffered, defer: false] };
    // SAFETY: it lives as long as the app, and nothing closes it.
    unsafe { panel.setReleasedWhenClosed(false) };
    panel.setOpaque(false);
    panel.setBackgroundColor(Some(&NSColor::clearColor()));
    panel.setHasShadow(false);
    panel.setHidesOnDeactivate(false);
    panel.setIgnoresMouseEvents(true);
    panel.setLevel(LEVEL);
    panel.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::CanJoinAllApplications
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::IgnoresCycle,
    );
    let view = panel.contentView()?;
    view.setWantsLayer(true);
    let root = view.layer()?;
    // Layers count from the bottom. In the drawing, the tip is 15 points from the left and from the top.
    let wave = picture(include_bytes!("../../assets/press.png"), TIP - 23.0, BOX - TIP - 23.0, 46.0, 46.0)?;
    wave.setOpacity(0.0);
    root.addSublayer(&wave);
    root.addSublayer(&*picture(include_bytes!("../../assets/arrow.png"), TIP - 15.0, BOX - TIP + 15.0 - 66.0, 62.0, 66.0)?);
    Some(Arrow { panel, wave })
}

fn picture(png: &[u8], x: f64, y: f64, width: f64, height: f64) -> Option<Retained<CALayer>> {
    let image = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(png))?;
    let layer = CALayer::new();
    layer.setFrame(objc2_foundation::NSRect::new(NSPoint::new(x, y), NSSize::new(width, height)));
    // SAFETY: a layer takes an NSImage as its contents.
    unsafe { layer.setContents(Some(&image)) };
    Some(layer)
}

/// Puts the tip at this point, counted from the top left of the main screen. It never takes the keyboard.
pub fn place(x: f64, y: f64) {
    if std::env::var_os("OD_VAZIO").is_some() { return; }
    ARROW.with_borrow(|arrow| {
        let Some(Arrow { panel, .. }) = arrow else { return };
        let height = CGDisplay::main().bounds().size.height;
        panel.setFrameOrigin(NSPoint::new(x - TIP, height - y + TIP - BOX));
        if !panel.isVisible() {
            panel.orderFrontRegardless();
            super::behind::diga("mostra a setinha");
        }
        panel.setAlphaValue(1.0);
    });
}

/// A wave where it presses.
pub fn press() {
    // SAFETY: a question without arguments, answered by every macOS that the app supports.
    let still: bool = unsafe { msg_send![&*NSWorkspace::sharedWorkspace(), accessibilityDisplayShouldReduceMotion] };
    if still {
        return;
    }
    ARROW.with_borrow(|arrow| {
        let Some(Arrow { wave, .. }) = arrow else { return };
        for (what, from, to) in [("transform.scale", 0.25, 1.0), ("opacity", 0.9, 0.0)] {
            let change = CABasicAnimation::animationWithKeyPath(Some(&NSString::from_str(what)));
            // SAFETY: both keys take numbers.
            unsafe {
                change.setFromValue(Some(&NSNumber::new_f64(from)));
                change.setToValue(Some(&NSNumber::new_f64(to)));
            }
            change.setDuration(0.46);
            wave.addAnimation_forKey(&change, Some(&NSString::from_str(what)));
        }
    });
}

pub fn fade() {
    ARROW.with_borrow(|arrow| {
        if let Some(Arrow { panel, .. }) = arrow {
            panel.animator().setAlphaValue(0.0);
        }
    });
}

pub fn hide() {
    ARROW.with_borrow(|arrow| {
        if let Some(Arrow { panel, .. }) = arrow {
            panel.orderOut(None);
        }
    });
}
