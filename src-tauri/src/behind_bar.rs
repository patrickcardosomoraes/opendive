//! The bar stays in front of everything, so a click meant for the app below could land on the bar
//! itself, even on its own buttons. While a click or a scroll happens, the bar lets it through.

use crate::macos::PlatformController;
use crate::models::{AgentAction, PermissionStatus, ScreenContext};
use async_trait::async_trait;
use std::sync::Arc;
use std::time::Duration;

type PassClicks = Arc<dyn Fn(bool) + Send + Sync>;

pub struct BehindBar {
    mac: Arc<dyn PlatformController>,
    pass_clicks: PassClicks,
}

impl BehindBar {
    pub fn new(mac: Arc<dyn PlatformController>, pass_clicks: PassClicks) -> Self {
        Self { mac, pass_clicks }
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
    fn can_see_screen(&self) -> bool {
        self.mac.can_see_screen()
    }
    fn reopen_after_exit(&self) -> Result<(), String> {
        self.mac.reopen_after_exit()
    }
    async fn capture_context(&self, picture: bool, max: usize) -> Result<ScreenContext, String> {
        self.mac.capture_context(picture, max).await
    }
    async fn execute_action(&self, action: &AgentAction) -> Result<String, String> {
        if !matches!(action, AgentAction::Click { .. } | AgentAction::Scroll { .. }) {
            return self.mac.execute_action(action).await;
        }
        let _restore = Restore(self.pass_clicks.clone());
        (self.pass_clicks)(true);
        // The window server needs a moment to take the change, and to deliver the click.
        tokio::time::sleep(Duration::from_millis(40)).await;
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
        let mac = BehindBar::new(
            Arc::new(SimulatedMacController::new()),
            Arc::new(move |on| log.lock().unwrap().push(on)),
        );
        let click = AgentAction::Click { x: 1.0, y: 1.0, button: "left".into(), clicks: 1, target_label: None };
        mac.execute_action(&click).await.unwrap();
        assert_eq!(*calls.lock().unwrap(), [true, false]);

        // Interrupted halfway, the bar must not stay unclickable.
        let _ = tokio::time::timeout(Duration::from_millis(5), mac.execute_action(&click)).await;
        assert_eq!(*calls.lock().unwrap(), [true, false, true, false]);

        mac.execute_action(&AgentAction::OpenApp { app_name: "Notes".into() }).await.unwrap();
        assert_eq!(calls.lock().unwrap().len(), 4);
    }
}
