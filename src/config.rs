use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Serialize, Deserialize)]
pub struct Config {
    pub audio: AudioConfig,
    pub transcription: TranscriptionConfig,
    pub llm: LlmConfig,
    pub storage: StorageConfig,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AudioConfig {
    pub mode: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TranscriptionConfig {
    pub model: String,
    pub language: String,
    pub chunk_duration_secs: u32,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct LlmConfig {
    pub endpoint: String,
    pub model: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct StorageConfig {
    pub base_dir: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            audio: AudioConfig {
                mode: "meeting".to_string(),
            },
            transcription: TranscriptionConfig {
                model: "small.en".to_string(),
                language: "en".to_string(),
                chunk_duration_secs: 5,
            },
            llm: LlmConfig {
                endpoint: "http://localhost:11434".to_string(),
                model: "llama3.2".to_string(),
            },
            storage: StorageConfig {
                base_dir: "~/.scribe".to_string(),
            },
        }
    }
}

impl Config {
    pub fn base_dir(&self) -> PathBuf {
        expand_tilde(&self.storage.base_dir)
    }

    pub fn models_dir(&self) -> PathBuf {
        self.base_dir().join("models")
    }

    pub fn meetings_dir(&self) -> PathBuf {
        self.base_dir().join("meetings")
    }

    pub fn config_path() -> PathBuf {
        let base = dirs::home_dir()
            .expect("could not determine home directory")
            .join(".scribe");
        base.join("config.toml")
    }

    pub fn load() -> Result<Self> {
        let path = Self::config_path();
        if path.exists() {
            let content = fs::read_to_string(&path)
                .with_context(|| format!("failed to read config from {}", path.display()))?;
            let config: Config = toml::from_str(&content)
                .with_context(|| format!("failed to parse config at {}", path.display()))?;
            Ok(config)
        } else {
            let config = Config::default();
            config.save()?;
            Ok(config)
        }
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("failed to create config directory {}", parent.display()))?;
        }
        let content = toml::to_string_pretty(self)
            .context("failed to serialize config")?;
        fs::write(&path, content)
            .with_context(|| format!("failed to write config to {}", path.display()))?;
        Ok(())
    }

    pub fn set_value(&mut self, key: &str, value: &str) -> Result<()> {
        match key {
            "audio.mode" => self.audio.mode = value.to_string(),
            "transcription.model" => self.transcription.model = value.to_string(),
            "transcription.language" => self.transcription.language = value.to_string(),
            "transcription.chunk_duration_secs" => {
                self.transcription.chunk_duration_secs = value.parse()
                    .context("chunk_duration_secs must be a number")?;
            }
            "llm.endpoint" => self.llm.endpoint = value.to_string(),
            "llm.model" => self.llm.model = value.to_string(),
            "storage.base_dir" => self.storage.base_dir = value.to_string(),
            _ => anyhow::bail!("unknown config key: {key}"),
        }
        Ok(())
    }
}

fn expand_tilde(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/") {
        dirs::home_dir()
            .expect("could not determine home directory")
            .join(rest)
    } else {
        PathBuf::from(path)
    }
}
