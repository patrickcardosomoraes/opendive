use crate::models::{CliBridgeStatus, ModelPlan, ProviderKind, ProviderProfile, ScreenContext};
use crate::providers::programs;
use crate::providers::prompt::parse_model_plan;
use base64::Engine;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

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
        // Looks again every time: this is what "procurar de novo" asks for.
        let program = programs::search(binary).await;
        results.push(CliBridgeStatus {
            provider_id: provider_id.to_string(),
            kind,
            binary: binary.to_string(),
            installed: program.is_some(),
            version: program
                .as_ref()
                .and_then(|p| p.version)
                .map(|(major, minor, patch)| format!("{major}.{minor}.{patch}")),
            outdated: program.as_ref().is_some_and(|p| p.is_too_old(binary)),
            update_command: program.map(|p| p.update_command(binary)),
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

    let bin_path = programs::usable(binary_name).await?;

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

    let mut cmd = programs::command(&bin_path);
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
        return Err(failure(profile, binary_name, &format!("{stderr}\n{stdout}")));
    }

    parse_model_plan(&stdout)
}

/// Says what to do, and keeps the program's own words for who wants the detail.
fn failure(profile: &ProviderProfile, binary: &str, output: &str) -> String {
    let text = output.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| text.contains(w));
    let what = if has(&["unexpected argument", "newer version of", "upgrade to the latest"]) {
        programs::too_old(binary, None)
    } else if has(&["error loading config", "failed to deserialize"]) {
        format!("O programa {binary} não abriu por causa de um erro nas configurações dele neste Mac.")
    } else if super::is_model_refusal(output) {
        return super::refusal(ai_name(profile), 404, Some(output));
    } else if has(&["not logged in", "401", "unauthorized", "codex login"]) {
        format!("{} pediu login. O comando para entrar está em Ajustes, IA.", ai_name(profile))
    } else if has(&["usage limit", "rate limit", "quota", "429"]) {
        return super::refusal(ai_name(profile), 429, Some(output));
    } else {
        format!("{} não conseguiu responder. Tente de novo.", ai_name(profile))
    };
    super::with_detail(&what, Some(output))
}

fn ai_name(profile: &ProviderProfile) -> &'static str {
    match profile.kind {
        ProviderKind::CodexCli => "ChatGPT",
        ProviderKind::GeminiCli => "Gemini",
        _ => "Claude",
    }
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

    #[test]
    fn a_failed_call_says_the_cause_and_not_always_the_login() {
        let profile = crate::models::default_providers().into_iter().find(|p| p.id == "codex-sub").unwrap();
        let say = |output: &str| failure(&profile, "codex", output);
        let old = say("error: unexpected argument '--ephemeral' found");
        assert!(old.starts_with("O programa codex deste Mac está desatualizado"), "{old}");
        assert!(!old.contains("login"));
        assert!(say("The 'x' model requires a newer version of Codex.").contains("desatualizado"));
        assert!(say("Error: Not logged in. Run `codex login`").contains("pediu login"));
        assert!(say("You've hit your usage limit.").contains("cota"));
        assert!(say("The 'x' model is not supported").contains("Troque o modelo"));
        assert!(say("Error loading configuration: missing field `command` in `mcp_servers.x`").contains("configurações"));
        assert!(say("algo estranho").contains("Tente de novo"));
    }
}
