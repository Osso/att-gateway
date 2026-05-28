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
    let data = fs::read_to_string(&path)
        .with_context(|| format!("Cannot read config at {path:?}. Run `att-gateway config` first."))?;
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
