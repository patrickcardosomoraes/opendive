//! The bar stays in front of everything, so a click meant for the app below could land on the bar
//! itself, even on its own buttons. While a click or a scroll happens, the bar lets it through.
//! The keyboard may also be with the bar, and goes to the app in front before anything is typed.

use crate::macos::PlatformController;
use crate::models::{AgentAction, PermissionStatus, ScreenContext};
use async_trait::async_trait;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

type PassClicks = Arc<dyn Fn(bool) + Send + Sync>;
type GiveKeyboard = Arc<dyn Fn() -> BoxFuture + Send + Sync>;
type BoxFuture = Pin<Box<dyn Future<Output = ()> + Send>>;

pub struct BehindBar {
    mac: Arc<dyn PlatformController>,
    pass_clicks: PassClicks,
    give_keyboard: GiveKeyboard,
}

impl BehindBar {
    pub fn new(mac: Arc<dyn PlatformController>, pass_clicks: PassClicks, give_keyboard: GiveKeyboard) -> Self {
        Self { mac, pass_clicks, give_keyboard }
    }
}

/// Makes the bar clickable again, also when the action is interrupted in the middle.
struct Restore(PassClicks);

impl Drop for Restore {
    fn drop(&mut self) {
        (self.0)(false);
    }
}

#[async_trait]
impl PlatformController for BehindBar {
    async fn check_permissions(&self) -> PermissionStatus {
        self.mac.check_permissions().await
    }
    async fn open_permission_pane(&self, permission: &str) -> Result<(), String> {
        self.mac.open_permission_pane(permission).await
    }
    fn watch_person(&self, tell: crate::macos::Acts) -> Result<crate::macos::Watching, String> {
        self.mac.watch_person(tell)
    }
    fn can_see_screen(&self) -> bool {
        self.mac.can_see_screen()
    }
    fn reopen_after_exit(&self) -> Result<(), String> {
        self.mac.reopen_after_exit()
    }
    async fn capture_context(&self, picture: bool, max: usize) -> Result<ScreenContext, String> {
        self.mac.capture_context(picture, max).await
    }
    fn go_behind(&self) {
        self.mac.go_behind();
    }
    fn come_back(&self) -> Option<String> {
        self.mac.come_back()
    }
    fn is_behind(&self) -> bool {
        self.mac.is_behind()
    }
    async fn borrow_screen(&self) -> Result<(), String> {
        (self.give_keyboard)().await;
        self.mac.borrow_screen().await
    }
    fn is_in_sight(&self, x: f64, y: f64) -> bool {
        self.mac.is_in_sight(x, y)
    }
    async fn show_last_app(&self) -> Result<(), String> {
        self.mac.show_last_app().await
    }
    async fn execute_action(&self, action: &AgentAction) -> Result<String, String> {
        // Behind, nothing goes through the mouse or the keyboard, and the person may be writing in the bar.
        if self.mac.is_behind() {
            return self.mac.execute_action(action).await;
        }
        // A click needs it too: without the keyboard, a window may take the first one only for itself.
        if matches!(action, AgentAction::TypeText { .. } | AgentAction::PressHotkey { .. } | AgentAction::Click { .. }) {
            (self.give_keyboard)().await;
        }
        if !matches!(action, AgentAction::Click { .. } | AgentAction::Scroll { .. }) {
            return self.mac.execute_action(action).await;
        }
        let _restore = Restore(self.pass_clicks.clone());
        (self.pass_clicks)(true);
        // The window server needs a moment to take the change, and to deliver the click.
        tokio::time::sleep(Duration::from_millis(80)).await;
        let result = self.mac.execute_action(action).await;
        tokio::time::sleep(Duration::from_millis(40)).await;
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::macos::sim::SimulatedMacController;
    use std::sync::Mutex;

    #[tokio::test]
    async fn the_bar_lets_clicks_through_only_while_they_happen() {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let log = calls.clone();
        let given = Arc::new(Mutex::new(0));
        let gives = given.clone();
        let mac = BehindBar::new(
            Arc::new(SimulatedMacController::new()),
            Arc::new(move |on| log.lock().unwrap().push(on)),
            Arc::new(move || {
                *gives.lock().unwrap() += 1;
                Box::pin(async {})
            }),
        );
        let click = AgentAction::Click { x: 1.0, y: 1.0, button: "left".into(), clicks: 1, target_label: None };
        mac.execute_action(&click).await.unwrap();
        assert_eq!(*calls.lock().unwrap(), [true, false]);

        // Interrupted halfway, the bar must not stay unclickable.
        let _ = tokio::time::timeout(Duration::from_millis(5), mac.execute_action(&click)).await;
        assert_eq!(*calls.lock().unwrap(), [true, false, true, false]);

        mac.execute_action(&AgentAction::OpenApp { app_name: "Notes".into() }).await.unwrap();
        assert_eq!(calls.lock().unwrap().len(), 4);

        // Behind, the bar and its keyboard are left alone.
        let untouched = (calls.lock().unwrap().len(), *given.lock().unwrap());
        mac.go_behind();
        mac.execute_action(&click).await.unwrap();
        mac.execute_action(&AgentAction::TypeText { text: "oi".into(), press_enter: false }).await.unwrap();
        assert_eq!((calls.lock().unwrap().len(), *given.lock().unwrap()), untouched);
        mac.come_back();

        let before = *given.lock().unwrap();
        mac.execute_action(&AgentAction::PressHotkey { keys: vec!["cmd".into(), "n".into()] }).await.unwrap();
        assert_eq!(*given.lock().unwrap(), before + 1, "what is typed never lands on the bar");
    }
}
