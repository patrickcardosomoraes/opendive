use crate::models::{CliBridgeStatus, ModelPlan, ProviderKind, ProviderProfile, ScreenContext};
use crate::providers::prompt::parse_model_plan;
use base64::Engine;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;
use tokio::process::Command;

/// Extra search paths for macOS GUI bundles where shell PATH may not include Homebrew or npm globals.
fn candidate_bin_paths(binary: &str) -> Vec<PathBuf> {
    let mut candidates = vec![PathBuf::from(binary)];
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/tmp"));
    let dirs_to_check = [
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
        home.join(".local/bin"),
        home.join(".npm-global/bin"),
        home.join(".volta/bin"),
        home.join(".bun/bin"),
    ];
    for d in dirs_to_check {
        candidates.push(d.join(binary));
    }
    candidates
}

pub fn resolve_binary(binary: &str) -> Option<PathBuf> {
    // Check explicit macOS paths first
    for path in candidate_bin_paths(binary).into_iter().skip(1) {
        if path.is_file() {
            return Some(path);
        }
    }
    // Check PATH via `which`
    std::process::Command::new("which")
        .arg(binary)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()))
}

pub async fn detect_all_cli_bridges() -> Vec<CliBridgeStatus> {
    let specs = [
        (
            "claude-code-sub",
            ProviderKind::ClaudeCodeCli,
            "claude",
            "claude auth login",
            "npm install -g @anthropic-ai/claude-code",
        ),
        (
            "codex-sub",
            ProviderKind::CodexCli,
            "codex",
            "codex login",
            "npm install -g @openai/codex",
        ),
        (
            "gemini-sub",
            ProviderKind::GeminiCli,
            "gemini",
            "gemini",
            "npm install -g @google/gemini-cli",
        ),
    ];

    let mut results = Vec::new();
    for (provider_id, kind, binary, login_command, install_hint) in specs {
        let resolved = resolve_binary(binary);
        let (installed, version) = match resolved {
            Some(bin_path) => {
                let ver = tokio::time::timeout(
                    Duration::from_secs(4),
                    Command::new(&bin_path).arg("--version").output(),
                )
                .await
                .ok()
                .and_then(|r| r.ok())
                .filter(|o| o.status.success())
                .map(|o| {
                    String::from_utf8_lossy(&o.stdout)
                        .lines()
                        .next()
                        .unwrap_or("")
                        .trim()
                        .to_string()
                })
                .filter(|s| !s.is_empty());
                (true, ver)
            }
            None => (false, None),
        };

        results.push(CliBridgeStatus {
            provider_id: provider_id.to_string(),
            kind,
            binary: binary.to_string(),
            installed,
            version,
            login_command: login_command.to_string(),
            install_hint: install_hint.to_string(),
        });
    }

    results
}

/// Builds the official non-interactive invocation arguments for each subscription CLI.
pub fn build_cli_args(kind: ProviderKind, model: &str, full_prompt: &str) -> Vec<String> {
    match kind {
        ProviderKind::ClaudeCodeCli => vec![
            "-p".to_string(),
            full_prompt.to_string(),
            "--model".to_string(),
            model.to_string(),
            "--output-format".to_string(),
            "text".to_string(),
            "--no-session-persistence".to_string(),
            // No hooks, plugins, MCP servers or skills of the person's own setup: here the CLI only
            // reads one picture and answers.
            "--safe-mode".to_string(),
        ],
        ProviderKind::CodexCli => vec![
            "exec".to_string(),
            "--model".to_string(),
            model.to_string(),
            "--skip-git-repo-check".to_string(),
            "--sandbox".to_string(),
            "read-only".to_string(),
            "--ephemeral".to_string(),
            "--ignore-user-config".to_string(),
            // Choosing the next click needs no long reflection.
            "-c".to_string(),
            "model_reasoning_effort=\"low\"".to_string(),
            full_prompt.to_string(),
        ],
        ProviderKind::GeminiCli => vec![
            "-m".to_string(),
            model.to_string(),
            "-p".to_string(),
            full_prompt.to_string(),
        ],
        _ => Vec::new(),
    }
}

/// Private folder for one CLI call, removed on drop. An emergency stop drops the call halfway,
/// and the screenshot must not stay behind. It is also the working folder: opened from the Dock,
/// the app runs in "/", which would let the CLI read the whole disk.
pub(super) struct CallDir(PathBuf);

impl CallDir {
    pub(super) fn path(&self) -> &std::path::Path {
        &self.0
    }

