use std::process::Command;

/// Check if Microphone permission is likely granted.
/// On macOS, we can't directly check via Rust — we detect failure at runtime.
/// This function provides a pre-flight hint by checking if any audio device is available.
pub fn check_mic_available() -> bool {
    // cpal will fail if no mic permission, but we can do a quick sanity check
    use cpal::traits::HostTrait;
    let host = cpal::default_host();
    host.default_input_device().is_some()
}

/// Detect if common meeting apps are currently running.
pub fn detect_meeting_apps() -> Vec<String> {
    let apps_to_check = [
        ("zoom.us", "Zoom"),
        ("com.microsoft.teams", "Microsoft Teams"),
        ("com.webex.meetingmanager", "Webex"),
        ("com.google.Chrome", "Google Meet (Chrome)"),
        ("us.zoom.xos", "Zoom"),
        ("com.slack.Slack", "Slack"),
    ];

    let mut running = Vec::new();

    if let Ok(output) = Command::new("ps").args(["-eo", "comm"]).output() {
        let ps_output = String::from_utf8_lossy(&output.stdout);
        for (pattern, name) in &apps_to_check {
            if ps_output.contains(pattern) {
                running.push(name.to_string());
            }
        }
    }

    // Also try a more targeted check via pgrep for common app names
    for app_name in &["zoom", "Teams", "Webex", "Slack"] {
        if let Ok(output) = Command::new("pgrep").args(["-i", app_name]).output() {
            if output.status.success() && !running.iter().any(|r| r.to_lowercase().contains(&app_name.to_lowercase())) {
                running.push(app_name.to_string());
            }
        }
    }

    running
}

pub fn print_permission_help() {
    eprintln!("Microphone access is required for recording.");
    eprintln!();
    eprintln!("To grant access:");
    eprintln!("  1. Open System Settings > Privacy & Security > Microphone");
    eprintln!("  2. Enable access for your terminal application");
    eprintln!();
    eprintln!("For system audio capture (meeting mode), also grant:");
    eprintln!("  System Settings > Privacy & Security > Screen Recording");
}
