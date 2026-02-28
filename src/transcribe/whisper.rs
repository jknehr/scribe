use anyhow::{Context, Result};
use std::path::Path;

/// A timestamped text segment from whisper.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Segment {
    /// Start time in seconds from recording start.
    pub start_secs: f64,
    /// End time in seconds from recording start.
    pub end_secs: f64,
    /// Transcribed text.
    pub text: String,
}

pub struct WhisperTranscriber {
    ctx: whisper_rs::WhisperContext,
    language: String,
}

impl WhisperTranscriber {
    /// Load a whisper model from the given path.
    pub fn new(model_path: &Path, language: &str) -> Result<Self> {
        let ctx = whisper_rs::WhisperContext::new_with_params(
            model_path
                .to_str()
                .context("invalid model path")?,
            whisper_rs::WhisperContextParameters::default(),
        )
        .map_err(|e| anyhow::anyhow!("failed to load whisper model: {e}"))?;

        Ok(Self {
            ctx,
            language: language.to_string(),
        })
    }

    /// Transcribe a chunk of audio (f32 samples at 16kHz mono).
    /// `time_offset_secs` is added to segment timestamps so they reflect
    /// the position within the full recording.
    pub fn transcribe(&self, audio: &[f32], time_offset_secs: f64) -> Result<Vec<Segment>> {
        let mut state = self.ctx.create_state()
            .map_err(|e| anyhow::anyhow!("failed to create whisper state: {e}"))?;

        let mut params = whisper_rs::FullParams::new(
            whisper_rs::SamplingStrategy::Greedy { best_of: 1 },
        );

        params.set_language(Some(&self.language));
        params.set_print_special(false);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);
        params.set_no_context(true);
        params.set_single_segment(false);

        state
            .full(params, audio)
            .map_err(|e| anyhow::anyhow!("whisper inference failed: {e}"))?;

        let num_segments = state.full_n_segments()
            .map_err(|e| anyhow::anyhow!("failed to get segment count: {e}"))?;

        let mut segments = Vec::new();
        for i in 0..num_segments {
            let text = state.full_get_segment_text(i)
                .map_err(|e| anyhow::anyhow!("failed to get segment text: {e}"))?;
            let start = state.full_get_segment_t0(i)
                .map_err(|e| anyhow::anyhow!("failed to get segment start: {e}"))?;
            let end = state.full_get_segment_t1(i)
                .map_err(|e| anyhow::anyhow!("failed to get segment end: {e}"))?;

            let text = text.trim().to_string();
            if text.is_empty() {
                continue;
            }

            segments.push(Segment {
                start_secs: start as f64 / 100.0 + time_offset_secs,
                end_secs: end as f64 / 100.0 + time_offset_secs,
                text,
            });
        }

        Ok(segments)
    }
}
