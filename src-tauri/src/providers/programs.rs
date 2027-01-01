//! Finds the AI programs installed on this Mac. There can be several copies of the same one, from
//! different installers, and an old copy refuses today's options and models: the newest is used.

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tokio::process::Command;

pub type Version = (u32, u32, u32);

#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub path: PathBuf,
    /// Unknown when the program does not answer `--version`.
    pub version: Option<Version>,
}

/// The oldest version that takes the options used here and the current models.
fn oldest_usable(binary: &str) -> Version {
    match binary {
        // `--ignore-user-config` came in 0.122, and GPT-6.2 Sol asks for 0.166.
        "codex" => (0, 166, 0),
        // `--safe-mode`
        "claude" => (2, 1, 170),
        _ => (0, 0, 0),
    }
}

impl Program {
    pub fn is_too_old(&self, binary: &str) -> bool {
        self.version.is_some_and(|v| v < oldest_usable(binary))
    }

    /// The command that updates this copy, by where it was installed.
    pub fn update_command(&self, binary: &str) -> String {
        let real = self.path.canonicalize().unwrap_or_else(|_| self.path.clone());
        let real = real.to_string_lossy();
        let package = match binary {
            "claude" => "@anthropic-ai/claude-code",
            "gemini" => "@google/gemini-cli",
            _ => "@openai/codex",
        };
        if let Some(cask) = folder_after(&real, "/Caskroom/") {
            format!("brew upgrade --cask {cask}")
        } else if let Some(formula) = folder_after(&real, "/Cellar/") {
            // Homebrew has a formula and a cask with the same name.
            format!("brew upgrade --formula {formula}")
        } else if real.contains("/.bun/") {
            format!("bun install -g {package}@latest")
        } else if real.contains("/.volta/") {
            format!("volta install {package}@latest")
        } else if real.contains("/pnpm/") {
            format!("pnpm add -g {package}@latest")
        } else if binary == "claude" {
            "claude update".to_string()
        } else {
            format!("npm install -g {package}@latest")
        }
    }
}

fn folder_after<'a>(path: &'a str, marker: &str) -> Option<&'a str> {
    path.split_once(marker)?.1.split('/').next().filter(|name| !name.is_empty())
}

/// An app opened from the Dock does not get the folders of the person's Terminal.
fn folders(home: &Path) -> Vec<PathBuf> {
    let mut folders = vec![PathBuf::from("/opt/homebrew/bin"), PathBuf::from("/usr/local/bin")];
    for known in [
        ".local/bin",
        ".claude/local",
        ".npm-global/bin",
        ".volta/bin",
        ".bun/bin",
        "Library/pnpm",
        "Library/pnpm/bin",
    ] {
        folders.push(home.join(known));
    }
    // One folder per installed Node version.
    for (versions, bin) in [
        (".nvm/versions/node", "bin"),
        (".local/share/mise/installs/node", "bin"),
        (".asdf/installs/nodejs", "bin"),
        ("Library/Application Support/fnm/node-versions", "installation/bin"),
    ] {
        let found = std::fs::read_dir(home.join(versions)).into_iter().flatten().flatten();
        folders.extend(found.map(|entry| entry.path().join(bin)));
    }
    if let Some(path) = std::env::var_os("PATH") {
        folders.extend(std::env::split_paths(&path).filter(|p| p.is_absolute()));
    }
    // The ChatGPT app brings its own copy and keeps it up to date.
    for app in ["ChatGPT.app", "Codex.app"] {
        let resources = Path::new("/Applications").join(app).join("Contents/Resources");
        folders.push(resources.join("codex-cli/bin"));
        folders.push(resources);
    }
    folders
}

fn copies(binary: &str, folders: &[PathBuf]) -> Vec<PathBuf> {
    let mut seen = Vec::new();
    let mut found = Vec::new();
    for path in folders.iter().map(|folder| folder.join(binary)).filter(|p| is_program(p)) {
        let real = path.canonicalize().unwrap_or_else(|_| path.clone());
        if !seen.contains(&real) {
            seen.push(real);
            found.push(path);
        }
    }
    found
}

