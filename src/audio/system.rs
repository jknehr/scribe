use anyhow::{Context, Result};
use crossbeam_channel::Sender;
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use super::mic::WHISPER_SAMPLE_RATE;

pub struct SystemCapture {
    child: Child,
}

impl SystemCapture {
    /// Start capturing system audio via the scribe-audio-tap helper.
    /// Sends f32 samples (mono, 16kHz) into the provided channel.
    pub fn start(
        sender: Sender<Vec<f32>>,
        running: Arc<AtomicBool>,
        app_name: Option<&str>,
    ) -> Result<Self> {
        let helper_path = find_helper_binary()?;

        let mut cmd = Command::new(&helper_path);
        cmd.stdout(Stdio::piped()).stderr(Stdio::inherit());

        if let Some(name) = app_name {
            cmd.args(["--app-name", name]);
        } else {
            cmd.arg("--all");
        }

        cmd.args(["--sample-rate", &WHISPER_SAMPLE_RATE.to_string()]);

        let mut child = cmd.spawn()
            .with_context(|| format!("failed to start audio helper at {}", helper_path.display()))?;

        let mut stdout = child.stdout.take().context("failed to capture helper stdout")?;
        let running_clone = running.clone();

        std::thread::spawn(move || {
            // Read raw f32le samples from the helper's stdout
            let mut buf = [0u8; 4096]; // 1024 f32 samples
            while running_clone.load(Ordering::Relaxed) {
                match stdout.read(&mut buf) {
                    Ok(0) => break, // EOF
                    Ok(n) => {
                        // Convert bytes to f32 samples (little-endian)
                        let samples: Vec<f32> = buf[..n]
                            .chunks_exact(4)
                            .map(|chunk| f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
                            .collect();
                        if sender.send(samples).is_err() {
                            break;
                        }
                    }
                    Err(e) => {
                        tracing::error!("error reading from audio helper: {e}");
                        break;
                    }
                }
            }
        });

        Ok(Self { child })
    }

    pub fn stop(&mut self) {
        // Send SIGTERM to the helper process
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for SystemCapture {
    fn drop(&mut self) {
        self.stop();
    }
}

fn find_helper_binary() -> Result<std::path::PathBuf> {
    // Check next to the scribe binary first
    if let Ok(exe) = std::env::current_exe() {
        let dir = exe.parent().unwrap_or(std::path::Path::new("."));
        let helper = dir.join("scribe-audio-tap");
        if helper.exists() {
            return Ok(helper);
        }
    }

    // Check PATH
    if let Ok(output) = Command::new("which").arg("scribe-audio-tap").output() {
        if output.status.success() {
            let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
            return Ok(std::path::PathBuf::from(path));
        }
    }

    anyhow::bail!(
        "scribe-audio-tap helper not found.\n\
         Build it with: cd audio-tap && swift build -c release\n\
         Then copy the binary next to the scribe binary."
    );
}
