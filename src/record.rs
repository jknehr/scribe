use anyhow::{Context, Result};
use crossbeam_channel::{bounded, Receiver, Sender};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use crate::audio::mic::{MicCapture, WHISPER_SAMPLE_RATE};
use crate::audio::mixer;
use crate::audio::system::SystemCapture;
use crate::config::Config;
use crate::storage;
use crate::transcribe::whisper::{Segment, WhisperTranscriber};

/// Messages sent from the transcription thread back to main.
enum TranscribeMsg {
    /// Raw audio samples (forwarded for WAV writing).
    Audio(Vec<f32>),
    /// A transcribed text segment.
    Text(Segment),
}

pub fn run(
    config: &Config,
    title: Option<&str>,
    mode: &str,
    model_override: Option<&str>,
) -> Result<()> {
    // Pre-flight checks
    if !crate::permissions::check_mic_available() {
        crate::permissions::print_permission_help();
        anyhow::bail!("no microphone available");
    }

    let mode = mode;

    // Suggest meeting mode if meeting apps are detected
    if mode == "in-person" {
        let apps = crate::permissions::detect_meeting_apps();
        if !apps.is_empty() {
            eprintln!(
                "Detected running meeting app(s): {}",
                apps.join(", ")
            );
            eprintln!("Tip: use --mode meeting to capture system audio too\n");
        }
    }

    let model_name = model_override.unwrap_or(&config.transcription.model);
    let model_path = resolve_model_path(config, model_name)?;

    let meeting_dir = storage::create_meeting_dir(config, title)?;
    let display_title = title.unwrap_or("untitled");

    println!(
        "\u{25cf} Recording \"{display_title}\" ({mode}) — 00:00:00\n  Model: {model_name} | Ctrl+C to stop\n"
    );

    // The audio_rx channel is what the transcription thread reads from.
    // In "in-person" mode, mic sends directly to audio_tx.
    // In "meeting" mode, mic and system each send to their own channels,
    // and a mixer thread combines them into audio_tx.
    let (audio_tx, audio_rx): (Sender<Vec<f32>>, Receiver<Vec<f32>>) = bounded(1024);
    let (msg_tx, msg_rx): (Sender<TranscribeMsg>, Receiver<TranscribeMsg>) = bounded(1024);

    // Shared stop flag
    let running = Arc::new(AtomicBool::new(true));
    let running_ctrlc = running.clone();

    ctrlc::set_handler(move || {
        running_ctrlc.store(false, Ordering::SeqCst);
    })
    .context("failed to set Ctrl+C handler")?;

    // Keep captures alive until end of function
    let _mic: MicCapture;
    let mut _system: Option<SystemCapture> = None;
    let _mixer_handle: Option<std::thread::JoinHandle<()>>;

    if mode == "meeting" {
        // Meeting mode: capture both mic and system audio, mix them
        let (mic_tx, mic_rx): (Sender<Vec<f32>>, Receiver<Vec<f32>>) = bounded(1024);
        let (sys_tx, sys_rx): (Sender<Vec<f32>>, Receiver<Vec<f32>>) = bounded(1024);

        _mic = MicCapture::start(mic_tx, running.clone())?;

        match SystemCapture::start(sys_tx, running.clone(), None) {
            Ok(sys) => {
                _system = Some(sys);
                _mixer_handle = Some(mixer::start_mixer(
                    mic_rx,
                    sys_rx,
                    audio_tx,
                    running.clone(),
                ));
                println!("  System audio capture active\n");
            }
            Err(e) => {
                tracing::warn!("Failed to start system audio capture: {e}");
                println!("  Warning: System audio unavailable, recording mic only\n");
                // Fall back to mic-only: forward mic samples directly
                let running_fwd = running.clone();
                _mixer_handle = Some(std::thread::spawn(move || {
                    while running_fwd.load(Ordering::Relaxed) {
                        match mic_rx.recv_timeout(std::time::Duration::from_millis(100)) {
                            Ok(samples) => { let _ = audio_tx.send(samples); }
                            Err(crossbeam_channel::RecvTimeoutError::Timeout) => continue,
                            Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
                        }
                    }
                }));
            }
        }
    } else {
        // In-person mode: mic only
        _mic = MicCapture::start(audio_tx, running.clone())?;
        _mixer_handle = None;
    }

    // Spawn transcription thread
    let chunk_duration = config.transcription.chunk_duration_secs;
    let chunk_samples = WHISPER_SAMPLE_RATE as usize * chunk_duration as usize;
    // Overlap: ~40% of chunk duration (e.g. 2s for a 5s chunk) to avoid cutting words
    let overlap_samples = WHISPER_SAMPLE_RATE as usize * (chunk_duration as usize * 2 / 5);
    let running_transcribe = running.clone();

    let transcribe_handle = std::thread::spawn(move || -> Result<()> {
        let transcriber = WhisperTranscriber::new(&model_path, "en")?;
        let mut buffer: Vec<f32> = Vec::new();
        let mut prev_tail: Vec<f32> = Vec::new();
        // Track how many new (non-overlap) samples we've consumed to compute timestamps
        let mut samples_consumed: usize = 0;

        loop {
            if !running_transcribe.load(Ordering::Relaxed) {
                // Flush remaining buffer
                if !buffer.is_empty() {
                    let mut chunk = prev_tail;
                    chunk.extend_from_slice(&buffer);
                    let offset = samples_consumed as f64 / WHISPER_SAMPLE_RATE as f64;
                    if let Ok(segments) = transcriber.transcribe(&chunk, offset) {
                        for seg in segments {
                            let _ = msg_tx.send(TranscribeMsg::Text(seg));
                        }
                    }
                }
                break;
            }

            match audio_rx.recv_timeout(std::time::Duration::from_millis(100)) {
                Ok(samples) => {
                    // Forward raw audio for WAV writing
                    let _ = msg_tx.send(TranscribeMsg::Audio(samples.clone()));
                    buffer.extend_from_slice(&samples);

                    if buffer.len() >= chunk_samples {
                        // Prepend overlap from previous chunk for context
                        let mut chunk = prev_tail.clone();
                        chunk.extend_from_slice(&buffer[..chunk_samples]);

                        let offset = samples_consumed as f64 / WHISPER_SAMPLE_RATE as f64;

                        match transcriber.transcribe(&chunk, offset) {
                            Ok(segments) => {
                                for seg in segments {
                                    let _ = msg_tx.send(TranscribeMsg::Text(seg));
                                }
                            }
                            Err(e) => {
                                tracing::error!("transcription error: {e}");
                            }
                        }

                        // Save overlap tail for next chunk
                        let drain_end = buffer.len().min(chunk_samples);
                        if drain_end > overlap_samples {
                            prev_tail = buffer[drain_end - overlap_samples..drain_end].to_vec();
                        } else {
                            prev_tail = buffer[..drain_end].to_vec();
                        }

                        samples_consumed += chunk_samples;
                        buffer = buffer.split_off(chunk_samples);
                    }
                }
                Err(crossbeam_channel::RecvTimeoutError::Timeout) => continue,
                Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
            }
        }

        Ok(())
    });

    // Main thread: collect audio for WAV, print/save transcription
    let start_time = Instant::now();
    let wav_path = meeting_dir.join("audio.wav");
    let transcript_txt_path = meeting_dir.join("transcript.txt");
    let transcript_json_path = meeting_dir.join("transcript.json");

    let mut all_audio: Vec<f32> = Vec::new();
    let mut all_segments: Vec<Segment> = Vec::new();
    let mut transcript_file = File::create(&transcript_txt_path)
        .context("failed to create transcript.txt")?;
    let mut last_duration_print = Instant::now();

    loop {
        if last_duration_print.elapsed().as_secs() >= 1 {
            let elapsed = start_time.elapsed();
            let h = elapsed.as_secs() / 3600;
            let m = (elapsed.as_secs() % 3600) / 60;
            let s = elapsed.as_secs() % 60;
            eprint!("\r\u{25cf} Recording \"{display_title}\" ({mode}) — {h:02}:{m:02}:{s:02}  ");
            last_duration_print = Instant::now();
        }

        match msg_rx.recv_timeout(std::time::Duration::from_millis(200)) {
            Ok(TranscribeMsg::Audio(samples)) => {
                all_audio.extend_from_slice(&samples);
            }
            Ok(TranscribeMsg::Text(segment)) => {
                let ts = format_timestamp(segment.start_secs);
                println!("\n  [{ts}] {}", segment.text);
                writeln!(transcript_file, "[{ts}] {}", segment.text)?;
                all_segments.push(segment);
            }
            Err(crossbeam_channel::RecvTimeoutError::Timeout) => {
                if !running.load(Ordering::Relaxed) {
                    break;
                }
            }
            Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
        }
    }

    // Wait for transcription thread
    if let Err(e) = transcribe_handle
        .join()
        .map_err(|_| anyhow::anyhow!("transcription thread panicked"))?
    {
        tracing::error!("transcription thread error: {e}");
    }

    // Drain remaining messages
    while let Ok(msg) = msg_rx.try_recv() {
        match msg {
            TranscribeMsg::Audio(samples) => all_audio.extend_from_slice(&samples),
            TranscribeMsg::Text(segment) => {
                let ts = format_timestamp(segment.start_secs);
                println!("  [{ts}] {}", segment.text);
                writeln!(transcript_file, "[{ts}] {}", segment.text)?;
                all_segments.push(segment);
            }
        }
    }

    // Write WAV file
    write_wav(&wav_path, &all_audio)?;

    // Write transcript JSON
    let json = serde_json::to_string_pretty(&all_segments)?;
    fs::write(&transcript_json_path, json)?;

    let elapsed = start_time.elapsed();
    let h = elapsed.as_secs() / 3600;
    let m = (elapsed.as_secs() % 3600) / 60;
    let s = elapsed.as_secs() % 60;

    println!("\n\nRecording complete ({h:02}:{m:02}:{s:02})");
    println!("  Files saved to: {}", meeting_dir.display());
    println!("  - audio.wav");
    println!("  - transcript.txt");
    println!("  - transcript.json");

    Ok(())
}

