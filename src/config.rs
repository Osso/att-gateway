use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Config {
    pub host: String,
    pub password: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            host: "192.168.1.254".to_string(),
            password: String::new(),
        }
    }
}

pub fn config_path() -> Result<PathBuf> {
    let dir = dirs::config_dir()
        .context("Could not determine config directory")?
        .join("att-gateway");
    Ok(dir.join("config.json"))
}

pub fn load() -> Result<Config> {
    let path = config_path()?;
    let data = fs::read_to_string(&path).with_context(|| {
        format!("Cannot read config at {path:?}. Run `att-gateway config` first.")
    })?;
    serde_json::from_str(&data).context("Invalid config JSON")
}

pub fn save(host: &str, password: &str) -> Result<()> {
    let path = config_path()?;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).context("Cannot create config directory")?;
    }
    let cfg = Config {
        host: host.to_string(),
        password: password.to_string(),
    };
    let data = serde_json::to_string_pretty(&cfg)?;
    fs::write(&path, data).with_context(|| format!("Cannot write config to {path:?}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::with_config_home;

    #[test]
    fn default_config_uses_gateway_host_and_empty_password() {
        let cfg = Config::default();

        assert_eq!(cfg.host, "192.168.1.254");
        assert_eq!(cfg.password, "");
    }

    #[test]
    fn saves_and_loads_config_under_xdg_config_home() {
        with_config_home(|root| {
            save("192.0.2.1", "secret").unwrap();

            let path = config_path().unwrap();
            assert_eq!(path, root.join("att-gateway/config.json"));

            let loaded = load().unwrap();
            assert_eq!(loaded.host, "192.0.2.1");
            assert_eq!(loaded.password, "secret");
        });
    }

    #[test]
    fn load_reports_missing_or_invalid_config() {
        with_config_home(|_| {
            let missing = load().unwrap_err();
            assert!(missing.to_string().contains("Cannot read config"));

            let path = config_path().unwrap();
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "not-json").unwrap();
            let invalid = load().unwrap_err();
            assert!(invalid.to_string().contains("Invalid config JSON"));
        });
    }
}
