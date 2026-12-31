use crate::models::AppConfig;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

#[cfg(target_os = "macos")]
const KEYCHAIN_SERVICE: &str = "dev.opendive.desktop";

#[derive(Debug, Clone)]
pub struct ConfigStore {
    config_path: PathBuf,
    secrets_path: PathBuf,
}

impl ConfigStore {
    pub fn new(base_dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(&base_dir);
        Self {
            config_path: base_dir.join("config.json"),
            secrets_path: base_dir.join("secrets.local.json"),
        }
    }

    pub fn default_store() -> Self {
        let base = dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("opendive");
        Self::new(base)
    }

    pub fn load(&self) -> AppConfig {
        let mut config: AppConfig = fs::read_to_string(&self.config_path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();

        for provider in &mut config.providers {
            provider.has_api_key = self
                .get_api_key(&provider.id)
                .map(|v| !v.trim().is_empty())
                .unwrap_or(false);
            // The default of older versions, never changed by the person.
            const OLD_DEFAULT: &str = "gemini-2.5-flash";
            if provider.id == "gemini-api"
                && provider.model == OLD_DEFAULT
                && provider.fast_model.as_deref() == Some(OLD_DEFAULT)
            {
                provider.model = "gemini-3.5-flash-lite".to_string();
                provider.fast_model = Some("gemini-3.5-flash-lite".to_string());
            }
        }
        config
    }

    pub fn save(&self, config: &AppConfig) -> Result<(), String> {
        if let Some(parent) = self.config_path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Falha ao criar pasta de config: {e}"))?;
        }
        let serialized = serde_json::to_string_pretty(config)
            .map_err(|e| format!("Falha ao serializar config: {e}"))?;
        fs::write(&self.config_path, serialized)
            .map_err(|e| format!("Falha ao gravar config: {e}"))
    }

    /// Saves an API key using macOS Keychain on macOS, or restricted local JSON file elsewhere.
    pub fn set_api_key(&self, provider_id: &str, api_key: &str) -> Result<(), String> {
        let trimmed = api_key.trim();
        if !provider_id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Err("Provedor desconhecido.".to_string());
        }

        #[cfg(target_os = "macos")]
        {
            if trimmed.is_empty() {
                let _ = std::process::Command::new("/usr/bin/security")
                    .args(["delete-generic-password", "-s", KEYCHAIN_SERVICE, "-a", provider_id])
                    .output();
                return Ok(());
            }
            // Characters outside this set would need quoting in the command below. No provider uses them.
            if !trimmed.chars().all(|c| c.is_ascii_alphanumeric() || "-_.:+/=".contains(c)) {
                return Err("Esta chave tem caracteres inesperados. Copie de novo e tente outra vez.".to_string());
            }
            // The key goes through stdin: as an argument, any process on the Mac could read it.
            let mut child = std::process::Command::new("/usr/bin/security")
                .arg("-i")
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .map_err(|e| format!("Erro ao acessar as Chaves do macOS: {e}"))?;
            if let Some(mut stdin) = child.stdin.take() {
                use std::io::Write;
                writeln!(
                    stdin,
                    "add-generic-password -U -s {KEYCHAIN_SERVICE} -a {provider_id} -w {trimmed}"
                )
                .map_err(|e| format!("Erro ao acessar as Chaves do macOS: {e}"))?;
            }
            let _ = child.wait();

            // `security -i` does not report failures, so read the key back. Never fall through to
            // the plain text file: the screen says the key is in the Keychain.
            return if self.get_api_key(provider_id).as_deref() == Some(trimmed) {
                Ok(())
            } else {
                Err("O macOS não guardou a chave. Libere o acesso às Chaves e tente de novo.".to_string())
            };
        }

        #[cfg(not(target_os = "macos"))]
        {
            // Local file for the simulator and tests, where there is no Keychain
            let mut map = self.read_local_secrets();
            if trimmed.is_empty() {
                map.remove(provider_id);
            } else {
                map.insert(provider_id.to_string(), trimmed.to_string());
            }
            self.write_local_secrets(&map)
        }
    }

    /// Retrieves an API key from macOS Keychain (with env-var and local fallback).
    pub fn get_api_key(&self, provider_id: &str) -> Option<String> {
        #[cfg(target_os = "macos")]
        {
            if let Ok(out) = std::process::Command::new("/usr/bin/security")
                .args(["find-generic-password", "-s", KEYCHAIN_SERVICE, "-a", provider_id, "-w"])
                .output()
            {
                if out.status.success() {
                    let val = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    if !val.is_empty() {
                        return Some(val);
                    }
                }
            }
        }

        if let Some(val) = self.read_local_secrets().get(provider_id) {
            if !val.trim().is_empty() {
                return Some(val.clone());
            }
        }

        // Also honor standard environment variables if present
        let env_name = match provider_id {
            "gemini-api" => Some("GEMINI_API_KEY"),
            "anthropic-api" => Some("ANTHROPIC_API_KEY"),
            "openai-api" => Some("OPENAI_API_KEY"),
            "openrouter-api" => Some("OPENROUTER_API_KEY"),
            _ => None,
        };

        env_name
            .and_then(|k| std::env::var(k).ok())
            .filter(|v| !v.trim().is_empty())
    }

    fn read_local_secrets(&self) -> HashMap<String, String> {
        fs::read_to_string(&self.secrets_path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    #[cfg(not(target_os = "macos"))]
    fn write_local_secrets(&self, map: &HashMap<String, String>) -> Result<(), String> {
        if let Some(parent) = self.secrets_path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Falha ao criar pasta: {e}"))?;
        }
        let body = serde_json::to_string_pretty(map)
            .map_err(|e| format!("Erro ao serializar segredos: {e}"))?;
        fs::write(&self.secrets_path, body)
            .map_err(|e| format!("Erro ao salvar segredos: {e}"))?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&self.secrets_path, fs::Permissions::from_mode(0o600));
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_loads_config_and_secrets() {
        let dir = tempfile::tempdir().unwrap();
        let store = ConfigStore::new(dir.path().to_path_buf());
        let mut cfg = store.load();
        cfg.active_provider_id = "gemini-api".into();
        store.save(&cfg).unwrap();
        store.set_api_key("gemini-api", "test-secret-123").unwrap();

        let reloaded = store.load();
        assert_eq!(reloaded.active_provider_id, "gemini-api");
        let gem = reloaded.providers.iter().find(|p| p.id == "gemini-api").unwrap();
        assert!(gem.has_api_key);
        assert_eq!(store.get_api_key("gemini-api").as_deref(), Some("test-secret-123"));
    }
}
