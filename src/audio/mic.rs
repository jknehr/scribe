use anyhow::{Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, SampleFormat, StreamConfig};
use crossbeam_channel::Sender;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Target sample rate for whisper (16kHz mono).
pub const WHISPER_SAMPLE_RATE: u32 = 16_000;

pub struct MicCapture {
    _stream: cpal::Stream,
}

impl MicCapture {
    /// Start capturing from the default input device.
    /// Sends f32 samples (mono, 16kHz) into the provided channel.
    pub fn start(
        sender: Sender<Vec<f32>>,
        running: Arc<AtomicBool>,
    ) -> Result<Self> {
        let host = cpal::default_host();
        let device = host
            .default_input_device()
            .context("no input device available")?;

        tracing::info!("Using input device: {}", device.name().unwrap_or_default());

        let supported_config = device
            .default_input_config()
            .context("failed to get default input config")?;

        tracing::info!(
            "Device config: {} channels, {}Hz, {:?}",
            supported_config.channels(),
            supported_config.sample_rate().0,
            supported_config.sample_format()
        );

        let device_sample_rate = supported_config.sample_rate().0;
        let device_channels = supported_config.channels() as usize;

        let config = StreamConfig {
            channels: supported_config.channels(),
            sample_rate: supported_config.sample_rate(),
            buffer_size: cpal::BufferSize::Default,
        };

        let running_clone = running.clone();

        let stream = match supported_config.sample_format() {
            SampleFormat::F32 => build_stream::<f32>(
                &device,
                &config,
                sender,
                running_clone,
                device_sample_rate,
                device_channels,
            )?,
            SampleFormat::I16 => build_stream::<i16>(
                &device,
                &config,
                sender,
                running_clone,
                device_sample_rate,
                device_channels,
            )?,
            SampleFormat::U16 => build_stream::<u16>(
                &device,
                &config,
                sender,
                running_clone,
                device_sample_rate,
                device_channels,
            )?,
            format => anyhow::bail!("unsupported sample format: {format:?}"),
        };

        stream.play().context("failed to start audio stream")?;

        Ok(Self { _stream: stream })
    }
}

trait ConvertSample {
    fn to_f32(self) -> f32;
}

impl ConvertSample for f32 {
    fn to_f32(self) -> f32 {
        self
    }
}

impl ConvertSample for i16 {
    fn to_f32(self) -> f32 {
        self as f32 / i16::MAX as f32
    }
}

impl ConvertSample for u16 {
    fn to_f32(self) -> f32 {
        (self as f32 / u16::MAX as f32) * 2.0 - 1.0
    }
}

fn build_stream<T: cpal::Sample + cpal::SizedSample + ConvertSample + Send + 'static>(
    device: &Device,
    config: &StreamConfig,
    sender: Sender<Vec<f32>>,
    running: Arc<AtomicBool>,
    device_sample_rate: u32,
    device_channels: usize,
) -> Result<cpal::Stream> {
    let stream = device.build_input_stream(
        config,
        move |data: &[T], _: &cpal::InputCallbackInfo| {
            if !running.load(Ordering::Relaxed) {
                return;
            }

            // Convert to mono f32
            let mono: Vec<f32> = data
                .chunks(device_channels)
                .map(|frame| {
                    let sum: f32 = frame.iter().map(|s| s.to_f32()).sum();
                    sum / device_channels as f32
                })
                .collect();

            // Resample to 16kHz if needed
            let resampled = if device_sample_rate != WHISPER_SAMPLE_RATE {
                resample(&mono, device_sample_rate, WHISPER_SAMPLE_RATE)
            } else {
                mono
            };

            let _ = sender.send(resampled);
        },
        move |err| {
            tracing::error!("audio stream error: {err}");
        },
        None,
    )?;

    Ok(stream)
}

/// Simple linear interpolation resampler.
fn resample(input: &[f32], from_rate: u32, to_rate: u32) -> Vec<f32> {
    if from_rate == to_rate || input.is_empty() {
        return input.to_vec();
    }

    let ratio = from_rate as f64 / to_rate as f64;
    let output_len = (input.len() as f64 / ratio) as usize;
    let mut output = Vec::with_capacity(output_len);

    for i in 0..output_len {
        let src_pos = i as f64 * ratio;
        let src_idx = src_pos as usize;
        let frac = src_pos - src_idx as f64;

        let sample = if src_idx + 1 < input.len() {
            input[src_idx] as f64 * (1.0 - frac) + input[src_idx + 1] as f64 * frac
        } else {
            input[src_idx] as f64
        };

        output.push(sample as f32);
    }

    output
}
