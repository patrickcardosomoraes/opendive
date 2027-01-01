//! Follows what the person does while they show a task, and only then.
//!
//! It never keeps which keys were pressed. A letter only tells that a field is being filled, and
//! what is kept is the text the field shows, never the one of a password field.

use super::ax::{named_at, Field};
use super::Watching;
use crate::recipe::Act;
use core_foundation::runloop::{kCFRunLoopCommonModes, CFRunLoop};
use core_graphics::event::{
    CGEventFlags, CGEventTap, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement, CGEventType, EventField,
};
use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString};
use objc2_foundation::NSString;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedSender;

enum Raw {
    Click { x: f64, y: f64 },
    /// Some key that writes. Which one is not known from here on.
    Letter,
    Leave { enter: bool },
    Shortcut { keys: Vec<String> },
}

const RETURN: i64 = 36;
const ENTER: i64 = 76;
const TAB: i64 = 48;

/// The shortcuts that make sense in a task, by the place of the key.
fn named(code: i64) -> Option<&'static str> {
    Some(match code {
        33 => "[",
        123 => "left",
        8 => "c",
        9 => "v",
        0 => "a",
        3 => "f",
        45 => "n",
        17 => "t",
        13 => "w",
        1 => "s",
        _ => return None,
    })
}

pub fn start(tell: UnboundedSender<(Instant, Act)>) -> Result<Watching, String> {
    let (raw, heard) = mpsc::channel::<(Instant, Raw)>();
    let (ready, is_ready) = mpsc::channel::<Option<CFRunLoop>>();
    std::thread::spawn(move || {
        let tap = CGEventTap::new(
            CGEventTapLocation::Session,
            CGEventTapPlacement::TailAppendEventTap,
            // Only listens: nothing the person does can be changed or held here.
            CGEventTapOptions::ListenOnly,
            vec![CGEventType::LeftMouseDown, CGEventType::KeyDown],
            move |_, kind, event| {
                let what = if matches!(kind, CGEventType::LeftMouseDown) {
                    let at = event.location();
                    Some(Raw::Click { x: at.x, y: at.y })
                } else if matches!(kind, CGEventType::KeyDown) {
                    let code = event.get_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE);
                    let flags = event.get_flags();
                    if flags.contains(CGEventFlags::CGEventFlagCommand) {
                        named(code).map(|key| {
                            let shift = flags.contains(CGEventFlags::CGEventFlagShift);
                            let mut keys = vec!["cmd".to_string()];
                            keys.extend(shift.then(|| "shift".to_string()));
                            keys.push(key.into());
                            Raw::Shortcut { keys }
                        })
                    } else if [RETURN, ENTER, TAB].contains(&code) {
                        Some(Raw::Leave { enter: code != TAB })
                    } else {
                        Some(Raw::Letter)
                    }
                } else {
                    None
                };
                if let Some(what) = what {
                    let _ = raw.send((Instant::now(), what));
                }
                None
            },
        );
        let source = tap.as_ref().ok().and_then(|t| t.mach_port.create_runloop_source(0).ok());
        let (Ok(tap), Some(source)) = (tap, source) else {
            let _ = ready.send(None);
            return;
        };
        let here = CFRunLoop::get_current();
        here.add_source(&source, unsafe { kCFRunLoopCommonModes });
        tap.enable();
        let _ = ready.send(Some(here));
        CFRunLoop::run_current();
    });
    let running = is_ready
        .recv_timeout(Duration::from_secs(3))
        .ok()
        .flatten()
        .ok_or("O macOS não deixou acompanhar os cliques. Ligue o OpenDive em Acessibilidade e reabra o app.")?;
    // Ends by itself when the listener above goes away.
    std::thread::spawn(move || follow(heard, tell));
    Ok(Watching::until_dropped(move || running.stop()))
}

