use crate::macos::PlatformController;
use crate::models::{
    AgentAction, PermissionStatus, Rect, ScreenContext, UiElement, VisibleWindow, WebPage,
};
use async_trait::async_trait;
use chrono::Utc;
use std::sync::Mutex;

/// Deterministic macOS desktop simulator used on non-macOS hosts (Linux CI, tests, dev preview).
pub struct SimulatedMacController {
    active_app: Mutex<String>,
    window_title: Mutex<String>,
    background_window: Mutex<Option<VisibleWindow>>,
    screen_access: bool,
    screenshots: Mutex<u32>,
    /// Clicks that changed something on screen, and whether they do.
    clicks_felt: std::sync::atomic::AtomicU32,
    #[cfg(test)]
    pub ignores_clicks: std::sync::atomic::AtomicBool,
    /// How many presses of the button that throws the document away are lost.
    #[cfg(test)]
    pub loses_presses: std::sync::atomic::AtomicU32,
    /// How many looks at an app that was just opened find its window still empty.
    #[cfg(test)]
    pub empty_after_opening: std::sync::atomic::AtomicU32,
    #[cfg(test)]
    empty_looks: std::sync::atomic::AtomicU32,
    executed_log: Mutex<Vec<String>>,
    /// What was typed in the TextEdit or in the Calculator, and whether the panel about saving is open.
    typed: Mutex<Option<String>>,
    panel: std::sync::atomic::AtomicBool,
    /// What each look at the page finds, in order. The last one stays.
    pages: Mutex<std::collections::VecDeque<WebPage>>,
}

impl SimulatedMacController {
    pub fn new() -> Self {
        // Lets the screens for a missing permission be seen and tested without a Mac.
        Self::with_screen_access(std::env::var_os("OPENDIVE_SIM_NO_SCREEN").is_none())
    }

    pub fn with_screen_access(screen_access: bool) -> Self {
        Self {
            screen_access,
            active_app: Mutex::new("Figma".to_string()),
            window_title: Mutex::new("OpenDive Launch Deck — Figma".to_string()),
            background_window: Mutex::new(None),
            screenshots: Mutex::new(0),
            clicks_felt: Default::default(),
            #[cfg(test)]
            ignores_clicks: Default::default(),
            #[cfg(test)]
            loses_presses: Default::default(),
            #[cfg(test)]
            empty_after_opening: Default::default(),
            #[cfg(test)]
            empty_looks: Default::default(),
            executed_log: Mutex::new(Vec::new()),
            typed: Mutex::new(None),
            panel: Default::default(),
            // A page to read, to see the screens of an answer without a Mac.
            pages: Mutex::new(
                std::env::var("OPENDIVE_SIM_PAGE").map(|text| WebPage { text, loading: false, cut: false }).into_iter().collect(),
            ),
        }
    }

    #[cfg(test)]
    pub fn set_active_window(&self, app: &str, title: &str) {
        *self.active_app.lock().unwrap() = app.to_string();
        *self.window_title.lock().unwrap() = title.to_string();
    }

    #[cfg(test)]
    pub fn set_background_window(&self, app: &str, title: &str) {
        *self.background_window.lock().unwrap() = Some(VisibleWindow {
            app: app.to_string(),
            title: title.to_string(),
        });
    }

    #[cfg(test)]
    pub fn set_pages(&self, pages: impl IntoIterator<Item = WebPage>) {
        *self.pages.lock().unwrap() = pages.into_iter().collect();
    }

    fn document_elements(&self, app: &str, title: &str) -> Option<Vec<UiElement>> {
        let typed = self.typed.lock().unwrap().clone()?;
        let element = |id: usize, role: &str, text: &str, x: f64| UiElement {
            id: format!("ax-{id}"),
            role: role.into(),
            title: text.into(),
            value: None,
            bounds: Rect { x, y: 400.0, width: 80.0, height: 28.0 },
        };
        Some(match app {
            "Calculator" => vec![element(1, "AXStaticText", &typed, 40.0), element(2, "AXButton", "6", 140.0)],
            "TextEdit" if self.panel.load(std::sync::atomic::Ordering::SeqCst) => vec![
                element(1, "AXStaticText", &format!("Deseja manter o novo documento “{title}”?"), 300.0),
                element(2, "AXButton", "Apagar", 400.0),
                element(3, "AXButton", "Cancelar", 500.0),
                element(4, "AXButton", "Salvar", 600.0),
            ],
            "TextEdit" => vec![element(1, "AXTextArea", &typed, 40.0)],
            _ => return None,
        })
    }

    /// Enough of the Calculator and of the TextEdit for the tasks that run without the AI.
    fn use_document(&self, action: &AgentAction) {
        use std::sync::atomic::Ordering::SeqCst;
        let app = self.active_app.lock().unwrap().clone();
        let mut typed = self.typed.lock().unwrap();
        let close = || {
            self.panel.store(false, SeqCst);
            self.window_title.lock().unwrap().clear();
        };
        match (app.as_str(), action) {
            ("Calculator", AgentAction::TypeText { text, .. }) => {
                let sum = crate::shortcuts::plain_sum(&format!("quanto é {text}"));
                *typed = Some(sum.map(|p| p.say.rsplit("= ").next().unwrap_or_default().to_string()).unwrap_or_default());
            }
            ("TextEdit", AgentAction::PressHotkey { keys }) => match keys.last().map(String::as_str) {
                Some("n") => {
                    *typed = Some(String::new());
                    *self.window_title.lock().unwrap() = "Sem Título".to_string();
                }
                Some("w") if typed.as_deref().is_some_and(|t| !t.is_empty()) => self.panel.store(true, SeqCst),
                Some("w") => close(),
                _ => {}
            },
            ("TextEdit", AgentAction::TypeText { text, .. }) => typed.get_or_insert_default().push_str(text),
            ("TextEdit", AgentAction::Click { target_label: Some(label), .. }) if label == "Apagar" => {
                #[cfg(test)]
                if self.loses_presses.load(SeqCst) > 0 {
                    self.loses_presses.fetch_sub(1, SeqCst);
                    return;
                }
                *typed = None;
                close();
            }
            _ => {}
        }
    }

