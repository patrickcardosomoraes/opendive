use crate::models::{AgentAction, PermissionStatus, ScreenContext};
use async_trait::async_trait;
use std::sync::Arc;

#[cfg(target_os = "macos")]
pub mod native;

#[cfg(any(test, not(target_os = "macos")))]
pub mod sim;

#[async_trait]
pub trait PlatformController: Send + Sync {
    async fn check_permissions(&self) -> PermissionStatus;
    async fn open_permission_pane(&self, permission: &str) -> Result<(), String>;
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
