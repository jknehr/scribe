# Scribe

Local-first meeting recorder with live transcription and LLM summarization for macOS (Apple Silicon).

All processing happens on your machine — no cloud services, no data leaves your device.

## Features

- **Live transcription** — real-time speech-to-text using [whisper.cpp](https://github.com/ggerganov/whisper.cpp) (via whisper-rs)
- **Mic + system audio** — capture your microphone and system audio (Zoom, Teams, etc.) simultaneously
- **LLM summarization** — generate meeting summaries and action items via a local LLM ([Ollama](https://ollama.com))
- **Offline & private** — everything runs locally on Apple Silicon

## Privacy & Consent

**Important:** Recording meetings may have legal implications. Always:
- Inform all participants that the meeting is being recorded
- Obtain consent where required by law
- Comply with your organization's recording policies

Scribe is a tool — you are responsible for how you use it.

## Installation

### Prerequisites

- macOS 13+ on Apple Silicon (M1/M2/M3/M4)
- Rust toolchain (`rustup`)
- Xcode Command Line Tools (`xcode-select --install`)

### Build from source

```bash
git clone https://github.com/your-username/scribe.git
cd scribe
cargo build --release

# The binary is at target/release/scribe
# The system audio helper is at target/release/scribe-audio-tap
```

### Model setup

Download a whisper model before your first recording:

```bash
# Recommended for most users (466 MB)
scribe models pull small.en

# Faster but less accurate (75 MB)
scribe models pull tiny.en

# Higher accuracy (1.5 GB)
scribe models pull medium.en
```

### Ollama setup (for summarization)

Install [Ollama](https://ollama.com) and pull a model:

```bash
ollama pull llama3.2
```

## Usage

### Record a meeting

```bash
# Mic only (in-person meetings, lectures)
scribe record --mode in-person --title standup

# Mic + system audio (Zoom/Teams/Meet calls)
scribe record --mode meeting --title weekly-sync

# Uses default settings from config
scribe record --title standup
```

Press `Ctrl+C` to stop recording. Files are saved to `~/.scribe/meetings/`.

### List recordings

```bash
scribe list
```

### Summarize a recording

```bash
# Summarize the most recent meeting
scribe summarize

# Summarize a specific meeting
scribe summarize 2026-02-28

# Custom prompt
scribe summarize --prompt "List all decisions made"
```

### Manage models

```bash
# List installed models
scribe models list

# Download a model
scribe models pull small.en
```

### Configuration

```bash
# View current config
scribe config

# Change default audio mode
scribe config --set audio.mode=meeting

# Change whisper model
scribe config --set transcription.model=medium.en

# Change LLM model
scribe config --set llm.model=llama3.2
```

Config file is at `~/.scribe/config.toml`.

## macOS Permissions

Scribe needs the following permissions:

1. **Microphone** — System Settings > Privacy & Security > Microphone > enable for your terminal
2. **Screen Recording** (for system audio capture) — System Settings > Privacy & Security > Screen Recording > enable for your terminal

## Output Files

Each recording creates a directory in `~/.scribe/meetings/` containing:

| File | Description |
|---|---|
| `audio.wav` | Raw audio recording (16kHz mono) |
| `transcript.txt` | Plain text transcript with timestamps |
| `transcript.json` | Structured transcript with timing data |
| `summary.md` | LLM-generated summary (after running `scribe summarize`) |

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE).