/// The copies that the person's Terminal knows, aliases included. It runs their own shell setup,
/// which can be slow, so it is only asked when the usual folders have no good copy.
async fn copies_in_terminal(binary: &str) -> Vec<PathBuf> {
    let shell = std::env::var_os("SHELL").unwrap_or_else(|| OsString::from("/bin/zsh"));
    let mut ask = Command::new(shell);
    ask.args(["-lic", r#"type -a "$1""#, "opendive", binary])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    match tokio::time::timeout(Duration::from_secs(6), ask.output()).await {
        Ok(Ok(answer)) => paths_in(binary, &String::from_utf8_lossy(&answer.stdout)),
        _ => Vec::new(),
    }
}

/// "codex is /opt/homebrew/bin/codex", "codex is an alias for /Applications/ChatGPT.app/.../codex"
fn paths_in(binary: &str, answer: &str) -> Vec<PathBuf> {
    let name = format!("/{binary}");
    answer
        .lines()
        .filter_map(|line| line.get(line.find('/')?..=line.rfind(&name)? + name.len() - 1))
        .map(PathBuf::from)
        .filter(|path| is_program(path))
        .collect()
}

fn is_program(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// Opens a program with the folder where it lives in the PATH: the ones installed by npm look for
/// the `node` beside them.
pub fn command(program: &Path) -> Command {
    let mut path: Vec<PathBuf> = program.parent().map(Path::to_path_buf).into_iter().collect();
    path.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    if let Some(current) = std::env::var_os("PATH") {
        path.extend(std::env::split_paths(&current));
    }
    let mut command = Command::new(program);
    command.env("PATH", std::env::join_paths(path).unwrap_or_else(|_| OsString::from("/usr/bin:/bin")));
    command
}

async fn version_of(program: &Path) -> Option<Version> {
    let mut ask = command(program);
    ask.arg("--version").stdin(std::process::Stdio::null()).kill_on_drop(true);
    let answer = tokio::time::timeout(Duration::from_secs(5), ask.output()).await.ok()?.ok()?;
    parse_version(&String::from_utf8_lossy(&answer.stdout))
}

/// "codex-cli 0.180.0", "2.1.358 (Claude Code)", "0.181.0-alpha.2"
fn parse_version(text: &str) -> Option<Version> {
    text.split_whitespace().find_map(|word| {
        let mut parts = word.trim_start_matches('v').split(['.', '-', '+']).map(|n| n.parse::<u32>().ok());
        Some((parts.next()??, parts.next()??, parts.next()??))
    })
}

async fn newest(paths: Vec<PathBuf>) -> Option<Program> {
    // All at once: each program can take a while to open.
    let asked: Vec<_> = paths
        .into_iter()
        .map(|path| tokio::spawn(async move { (version_of(&path).await, path) }))
        .collect();
    let mut best: Option<Program> = None;
    for answer in asked {
        let Ok((version, path)) = answer.await else { continue };
        // On a tie, the first one found stays.
        if best.as_ref().is_none_or(|b| version > b.version) {
            best = Some(Program { path, version });
        }
    }
    best
}

fn chosen() -> &'static Mutex<HashMap<String, Program>> {
    static CHOSEN: OnceLock<Mutex<HashMap<String, Program>>> = OnceLock::new();
    CHOSEN.get_or_init(Default::default)
}

/// Looks again at every copy, for when the person has just installed or updated one.
pub async fn search(binary: &str) -> Option<Program> {
    let home = dirs::home_dir().unwrap_or_default();
    let mut found = newest(copies(binary, &folders(&home))).await;
    if found.as_ref().is_none_or(|p| p.is_too_old(binary)) {
        let mut paths = copies_in_terminal(binary).await;
        paths.extend(found.map(|p| p.path));
        found = newest(paths).await;
    }
    let mut chosen = chosen().lock().unwrap();
    match &found {
        // An old copy is not remembered: after the update, the next try finds the new one.
        Some(program) if program.version.is_some() && !program.is_too_old(binary) => {
            chosen.insert(binary.to_string(), program.clone());
        }
        _ => {
            chosen.remove(binary);
        }
    }
    found
}

/// The copy to use, or what the person has to do to have one.
pub async fn usable(binary: &str) -> Result<PathBuf, String> {
    let known = chosen().lock().unwrap().get(binary).cloned();
    let program = match known.filter(|p| is_program(&p.path)) {
        Some(program) => program,
        None => search(binary)
            .await
            .ok_or_else(|| format!("Não encontrei o programa {binary} neste Mac. Instale e faça o login em Ajustes, IA."))?,
    };
    if program.is_too_old(binary) {
        return Err(too_old(binary, program.version));
    }
    Ok(program.path)
}

/// What Codex offers its AI and has no use here: running commands, opening files, calling other
/// tools. Here it only answers, about pages that anyone can have written.
const UNNEEDED: [&str; 13] = [
    "shell_tool",
    "unified_exec",
    "apps",
    "image_generation",
    "browser_use",
    "computer_use",
    "view_image",
    "goals",
    "plugins",
    "tool_suggest",
    "sleep_tool",
    "hooks",
    "multi_agent",
];

/// The options that take those tools away. Each version has its own list and refuses a name it does
/// not know, so the program is asked first, once per copy.
pub async fn unneeded_tools(codex: &Path) -> Vec<String> {
    static KNOWN: OnceLock<Mutex<HashMap<PathBuf, Vec<String>>>> = OnceLock::new();
    let known = KNOWN.get_or_init(Default::default);
    if let Some(options) = known.lock().unwrap().get(codex) {
        return options.clone();
    }
    let mut ask = command(codex);
    ask.args(["features", "list"]).stdin(std::process::Stdio::null()).kill_on_drop(true);
    let list = match tokio::time::timeout(Duration::from_secs(5), ask.output()).await {
        Ok(Ok(answer)) if answer.status.success() => String::from_utf8_lossy(&answer.stdout).into_owned(),
        // Asked again next time. The call goes on with the read-only sandbox alone.
        _ => return Vec::new(),
    };
    let options = tools_off(&list);
    known.lock().unwrap().insert(codex.to_path_buf(), options.clone());
    options
}

fn tools_off(list: &str) -> Vec<String> {
    let names: Vec<&str> = list.lines().filter_map(|line| line.split_whitespace().next()).collect();
    UNNEEDED
        .iter()
        .filter(|name| names.contains(name))
        .flat_map(|name| ["--disable".to_string(), name.to_string()])
        .collect()
}

pub fn too_old(binary: &str, version: Option<Version>) -> String {
    let version = version.map(|(a, b, c)| format!(" ({a}.{b}.{c})")).unwrap_or_default();
    format!("O programa {binary} deste Mac está desatualizado{version}. O comando para atualizar está em Ajustes, IA.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn fake(folder: &Path, version: &str) -> PathBuf {
        std::fs::create_dir_all(folder).unwrap();
        let path = folder.join("codex");
        std::fs::write(&path, format!("#!/bin/sh\necho 'codex-cli {version}'\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[test]
    fn turns_off_only_the_tools_this_copy_knows() {
        let list = "apps    stable   true\nshell_tool   stable  true\nshell_tool_x  stable true\n";
        assert_eq!(tools_off(list), ["--disable", "shell_tool", "--disable", "apps"]);
        assert!(tools_off("").is_empty());
    }

    #[test]
    fn reads_the_version_of_each_program() {
        assert_eq!(parse_version("codex-cli 0.180.0\n"), Some((0, 180, 0)));
        assert_eq!(parse_version("2.1.358 (Claude Code)"), Some((2, 1, 358)));
        assert_eq!(parse_version("codex-cli 0.181.0-alpha.2"), Some((0, 181, 0)));
        assert_eq!(parse_version("erro"), None);
    }

    #[tokio::test]
    async fn uses_the_newest_copy_even_when_an_old_one_comes_first() {
        let dir = tempfile::tempdir().unwrap();
        let (old, new) = (dir.path().join("a"), dir.path().join("b"));
        fake(&old, "0.36.0");
        let expected = fake(&new, "0.180.0");
        std::os::unix::fs::symlink(&expected, dir.path().join("codex")).unwrap();
        // A folder with a file that is not a program does not count.
        std::fs::create_dir_all(dir.path().join("c")).unwrap();
        std::fs::write(dir.path().join("c/codex"), "").unwrap();

        let found = copies("codex", &[old, new, dir.path().to_path_buf(), dir.path().join("c")]);
        assert_eq!(found.len(), 2);
        let best = newest(found).await.unwrap();
        assert_eq!(best, Program { path: expected, version: Some((0, 180, 0)) });
        assert!(!best.is_too_old("codex"));
    }

    #[test]
    fn finds_the_paths_in_what_the_terminal_answers() {
        let dir = tempfile::tempdir().unwrap();
        let app = fake(&dir.path().join("Meu App.app/bin"), "0.180.0");
        let old = fake(&dir.path().join("old"), "0.20.0");
        let answer = format!(
            "bem-vindo\ncodex is an alias for {}\ncodex is aliased to `{} --search'\ncodex is {}\ncodex is /nao/existe/codex\n",
            app.display(), app.display(), old.display()
        );
        assert_eq!(paths_in("codex", &answer), [app.clone(), app, old]);
        assert!(paths_in("codex", "codex not found").is_empty());
    }

    #[tokio::test]
    async fn an_old_copy_alone_asks_for_the_update() {
        let dir = tempfile::tempdir().unwrap();
        fake(dir.path(), "0.36.0");
        let only = newest(copies("codex", &[dir.path().to_path_buf()])).await.unwrap();
        assert!(only.is_too_old("codex"));
        let message = too_old("codex", only.version);
        assert!(message.contains("0.36.0") && message.contains("Ajustes, IA"), "{message}");
        // A program that does not tell its version gets a chance.
        assert!(!Program { path: only.path, version: None }.is_too_old("codex"));
    }

    #[test]
    fn the_update_command_follows_the_installer() {
        let command = |path: &str, binary: &str| Program { path: path.into(), version: None }.update_command(binary);
        assert_eq!(command("/opt/homebrew/Caskroom/codex/0.36.0/codex", "codex"), "brew upgrade --cask codex");
        assert_eq!(command("/opt/homebrew/Cellar/codex/0.36.0/bin/codex", "codex"), "brew upgrade --formula codex");
        assert_eq!(command("/x/lib/node_modules/@openai/codex/bin/codex.js", "codex"), "npm install -g @openai/codex@latest");
        assert_eq!(command("/x/.local/share/claude/versions/2.1.100", "claude"), "claude update");
    }
}