    pub(super) fn create() -> Result<Self, String> {
        let path = std::env::temp_dir().join(format!("opendive-cli-{}", uuid::Uuid::new_v4()));
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder
            .create(&path)
            .map_err(|e| format!("Falha ao preparar a chamada da IA: {e}"))?;
        Ok(Self(path))
    }
}

impl Drop for CallDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Invokes an official vendor CLI (Claude Code, Codex CLI, Gemini CLI) authenticated via the user's own subscription.
pub async fn call_subscription_cli(
    profile: &ProviderProfile,
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
    context: &ScreenContext,
) -> Result<ModelPlan, String> {
    let binary_name = profile.cli_binary.as_deref().unwrap_or(match profile.kind {
        ProviderKind::ClaudeCodeCli => "claude",
        ProviderKind::CodexCli => "codex",
        ProviderKind::GeminiCli => "gemini",
        _ => return Err("Provedor não é um CLI de assinatura.".to_string()),
    });

    let bin_path = resolve_binary(binary_name).ok_or_else(|| {
        format!(
            "Não encontrei o programa {} neste Mac. Instale e faça o login em Ajustes, IA.",
            binary_name
        )
    })?;

    // If we have a screenshot, write a short-lived temp file so multimodal CLIs can inspect it if needed
    let call_dir = CallDir::create()?;
    let mut temp_screenshot: Option<PathBuf> = None;
    if let Some(ref b64) = context.screenshot_base64 {
        if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(b64) {
            let p = call_dir.0.join("screen.jpg");
            if fs::write(&p, bytes).is_ok() {
                temp_screenshot = Some(p);
            }
        }
    }

    let enriched_user_prompt = match temp_screenshot {
        Some(ref img_path) => format!(
            "{user_prompt}\nSCREENSHOT FILE PATH: {}\n",
            img_path.to_string_lossy()
        ),
        None => user_prompt.to_string(),
    };
    let combined_prompt = format!("{system_prompt}\n\n---\n\n{enriched_user_prompt}");
    let mut args = build_cli_args(profile.kind, model, &combined_prompt);

    // Restrict Claude Code built-in tools so it never hangs waiting on interactive Bash permission,
    // allowing only Read, in the call folder, when a screenshot file is attached.
    if profile.kind == ProviderKind::ClaudeCodeCli {
        args.push("--tools".to_string());
        args.push(if temp_screenshot.is_some() { "Read" } else { "" }.to_string());
    }

    // Attach image flag for Codex CLI (`--image <path>`) when screenshot exists
    if profile.kind == ProviderKind::CodexCli {
        if let Some(ref img_path) = temp_screenshot {
            args.insert(1, "--image".to_string());
            args.insert(2, img_path.to_string_lossy().to_string());
        }
    }

    let mut cmd = Command::new(&bin_path);
    cmd.args(&args)
        .current_dir(&call_dir.0)
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);

    let output_res = tokio::time::timeout(Duration::from_secs(75), cmd.output()).await;

    drop(call_dir);

    let output = output_res
        .map_err(|_| format!("O programa {binary_name} demorou demais para responder. Tente de novo."))?
        .map_err(|e| format!("Não consegui abrir o programa {binary_name}: {e}"))?;

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();

    if !output.status.success() {
        if super::is_model_refusal(&format!("{stderr}\n{stdout}")) {
            return Err(super::refusal(&profile.name, 404, Some(model)));
        }
        return Err(format!(
            "O programa {binary_name} deu erro. Confira se você já fez o login da assinatura. Detalhe: {}",
            if stderr.is_empty() { stdout } else { stderr }.chars().take(300).collect::<String>()
        ));
    }

    parse_model_plan(&stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn call_folder_disappears_even_when_the_call_is_dropped() {
        let dir = CallDir::create().unwrap();
        let path = dir.0.clone();
        fs::write(path.join("screen.jpg"), b"x").unwrap();
        drop(dir);
        assert!(!path.exists());
    }

    #[test]
    fn builds_expected_official_cli_flags() {
        let claude_args = build_cli_args(ProviderKind::ClaudeCodeCli, "sonnet", "hello");
        assert_eq!(claude_args[0], "-p");
        assert!(claude_args.contains(&"--output-format".to_string()));

        let codex_args = build_cli_args(ProviderKind::CodexCli, "gpt-5.4", "hello");
        assert_eq!(codex_args[0], "exec");
        assert!(codex_args.contains(&"--skip-git-repo-check".to_string()));

        let gemini_args = build_cli_args(ProviderKind::GeminiCli, "gemini-2.5-pro", "hello");
        assert_eq!(gemini_args[0], "-m");
        assert!(gemini_args.contains(&"-p".to_string()));
    }
}