fn resolve_model_path(config: &Config, model_name: &str) -> Result<PathBuf> {
    let models_dir = config.models_dir();

    let exact = models_dir.join(model_name);
    if exact.exists() {
        return Ok(exact);
    }

    let ggml_path = models_dir.join(format!("ggml-{model_name}.bin"));
    if ggml_path.exists() {
        return Ok(ggml_path);
    }

    anyhow::bail!(
        "Whisper model '{model_name}' not found.\n\
         Expected at: {}\n\
         \n\
         Download it with:\n  scribe models pull {model_name}",
        ggml_path.display()
    );
}

fn write_wav(path: &Path, samples: &[f32]) -> Result<()> {
    if samples.is_empty() {
        tracing::warn!("no audio samples to write");
        return Ok(());
    }

    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: WHISPER_SAMPLE_RATE,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };

    let mut writer = hound::WavWriter::create(path, spec)
        .with_context(|| format!("failed to create WAV file at {}", path.display()))?;

    for &sample in samples {
        writer.write_sample(sample)?;
    }

    writer.finalize()?;
    tracing::info!("wrote WAV file: {}", path.display());
    Ok(())
}

fn format_timestamp(secs: f64) -> String {
    let total = secs as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    format!("{h:02}:{m:02}:{s:02}")
}
