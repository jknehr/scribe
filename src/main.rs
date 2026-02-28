mod audio;
mod cli;
mod config;
mod llm;
mod models;
mod permissions;
mod record;
mod storage;
mod summarize;
mod transcribe;

use anyhow::Result;
use clap::Parser;
use tracing_subscriber::EnvFilter;

use cli::{Cli, Commands, ModelsCommands};
use config::Config;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("warn")),
        )
        .init();

    // Route whisper.cpp log output through tracing (suppressed unless RUST_LOG=debug/info)
    whisper_rs::install_whisper_tracing_trampoline();

    let cli = Cli::parse();
    let mut config = Config::load()?;

    match cli.command {
        Commands::Record { title, mode, model } => {
            let mode_str = mode.map(|m| m.as_str()).unwrap_or(&config.audio.mode);
            record::run(
                &config,
                title.as_deref(),
                mode_str,
                model.as_deref(),
            )?;
        }

        Commands::List => {
            let meetings = storage::list_meetings(&config)?;
            if meetings.is_empty() {
                println!("No meetings found.");
            } else {
                println!(
                    "{:<30} {:<12} {:<10} {}",
                    "Meeting", "Duration", "Summary", "Date"
                );
                println!("{}", "-".repeat(70));
                for m in meetings {
                    let has_summary = if m.path.join("summary.md").exists() {
                        "yes"
                    } else {
                        "-"
                    };
                    let duration = meeting_duration(&m.path);
                    let date = extract_date(&m.name);
                    let title = extract_title(&m.name);
                    println!(
                        "{:<30} {:<12} {:<10} {}",
                        title, duration, has_summary, date
                    );
                }
            }
        }

        Commands::Summarize { meeting, prompt } => {
            summarize::run(
                &config,
                meeting.as_deref(),
                prompt.as_deref(),
            )
            .await?;
        }

        Commands::Models { command } => match command {
            ModelsCommands::List => {
                let installed = models::list_installed(&config)?;
                if installed.is_empty() {
                    println!("No models installed.\n");
                    println!("Available models:");
                    for m in models::KNOWN_MODELS {
                        println!("  {:<15} {}", m.name, m.size_desc);
                    }
                    println!("\nDownload one with: scribe models pull <name>");
                } else {
                    println!("{:<15} {:<10} {}", "Model", "Size", "Path");
                    println!("{}", "-".repeat(60));
                    for m in &installed {
                        println!(
                            "{:<15} {:<10} {}",
                            m.name,
                            models::format_size(m.size),
                            m.path.display()
                        );
                    }
                }
            }
            ModelsCommands::Pull { name } => {
                let info = models::find_model_info(&name)
                    .ok_or_else(|| {
                        let available: Vec<&str> = models::KNOWN_MODELS.iter().map(|m| m.name).collect();
                        anyhow::anyhow!(
                            "unknown model '{name}'. Available: {}",
                            available.join(", ")
                        )
                    })?;

                let dest = config.models_dir().join(info.filename);
                if dest.exists() {
                    println!("Model '{name}' is already downloaded at {}", dest.display());
                    return Ok(());
                }

                println!("Downloading {} ({})...", info.name, info.size_desc);
                models::download::download_file(info.url, &dest).await?;
                println!("\nModel '{name}' saved to {}", dest.display());
            }
        },

        Commands::Config { set } => {
            if let Some(kv) = set {
                let (key, value) = kv
                    .split_once('=')
                    .ok_or_else(|| anyhow::anyhow!("expected key=value format"))?;
                config.set_value(key.trim(), value.trim())?;
                config.save()?;
                println!("Set {key} = {value}");
            } else {
                let content = toml::to_string_pretty(&config)?;
                println!("{content}");
            }
        }
    }

    Ok(())
}

fn meeting_duration(meeting_path: &std::path::Path) -> String {
    let wav = meeting_path.join("audio.wav");
    if !wav.exists() {
        return "-".to_string();
    }
    match hound::WavReader::open(&wav) {
        Ok(reader) => {
            let samples = reader.len() as u64;
            let rate = reader.spec().sample_rate as u64;
            if rate == 0 {
                return "-".to_string();
            }
            let secs = samples / rate;
            let h = secs / 3600;
            let m = (secs % 3600) / 60;
            let s = secs % 60;
            if h > 0 {
                format!("{h}h {m:02}m {s:02}s")
            } else {
                format!("{m}m {s:02}s")
            }
        }
        Err(_) => "-".to_string(),
    }
}

fn extract_date(name: &str) -> &str {
    // Name format: YYYY-MM-DD_HH-MM-SS[_title]
    if name.len() >= 19 {
        &name[..19]
    } else {
        name
    }
}

fn extract_title(name: &str) -> &str {
    // Name format: YYYY-MM-DD_HH-MM-SS_title
    if name.len() > 20 {
        &name[20..]
    } else {
        "untitled"
    }
}
