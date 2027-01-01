//! The person shows a task once. What they do is kept in memory, and only the steps become a file,
//! after they looked at them and chose to keep them.

use crate::agent::repeat::WIDE_LOOK;
use crate::macos::PlatformController;
use crate::models::{SafetyPolicy, ScreenContext};
use crate::recipe::{draft, Act, Moment, Recipe};
use crate::safety::check_app_blocklist;
use serde::Serialize;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, oneshot};

const LOOK_AGAIN: Duration = Duration::from_millis(700);
const MOST_MOMENTS: usize = 80;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TeachEvent {
    Act { text: String },
    /// A protected app is in front: nothing is being kept.
    Private { on: bool },
}

pub struct Teaching {
    end: oneshot::Sender<()>,
    result: oneshot::Receiver<Result<Recipe, String>>,
}

impl Teaching {
    /// Stops watching and gives back the steps. Dropped without this, everything is forgotten.
    pub async fn finish(self) -> Result<Recipe, String> {
        let _ = self.end.send(());
        self.result.await.map_err(|_| "A demonstração se perdeu. Mostre de novo.".to_string())?
    }
}

/// A look at the screen, with when it started and ended.
struct Snapshot {
    ended: Instant,
    screen: ScreenContext,
}

pub fn start(
    mac: Arc<dyn PlatformController>,
    policy: SafetyPolicy,
    tell: impl Fn(TeachEvent) + Send + 'static,
) -> Result<Teaching, String> {
    let (acts, mut done) = mpsc::unbounded_channel();
    let watching = mac.watch_person(acts)?;
    let (end, mut is_over) = oneshot::channel::<()>();
    let (give, result) = oneshot::channel();
    tokio::spawn(async move {
        let mut moments: Vec<Moment> = Vec::new();
        // The last two looks: the newest one may already be of the page that the click opened.
        let mut looks: Vec<Snapshot> = Vec::new();
        let mut private = false;
        let look = || async { mac.capture_context(false, WIDE_LOOK).await.ok() };
        let mut watching = Some(watching);
        let mut last_look = Instant::now() - LOOK_AGAIN;
        loop {
            let next = if watching.is_some() {
                tokio::select! {
                    biased;
                    ended = &mut is_over => {
                        if ended.is_err() {
                            return;
                        }
                        // What was being written comes out when the watching ends.
                        watching = None;
                        continue;
                    }
                    act = done.recv() => act,
                    _ = tokio::time::sleep(LOOK_AGAIN.saturating_sub(last_look.elapsed())) => {
                        if let Some(screen) = look().await {
                            let is_private = check_app_blocklist(&screen, &policy).is_some();
                            if is_private != private {
                                private = is_private;
                                tell(TeachEvent::Private { on: private });
                            }
                            if private {
                                looks.clear();
                            } else {
                                looks.push(Snapshot { ended: Instant::now(), screen });
                                let extra = looks.len().saturating_sub(2);
                                looks.drain(..extra);
                            }
                        }
                        last_look = Instant::now();
                        continue;
                    }
                }
            } else {
                tokio::time::timeout(Duration::from_millis(900), done.recv()).await.ok().flatten()
            };
            let Some((at, act)) = next else { break };
            // Copying and writing leave the page as it is, so the look of now has more to say.
            let screen = match &act {
                Act::Copied { .. } | Act::Wrote { .. } | Act::Secret => look().await,
                _ => looks.iter().rev().find(|l| l.ended <= at).or(looks.first()).map(|l| l.screen.clone()),
            };
            last_look = Instant::now() - LOOK_AGAIN;
            let Some(screen) = screen.filter(|s| !private && check_app_blocklist(s, &policy).is_none()) else { continue };
            if moments.len() < MOST_MOMENTS {
                // Selecting a text to copy starts with a press on it, which says nothing to the person.
                if !matches!(&act, Act::Click { role, title } if role == "AXStaticText" || title.trim().is_empty()) {
                    tell(TeachEvent::Act { text: act.told() });
                }
                moments.push(Moment { act, screen });
            }
        }
        let recipe = match look().await.filter(|s| check_app_blocklist(s, &policy).is_none()).or(moments.last().map(|m| m.screen.clone())) {
            Some(end) => draft(&moments, &end),
            None => Err("Não vi nenhum passo. Clique e copie como faria normalmente, e depois toque em Terminar.".into()),
        };
        let _ = give.send(recipe);
    });
    Ok(Teaching { end, result })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::macos::sim::SimulatedMacController;
    use std::sync::Mutex;

    #[tokio::test]
    async fn follows_the_person_until_they_say_it_is_over() {
        let told = Arc::new(Mutex::new(Vec::new()));
        let log = told.clone();
        let mac = Arc::new(SimulatedMacController::with_notes());
        let teaching = start(mac, SafetyPolicy::default(), move |e| log.lock().unwrap().push(e)).unwrap();
        tokio::time::sleep(Duration::from_millis(4700)).await;
        let recipe = teaching.finish().await.unwrap();
        assert_eq!(recipe.items, ["1042", "1043", "1044", "1045", "1046"]);
        assert_eq!(recipe.steps.len(), 5);
        let act = |t: &str| TeachEvent::Act { text: t.into() };
        assert_eq!(*told.lock().unwrap(), [act("Clicou em “Nota 1042”"), act("Copiou “Tecidos Aurora”"), act("Copiou “R$ 1.250,00”")]);
    }

    #[tokio::test]
    async fn keeps_nothing_while_a_protected_app_is_in_front() {
        let told = Arc::new(Mutex::new(Vec::new()));
        let log = told.clone();
        let mut policy = SafetyPolicy::default();
        policy.blocked_apps.push("Safari".into());
        let teaching = start(Arc::new(SimulatedMacController::with_notes()), policy, move |e| log.lock().unwrap().push(e)).unwrap();
        tokio::time::sleep(Duration::from_millis(1800)).await;
        assert!(teaching.finish().await.is_err());
        assert_eq!(*told.lock().unwrap(), [TeachEvent::Private { on: true }]);
    }
}