fn follow(heard: mpsc::Receiver<(Instant, Raw)>, tell: UnboundedSender<(Instant, Act)>) {
    let mut before = Field::focused();
    let mut writing: Option<(Field, String)> = None;
    // macOS hides the keys of a password field from everyone, so the field itself is what tells.
    let in_secret = std::cell::Cell::new(before.as_ref().is_some_and(|f| f.secret));
    let secret = |at: Instant| {
        if !in_secret.replace(true) {
            let _ = tell.send((at, Act::Secret));
        }
    };
    let finish = |writing: &mut Option<(Field, String)>, at: Instant| {
        let Some((field, was)) = writing.take() else { return };
        if field.secret {
            secret(at);
            return;
        }
        let text = added(&was, &field.text);
        if !text.trim().is_empty() {
            let _ = tell.send((at, Act::Wrote { text: text.chars().take(500).collect() }));
        }
    };
    loop {
        let (at, what) = match heard.recv_timeout(Duration::from_millis(250)) {
            Ok(next) => next,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                // The last letter shows up in the field a little after it was pressed.
                if let Some((field, _)) = &mut writing {
                    field.refresh();
                } else {
                    before = Field::focused();
                    match &before {
                        Some(field) if field.secret => secret(Instant::now()),
                        _ => in_secret.set(false),
                    }
                }
                continue;
            }
        };
        match what {
            Raw::Letter => match &mut writing {
                Some((field, _)) => field.refresh(),
                None => {
                    if let Some(field) = Field::focused() {
                        let was = before.take().filter(|b| b.is_same(&field)).map(|b| b.text).unwrap_or_default();
                        writing = Some((field, was));
                    }
                }
            },
            Raw::Click { x, y } => {
                let hit = named_at(x, y);
                if hit.as_ref().is_some_and(|h| h.own) {
                    // The bar itself: the person is ending the demonstration.
                    if let Some((field, _)) = &mut writing {
                        field.refresh();
                    }
                    continue;
                }
                finish(&mut writing, at);
                match hit {
                    Some(hit) if hit.secret => secret(at),
                    Some(hit) => {
                        in_secret.set(false);
                        let _ = tell.send((at, Act::Click { role: hit.role, title: hit.title }));
                    }
                    None => {}
                }
            }
            Raw::Leave { enter } => {
                if let Some((field, _)) = &mut writing {
                    field.refresh();
                }
                finish(&mut writing, at);
                if enter {
                    let _ = tell.send((at, Act::Press { keys: vec!["enter".into()] }));
                }
            }
            Raw::Shortcut { keys } if keys == ["cmd", "c"] => {
                std::thread::sleep(Duration::from_millis(160));
                if let Some(text) = copied() {
                    let _ = tell.send((at, Act::Copied { text }));
                }
            }
            // Pasting and selecting are part of filling a field: what counts is how it ends up.
            Raw::Shortcut { keys } if keys == ["cmd", "v"] => {
                if writing.is_none() {
                    writing = Field::focused().map(|f| (f, before.take().map(|b| b.text).unwrap_or_default()));
                }
            }
            Raw::Shortcut { keys } if keys == ["cmd", "a"] => {}
            Raw::Shortcut { keys } => {
                finish(&mut writing, at);
                let _ = tell.send((at, Act::Press { keys }));
            }
        }
    }
    if let Some((field, _)) = &mut writing {
        field.refresh();
    }
    finish(&mut writing, Instant::now());
}

/// What was put into a text that already had something.
fn added(was: &str, now: &str) -> String {
    let (was, now): (Vec<char>, Vec<char>) = (was.chars().collect(), now.chars().collect());
    let same = was.iter().zip(&now).take_while(|(a, b)| a == b).count();
    let room = was.len().min(now.len()) - same;
    let same_end = was.iter().rev().zip(now.iter().rev()).take(room).take_while(|(a, b)| a == b).count();
    now[same..now.len() - same_end].iter().collect()
}

/// Nothing when a password manager marked it as secret.
fn copied() -> Option<String> {
    let board = NSPasteboard::generalPasteboard();
    let secret = ["org.nspasteboard.ConcealedType", "org.nspasteboard.TransientType"].map(NSString::from_str);
    let types = board.types()?;
    if secret.iter().any(|s| types.containsObject(s)) {
        return None;
    }
    let text = board.stringForType(unsafe { NSPasteboardTypeString })?.to_string();
    let text = text.trim();
    (!text.is_empty() && text.chars().count() <= 200).then(|| text.to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn keeps_only_what_was_written() {
        assert_eq!(super::added("", "Conferido"), "Conferido");
        assert_eq!(super::added("Olá mundo", "Olá belo mundo"), "belo ");
        assert_eq!(super::added("abc", "abc"), "");
    }
}