    fn page_now(&self) -> Option<WebPage> {
        let mut pages = self.pages.lock().unwrap();
        if pages.len() > 1 {
            pages.pop_front()
        } else {
            pages.front().cloned()
        }
    }

    #[cfg(test)]
    pub fn screenshots_taken(&self) -> u32 {
        *self.screenshots.lock().unwrap()
    }

    #[cfg(test)]
    pub fn executed_actions(&self) -> Vec<String> {
        self.executed_log.lock().unwrap().clone()
    }
}

#[async_trait]
impl PlatformController for SimulatedMacController {
    async fn check_permissions(&self) -> PermissionStatus {
        PermissionStatus {
            platform: format!("{} (Simulador macOS)", std::env::consts::OS),
            is_native_macos: false,
            screen_recording: self.screen_access,
            accessibility: true,
            automation_apple_events: true,
            microphone: true,
            emergency_shortcut: false, // Filled in by the check_permissions command
            outside_applications: false,
        }
    }

    async fn open_permission_pane(&self, permission: &str) -> Result<(), String> {
        self.executed_log
            .lock()
            .unwrap()
            .push(format!("open_permission_pane:{permission}"));
        Ok(())
    }

    fn can_see_screen(&self) -> bool {
        self.screen_access
    }

    async fn capture_context(
        &self,
        include_screenshot: bool,
        max_elements: usize,
    ) -> Result<ScreenContext, String> {
        let app = self.active_app.lock().unwrap().clone();
        let title = self.window_title.lock().unwrap().clone();
        if include_screenshot {
            *self.screenshots.lock().unwrap() += 1;
        }
        let mut visible_windows = vec![VisibleWindow {
            app: app.clone(),
            title: title.clone(),
        }];
        visible_windows.extend(self.background_window.lock().unwrap().clone());

        let mut elements = vec![
            UiElement {
                id: "ax-1".into(),
                role: "AXButton".into(),
                title: "Share".into(),
                value: None,
                bounds: Rect { x: 1320.0, y: 54.0, width: 78.0, height: 32.0 },
            },
            UiElement {
                id: "ax-2".into(),
                role: "AXButton".into(),
                title: "Export PNG".into(),
                value: None,
                bounds: Rect { x: 1210.0, y: 690.0, width: 184.0, height: 36.0 },
            },
            UiElement {
                id: "ax-3".into(),
                role: "AXTextField".into(),
                title: "Search Layers".into(),
                value: Some("Hero Frame".into()),
                bounds: Rect { x: 24.0, y: 96.0, width: 210.0, height: 28.0 },
            },
            UiElement {
                id: "ax-4".into(),
                role: "AXMenuItem".into(),
                title: "Layer Mask".into(),
                value: None,
                bounds: Rect { x: 420.0, y: 188.0, width: 140.0, height: 26.0 },
            },
        ];
        if let Some(own) = self.document_elements(&app, &title) {
            elements = own;
        }
        #[cfg(test)]
        {
            use std::sync::atomic::Ordering::SeqCst;
            let left = self.empty_looks.load(SeqCst);
            if left > 0 {
                self.empty_looks.store(left - 1, SeqCst);
                elements.clear();
            }
        }
        elements.truncate(max_elements);

        Ok(ScreenContext {
            timestamp: Utc::now(),
            active_app: app.clone(),
            bundle_id: format!("com.simulated.{}", app.to_lowercase().replace(' ', "")),
            window_title: title,
            screen_width: 1440,
            screen_height: 900,
            scale_factor: 2.0,
            elements,
            page: self.page_now(),
            visible_windows,
            focus: Some(format!("clique {}", self.clicks_felt.load(std::sync::atomic::Ordering::SeqCst))),
            work_frame: None,
            screenshot_base64: None,
            screenshot_mime: None,
        })
    }

    async fn execute_action(&self, action: &AgentAction) -> Result<String, String> {
        let desc = crate::safety::describe_action(action);
        self.executed_log.lock().unwrap().push(desc.clone());

        #[cfg(test)]
        let feels = !self.ignores_clicks.load(std::sync::atomic::Ordering::SeqCst);
        #[cfg(not(test))]
        let feels = true;
        if feels && matches!(action, AgentAction::Click { .. }) {
            self.clicks_felt.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }

        if feels {
            self.use_document(action);
        }

        if let AgentAction::OpenApp { app_name } = action {
            let already = std::mem::replace(&mut *self.active_app.lock().unwrap(), app_name.clone()) == *app_name;
            #[cfg(test)]
            self.empty_looks.store(self.empty_after_opening.load(std::sync::atomic::Ordering::SeqCst), std::sync::atomic::Ordering::SeqCst);
            if !already {
                let document = app_name == "TextEdit" && self.typed.lock().unwrap().is_some();
                *self.window_title.lock().unwrap() =
                    if document { "Sem Título".to_string() } else { format!("{app_name} — Janela Principal") };
            }
        }

        if let AgentAction::OpenUrl { app_name, .. } = action {
            *self.active_app.lock().unwrap() = app_name.clone().unwrap_or_else(|| "Safari".to_string());
            *self.window_title.lock().unwrap() = "Página".to_string();
        }

        Ok(format!("[Simulado] {desc}"))
    }
}
