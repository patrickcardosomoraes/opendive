use crate::models::{AgentAction, PermissionStatus, ScreenContext};
use async_trait::async_trait;
use std::sync::Arc;

#[cfg(target_os = "macos")]
mod ax;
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
}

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
