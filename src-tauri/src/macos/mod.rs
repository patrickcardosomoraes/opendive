use crate::models::{AgentAction, PermissionStatus, ScreenContext};
use async_trait::async_trait;
use std::sync::Arc;

#[cfg(target_os = "macos")]
pub mod arrow;
#[cfg(target_os = "macos")]
mod ax;
#[cfg(target_os = "macos")]
mod behind;
#[cfg(target_os = "macos")]
pub mod native;
#[cfg(target_os = "macos")]
pub mod glass;
#[cfg(target_os = "macos")]
pub mod panel;
#[cfg(target_os = "macos")]
mod shot;
#[cfg(target_os = "macos")]
mod watch;

#[cfg(any(test, not(target_os = "macos")))]
pub mod sim;

/// Ends when it is dropped.
pub struct Watching(Option<Box<dyn FnOnce() + Send>>);

impl Watching {
    pub fn until_dropped(end: impl FnOnce() + Send + 'static) -> Self {
        Self(Some(Box::new(end)))
    }
}

impl Drop for Watching {
    fn drop(&mut self) {
        if let Some(end) = self.0.take() {
            end();
        }
    }
}

pub type Acts = tokio::sync::mpsc::UnboundedSender<(std::time::Instant, crate::recipe::Act)>;

#[async_trait]
pub trait PlatformController: Send + Sync {
    async fn check_permissions(&self) -> PermissionStatus;
    /// Asks macOS for a permission and shows where to turn it on.
    async fn open_permission_pane(&self, permission: &str) -> Result<(), String>;
    /// Without this, macOS hands over a picture of the empty desktop instead of an error.
    fn can_see_screen(&self) -> bool {
        true
    }
    /// Tells what the person does while they show a task.
    fn watch_person(&self, _tell: Acts) -> Result<Watching, String> {
        Err("Só dá para ensinar uma tarefa em um Mac.".to_string())
    }
    /// Opens the app again once this process ends. macOS only applies Screen Recording to a new process.
    fn reopen_after_exit(&self) -> Result<(), String> {
        Ok(())
    }
    async fn capture_context(
        &self,
        include_screenshot: bool,
        max_elements: usize,
    ) -> Result<ScreenContext, String>;
    async fn execute_action(&self, action: &AgentAction) -> Result<String, String>;

    /// From here on, the task belongs to the app that is in front now, or to the one that it opens, and
    /// goes on behind whatever the person is using. `capture_context` reads that app only.
    fn go_behind(&self) {}
    /// The task is over. Answers the app it was in, when it is not the one in front.
    fn come_back(&self) -> Option<String> {
        None
    }
    fn is_behind(&self) -> bool {
        false
    }
    /// With the person's yes, the app comes to the front and takes clicks and keys like theirs, until
    /// the task ends or the person goes to another app.
    async fn borrow_screen(&self) -> Result<(), String> {
        Ok(())
    }
    /// Whether the person can see this point of the app where the task is.
    fn is_in_sight(&self, _x: f64, _y: f64) -> bool {
        false
    }
    /// The app of the last task, to the front, when the person asks to see it.
    async fn show_last_app(&self) -> Result<(), String> {
        Ok(())
    }
}

/// Said by `execute_action` when the app behind only takes this action in front.
pub const NEEDS_FRONT: &str = "needs_front";

pub fn create_platform_controller() -> Arc<dyn PlatformController> {
    #[cfg(target_os = "macos")]
    {
        Arc::new(native::MacOsController::new())
    }
    #[cfg(not(target_os = "macos"))]
    {
        Arc::new(sim::SimulatedMacController::new())
    }
}
