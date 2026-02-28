use clap::{Parser, Subcommand, ValueEnum};

#[derive(Parser)]
#[command(name = "scribe")]
#[command(version)]
#[command(about = "Local-first meeting recorder with live transcription and LLM summarization")]
#[command(long_about = "\
Local-first meeting recorder with live transcription and LLM summarization.
All processing happens on your machine — no cloud services, no data leaves your device.

QUICK START:
  scribe models pull small.en          Download a whisper model (required first time)
  scribe record --title standup        Start recording with live transcription
  scribe summarize                     Summarize the most recent recording

EXAMPLES:
  scribe record --mode in-person --title lecture
  scribe record --mode meeting --title weekly-sync --model tiny.en
  scribe summarize 2026-02-28 --prompt action-items
  scribe config --set transcription.model=medium.en
  scribe config --set transcription.chunk_duration_secs=10

FILES:
  Config:     ~/.scribe/config.toml
  Models:     ~/.scribe/models/
  Recordings: ~/.scribe/meetings/<date>_<title>/

DEBUG:
  RUST_LOG=debug scribe record         Show whisper.cpp and internal debug output")]
#[command(after_help = "\
CONFIG KEYS:
  audio.mode                     Recording mode: \"meeting\" or \"in-person\" (default: meeting)
  transcription.model            Whisper model name (default: small.en)
  transcription.language         Language code (default: en)
  transcription.chunk_duration_secs  Seconds of audio per transcription chunk (default: 5)
  llm.endpoint                   Ollama API URL (default: http://localhost:11434)
  llm.model                      LLM model for summarization (default: llama3.2)
  storage.base_dir               Base directory for all scribe data (default: ~/.scribe)

WHISPER MODELS (smallest → largest):
  tiny.en    75 MB    Fastest, lower accuracy
  base.en   142 MB    Good balance for quick tests
  small.en  466 MB    Recommended for most users
  medium.en 1.5 GB    Higher accuracy, slower
  large     3.0 GB    Best accuracy, requires significant RAM

SUMMARIZATION PROMPTS:
  summary        Key decisions and discussion points
  action-items   Action items with responsible persons
  both           Runs both prompts (default)
  <custom text>  Any custom prompt string")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand)]
pub enum Commands {
    /// Record a meeting with live transcription
    ///
    /// Captures audio from your microphone (and optionally system audio),
    /// runs live whisper transcription, and saves audio.wav + transcript files.
    /// Press Ctrl+C to stop recording.
    Record {
        /// Title for this recording session
        #[arg(short, long, value_name = "NAME")]
        title: Option<String>,

        /// Recording mode
        #[arg(short, long, value_enum, value_name = "MODE")]
        mode: Option<RecordMode>,

        /// Whisper model to use (overrides config)
        #[arg(long, value_name = "MODEL")]
        model: Option<String>,
    },

    /// List past recordings with duration and summary status
    List,

    /// Summarize a meeting transcript using a local LLM (Ollama)
    ///
    /// Defaults to the most recent recording if no meeting is specified.
    /// Requires Ollama running locally (ollama serve).
    Summarize {
        /// Meeting ID or partial directory name (defaults to most recent)
        #[arg(value_name = "MEETING")]
        meeting: Option<String>,

        /// Prompt: "summary", "action-items", "both", or custom text
        #[arg(short, long, value_name = "PROMPT", default_value = "both")]
        prompt: Option<String>,
    },

    /// Manage whisper models (download, list installed)
    Models {
        #[command(subcommand)]
        command: ModelsCommands,
    },

    /// View or modify configuration (~/.scribe/config.toml)
    ///
    /// Run without arguments to print current config.
    /// Use --set key=value to change a setting.
    Config {
        /// Set a config value (e.g. --set transcription.model=medium.en)
        #[arg(short, long, value_name = "KEY=VALUE")]
        set: Option<String>,
    },
}

#[derive(Clone, ValueEnum)]
pub enum RecordMode {
    /// Mic + system audio (for Zoom, Teams, Meet calls)
    Meeting,
    /// Mic only (for in-person conversations, lectures)
    InPerson,
}

impl RecordMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            RecordMode::Meeting => "meeting",
            RecordMode::InPerson => "in-person",
        }
    }
}

#[derive(Subcommand)]
pub enum ModelsCommands {
    /// List installed whisper models
    List,

    /// Download a whisper model from Hugging Face
    Pull {
        /// Model name: tiny.en, base.en, small.en, medium.en, large
        #[arg(value_name = "MODEL")]
        name: String,
    },
}
