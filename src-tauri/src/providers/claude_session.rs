//! One Claude Code process for a whole task, instead of one per step.
//!
//! Before, each step opened the program again and made two model calls: one to ask for the picture
//! file, one to answer. Here the process stays open, the picture goes with the message and the
//! answer arrives while it is being written.

use super::cli_bridges::CallDir;
use super::programs;
use super::prompt::partial_say;
use serde_json::{json, Value};
use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout};
use tokio::sync::mpsc::UnboundedSender;

/// Silence for this long means the call is lost.
const SILENCE_LIMIT: Duration = Duration::from_secs(45);
/// A process opened ahead of time is closed after this long without use.
const SPARE_LIFE: Duration = Duration::from_secs(240);

pub struct ClaudeSession {
    key: String,
    child: Child,
    stdin: ChildStdin,
    lines: Lines<BufReader<ChildStdout>>,
    errors: Arc<Mutex<String>>,
    _dir: CallDir,
}

fn session_key(bin: &Path, model: &str, system_prompt: &str) -> String {
    format!("{}\n{model}\n{system_prompt}", bin.display())
}

pub fn session_args(model: &str, system_prompt: &str) -> Vec<String> {
    [
        "-p",
        "--model",
        model,
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--include-partial-messages",
        "--verbose",
        "--no-session-persistence",
        // No hooks, plugins, MCP servers or skills of the person's own setup, and no tools at all:
        // here the program only answers.
        "--safe-mode",
        "--tools",
        "",
        // Choosing the next click needs no long reflection.
        "--effort",
        "low",
        "--system-prompt",
        system_prompt,
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

impl ClaudeSession {
    fn start(bin: &Path, model: &str, system_prompt: &str) -> Result<Self, String> {
        let dir = CallDir::create()?;
        let mut child = programs::command(bin)
            .args(session_args(model, system_prompt))
            .current_dir(dir.path())
            .env("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| format!("Não consegui abrir o programa claude: {e}"))?;
        let gone = || "Não consegui conversar com o programa claude.".to_string();
        let stdin = child.stdin.take().ok_or_else(gone)?;
        let lines = BufReader::new(child.stdout.take().ok_or_else(gone)?).lines();
        let errors = Arc::new(Mutex::new(String::new()));
        if let Some(mut stderr) = child.stderr.take() {
            let errors = errors.clone();
            tokio::spawn(async move {
                let mut chunk = [0u8; 1024];
                while let Ok(n @ 1..) = stderr.read(&mut chunk).await {
                    let mut text = errors.lock().unwrap();
                    if text.len() < 2000 {
                        text.push_str(&String::from_utf8_lossy(&chunk[..n]));
                    }
                }
            });
        }
        Ok(Self {
            key: session_key(bin, model, system_prompt),
            child,
            stdin,
            lines,
            errors,
            _dir: dir,
        })
    }

    fn is_alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    fn failure(&self, detail: &str) -> String {
        let errors = self.errors.lock().unwrap();
        let detail = if detail.trim().is_empty() { errors.trim() } else { detail.trim() };
        let detail: String = detail.chars().take(300).collect();
        if detail.contains("/login") || detail.to_lowercase().contains("not logged in") {
            return "O Claude pediu login. Rode claude auth login no Terminal e tente de novo.".to_string();
        }
        if detail.contains("unknown option") {
            return super::with_detail(&programs::too_old("claude", None), Some(&detail));
        }
        if super::is_model_refusal(&detail) {
            return super::refusal("O Claude", 404, Some(&detail));
        }
        super::with_detail("O Claude não respondeu. Tente de novo.", Some(&detail))
    }

    /// Sends one message and returns the whole answer. `on_say` gets the sentence for the person
    /// as it grows.
    pub async fn ask(
        &mut self,
        text: &str,
        picture: Option<(&str, &str)>,
        on_say: &UnboundedSender<String>,
    ) -> Result<String, String> {
        let mut content = Vec::new();
        if let Some((mime, data)) = picture {
            content.push(json!({
                "type": "image",
                "source": { "type": "base64", "media_type": mime, "data": data }
            }));
        }
        content.push(json!({ "type": "text", "text": text }));
        let message = json!({
            "type": "user",
            "message": { "role": "user", "content": content },
            "parent_tool_use_id": null
        });
        let sent = async {
            self.stdin.write_all(message.to_string().as_bytes()).await?;
            self.stdin.write_all(b"\n").await?;
            self.stdin.flush().await
        };
        if sent.await.is_err() {
            tokio::time::sleep(Duration::from_millis(50)).await;
            return Err(self.failure(""));
        }

        let mut answer = String::new();
        let mut last_say = String::new();
        loop {
            let line = tokio::time::timeout(SILENCE_LIMIT, self.lines.next_line())
                .await
                .map_err(|_| "O Claude demorou demais para responder. Tente de novo.".to_string())?;
            let Ok(Some(line)) = line else {
                tokio::time::sleep(Duration::from_millis(50)).await;
                return Err(self.failure(""));
            };
            let Ok(event) = serde_json::from_str::<Value>(&line) else { continue };
            match event["type"].as_str() {
                Some("stream_event") => {
                    if let Some(piece) = event["event"]["delta"]["text"].as_str() {
                        answer.push_str(piece);
                        if let Some(say) = partial_say(&answer).filter(|s| *s != last_say) {
                            let _ = on_say.send(say.clone());
                            last_say = say;
                        }
                    }
                }
                Some("result") => {
                    let result = event["result"].as_str().unwrap_or_default();
                    if event["is_error"].as_bool().unwrap_or(false) {
                        return Err(self.failure(result));
                    }
                    return Ok(if result.is_empty() { answer } else { result.to_string() });
                }
                _ => {}
            }
        }
    }
}

/// Keeps one process open and ready, so the first step does not wait for the program to start.
/// It sends nothing until there is a task, so it uses no quota.
#[derive(Clone, Default)]
pub struct ClaudePool {
    spare: Arc<Mutex<Option<(ClaudeSession, Instant)>>>,
}

impl ClaudePool {
    pub fn prepare(&self, bin: &Path, model: &str, system_prompt: &str) {
        let key = session_key(bin, model, system_prompt);
        {
            let mut spare = self.spare.lock().unwrap();
            if let Some((session, since)) = spare.as_mut() {
                if session.key == key && session.is_alive() {
                    *since = Instant::now();
                    return;
                }
            }
            *spare = ClaudeSession::start(bin, model, system_prompt)
                .ok()
                .map(|s| (s, Instant::now()));
        }
        let spare = self.spare.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(SPARE_LIFE / 4).await;
                let mut spare = spare.lock().unwrap();
                match spare.as_ref() {
                    Some((session, since)) if session.key == key => {
                        if since.elapsed() > SPARE_LIFE {
                            *spare = None;
                            return;
                        }
                    }
                    _ => return,
                }
            }
        });
    }

    pub fn take(&self, bin: &Path, model: &str, system_prompt: &str) -> Result<ClaudeSession, String> {
        let key = session_key(bin, model, system_prompt);
        let ready = self.spare.lock().unwrap().take().map(|(session, _)| session);
        if let Some(mut session) = ready {
            if session.key == key && session.is_alive() {
                return Ok(session);
            }
        }
        ClaudeSession::start(bin, model, system_prompt)
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// A stand-in program that answers in the same format and counts its turns.
    fn fake_claude(dir: &Path, body: &str) -> std::path::PathBuf {
        let path = dir.join("claude");
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[tokio::test]
    async fn keeps_one_process_for_many_questions_and_streams_the_sentence() {
        let dir = tempfile::tempdir().unwrap();
        let bin = fake_claude(
            dir.path(),
            r#"n=0
while read -r line; do
  n=$((n+1))
  echo '{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"{\"say\":\"Abrindo o"}}}'
  echo '{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":" Safari\",\"done\":true}"}}}'
  echo "{\"type\":\"result\",\"is_error\":false,\"result\":\"turno $n\"}"
done"#,
        );
        let mut session = ClaudePool::default().take(&bin, "haiku", "regras").unwrap();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        assert_eq!(session.ask("um", None, &tx).await.unwrap(), "turno 1");
        assert_eq!(session.ask("dois", Some(("image/jpeg", "AAAA")), &tx).await.unwrap(), "turno 2");
        assert_eq!(rx.recv().await.unwrap(), "Abrindo o");
        assert_eq!(rx.recv().await.unwrap(), "Abrindo o Safari");
    }

    #[tokio::test]
    async fn says_what_to_do_when_the_program_asks_for_login() {
        let dir = tempfile::tempdir().unwrap();
        let bin = fake_claude(dir.path(), "echo 'Not logged in' >&2; exit 1");
        let mut session = ClaudePool::default().take(&bin, "haiku", "regras").unwrap();
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let err = session.ask("oi", None, &tx).await.unwrap_err();
        assert!(err.contains("claude auth login"), "{err}");
    }

    #[test]
    fn the_session_has_no_tools() {
        let args = session_args("haiku", "regras");
        let tools = args.iter().position(|a| a == "--tools").unwrap();
        assert_eq!(args[tools + 1], "");
        assert!(args.contains(&"--safe-mode".to_string()));
    }
}
