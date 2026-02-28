use anyhow::{Context, Result};
use chrono::Local;
use std::fs;
use std::path::PathBuf;

use crate::config::Config;

pub struct Meeting {
    pub path: PathBuf,
    pub name: String,
}

/// Create a new meeting directory and return its path.
pub fn create_meeting_dir(config: &Config, title: Option<&str>) -> Result<PathBuf> {
    let meetings_dir = config.meetings_dir();
    fs::create_dir_all(&meetings_dir)
        .with_context(|| format!("failed to create meetings directory {}", meetings_dir.display()))?;

    let timestamp = Local::now().format("%Y-%m-%d_%H-%M-%S");
    let dir_name = match title {
        Some(t) => {
            let sanitized: String = t
                .chars()
                .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
                .collect();
            format!("{timestamp}_{sanitized}")
        }
        None => timestamp.to_string(),
    };

    let meeting_dir = meetings_dir.join(&dir_name);
    fs::create_dir_all(&meeting_dir)
        .with_context(|| format!("failed to create meeting directory {}", meeting_dir.display()))?;

    Ok(meeting_dir)
}

/// List all past meetings, sorted by directory name (most recent last).
pub fn list_meetings(config: &Config) -> Result<Vec<Meeting>> {
    let meetings_dir = config.meetings_dir();
    if !meetings_dir.exists() {
        return Ok(Vec::new());
    }

    let mut meetings: Vec<Meeting> = fs::read_dir(&meetings_dir)
        .with_context(|| format!("failed to read meetings directory {}", meetings_dir.display()))?
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let path = entry.path();
            if path.is_dir() {
                let name = entry.file_name().to_string_lossy().to_string();
                Some(Meeting { path, name })
            } else {
                None
            }
        })
        .collect();

    meetings.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(meetings)
}

/// Find a meeting by partial name match or return the most recent.
pub fn find_meeting(config: &Config, query: Option<&str>) -> Result<Meeting> {
    let meetings = list_meetings(config)?;
    if meetings.is_empty() {
        anyhow::bail!("no meetings found");
    }

    match query {
        Some(q) => {
            meetings
                .into_iter()
                .find(|m| m.name.contains(q))
                .with_context(|| format!("no meeting matching '{q}'"))
        }
        None => {
            Ok(meetings.into_iter().last().expect("checked non-empty above"))
        }
    }
}
