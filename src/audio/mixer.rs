use crossbeam_channel::{Receiver, Sender};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Mix two audio streams (mic + system) into a single output stream.
/// Both inputs are expected to be f32 mono at the same sample rate.
/// Uses simple additive mixing with clipping protection.
pub fn start_mixer(
    mic_rx: Receiver<Vec<f32>>,
    system_rx: Receiver<Vec<f32>>,
    output_tx: Sender<Vec<f32>>,
    running: Arc<AtomicBool>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut mic_buf: Vec<f32> = Vec::new();
        let mut sys_buf: Vec<f32> = Vec::new();
        let mix_size = 1600; // 100ms at 16kHz

        while running.load(Ordering::Relaxed) {
            // Drain available samples from both channels
            while let Ok(samples) = mic_rx.try_recv() {
                mic_buf.extend_from_slice(&samples);
            }
            while let Ok(samples) = system_rx.try_recv() {
                sys_buf.extend_from_slice(&samples);
            }

            // Mix when we have enough from at least one source
            while mic_buf.len() >= mix_size || sys_buf.len() >= mix_size {
                let len = mix_size.min(mic_buf.len().max(sys_buf.len()));
                let mut mixed = Vec::with_capacity(len);

                for i in 0..len {
                    let mic_sample = if i < mic_buf.len() { mic_buf[i] } else { 0.0 };
                    let sys_sample = if i < sys_buf.len() { sys_buf[i] } else { 0.0 };
                    // Additive mix with soft clipping
                    let sum = mic_sample + sys_sample;
                    mixed.push(sum.clamp(-1.0, 1.0));
                }

                // Drain consumed samples
                let mic_drain = len.min(mic_buf.len());
                let sys_drain = len.min(sys_buf.len());
                mic_buf.drain(..mic_drain);
                sys_buf.drain(..sys_drain);

                if output_tx.send(mixed).is_err() {
                    return;
                }
            }

            std::thread::sleep(std::time::Duration::from_millis(10));
        }

        // Flush remaining
        if !mic_buf.is_empty() || !sys_buf.is_empty() {
            let len = mic_buf.len().max(sys_buf.len());
            let mut mixed = Vec::with_capacity(len);
            for i in 0..len {
                let mic_sample = if i < mic_buf.len() { mic_buf[i] } else { 0.0 };
                let sys_sample = if i < sys_buf.len() { sys_buf[i] } else { 0.0 };
                mixed.push((mic_sample + sys_sample).clamp(-1.0, 1.0));
            }
            let _ = output_tx.send(mixed);
        }
    })
}
