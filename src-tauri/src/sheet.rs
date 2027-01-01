//! The window is a transparent sheet of a fixed size, and the bar and its notes are drawn on it.
//! Because the sheet never changes size, nothing jumps when a note opens. This module knows which
//! parts of the sheet are drawn, so that everything else behaves as if there were no window there.

use crate::placement::Area;
use serde::Deserialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

/// Something drawn on the sheet, measured from its top left corner. The first one is the bar.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Block {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub radius: f64,
}

impl Block {
    fn holds(&self, x: f64, y: f64) -> bool {
        x >= self.x && x <= self.x + self.width && y >= self.y && y <= self.y + self.height
    }
}

#[derive(Default)]
pub struct Sheet {
    /// Nothing until the page says what it drew. The settings also take the whole window.
    blocks: Mutex<Option<Vec<Block>>>,
    /// OpenDive itself is about to click on the app behind.
    passing: AtomicBool,
    /// The person is holding the bar, and nothing else may move it.
    held: AtomicBool,
}

impl Sheet {
    pub fn draw(&self, blocks: Option<Vec<Block>>) {
        if let Ok(mut now) = self.blocks.lock() {
            *now = blocks.filter(|b| !b.is_empty());
        }
    }

    pub fn pass_clicks(&self, on: bool) {
        self.passing.store(on, Ordering::SeqCst);
    }

    pub fn is_passing(&self) -> bool {
        self.passing.load(Ordering::SeqCst)
    }

    pub fn hold(&self, on: bool) {
        self.held.store(on, Ordering::SeqCst);
    }

    pub fn is_held(&self) -> bool {
        self.held.load(Ordering::SeqCst)
    }

    /// Whether the mouse at this point of the sheet is for OpenDive or for the app behind it.
    pub fn takes_mouse_at(&self, x: f64, y: f64) -> bool {
        if self.is_passing() {
            return false;
        }
        match self.blocks.lock() {
            Ok(blocks) => blocks.as_ref().map_or(true, |all| all.iter().any(|b| b.holds(x, y))),
            Err(_) => true,
        }
    }

    /// Where the bar is on the screen, for a sheet at this place.
    pub fn bar_on_screen(&self, sheet: Area) -> Area {
        let bar = self.blocks.lock().ok().and_then(|b| b.as_ref().and_then(|all| all.first().copied()));
        match bar {
            Some(b) => Area { x: sheet.x + b.x, y: sheet.y + b.y, width: b.width, height: b.height },
            None => sheet,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BAR: Block = Block { x: 156.0, y: 24.0, width: 206.0, height: 40.0, radius: 20.0 };
    const NOTE: Block = Block { x: 101.0, y: 76.0, width: 316.0, height: 120.0, radius: 15.0 };

    #[test]
    fn only_what_is_drawn_takes_the_mouse() {
        let sheet = Sheet::default();
        assert!(sheet.takes_mouse_at(5.0, 500.0), "before the first drawing, the window works as usual");
        sheet.draw(Some(vec![BAR, NOTE]));
        assert!(sheet.takes_mouse_at(200.0, 40.0));
        assert!(sheet.takes_mouse_at(110.0, 190.0));
        assert!(!sheet.takes_mouse_at(110.0, 40.0), "beside the bar");
        assert!(!sheet.takes_mouse_at(200.0, 300.0), "below the notes");
        // An empty drawing would leave a window that nobody can click.
        sheet.draw(Some(vec![]));
        assert!(sheet.takes_mouse_at(200.0, 300.0));
    }

    #[test]
    fn lets_everything_through_during_a_click_of_its_own() {
        let sheet = Sheet::default();
        sheet.draw(Some(vec![BAR]));
        sheet.pass_clicks(true);
        assert!(!sheet.takes_mouse_at(200.0, 40.0));
        sheet.pass_clicks(false);
        assert!(sheet.takes_mouse_at(200.0, 40.0));
    }

    #[test]
    fn knows_where_the_bar_is_on_the_screen() {
        let sheet = Sheet::default();
        let window = Area { x: 1000.0, y: 100.0, width: 518.0, height: 640.0 };
        assert_eq!(sheet.bar_on_screen(window), window);
        sheet.draw(Some(vec![BAR, NOTE]));
        assert_eq!(sheet.bar_on_screen(window), Area { x: 1156.0, y: 124.0, width: 206.0, height: 40.0 });
    }
}
