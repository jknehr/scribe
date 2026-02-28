use std::env;
use std::path::Path;
use std::process::Command;

fn main() {
    let manifest_dir = env::var("CARGO_MANIFEST_DIR").unwrap();
    let audio_tap_dir = Path::new(&manifest_dir).join("audio-tap");

    // Only build the Swift helper if the directory exists
    if !audio_tap_dir.exists() {
        return;
    }

    let out_dir = env::var("OUT_DIR").unwrap();
    let profile = env::var("PROFILE").unwrap();

    let swift_config = if profile == "release" {
        "release"
    } else {
        "debug"
    };

    println!("cargo:rerun-if-changed=audio-tap/Sources/main.swift");
    println!("cargo:rerun-if-changed=audio-tap/Package.swift");

    let status = Command::new("swift")
        .args(["build", "-c", swift_config])
        .current_dir(&audio_tap_dir)
        .status();

    match status {
        Ok(s) if s.success() => {
            // Copy the built binary to the cargo output directory
            let swift_build_dir = audio_tap_dir
                .join(".build")
                .join(swift_config);
            let helper_src = swift_build_dir.join("scribe-audio-tap");

            if helper_src.exists() {
                let target_dir = Path::new(&out_dir)
                    .ancestors()
                    .nth(3)
                    .expect("could not find target directory");
                let helper_dest = target_dir.join("scribe-audio-tap");
                std::fs::copy(&helper_src, &helper_dest).unwrap_or_else(|e| {
                    eprintln!(
                        "warning: failed to copy audio-tap binary: {e}"
                    );
                    0
                });
            }
        }
        Ok(s) => {
            eprintln!(
                "warning: swift build failed with status {s}. \
                 System audio capture will not be available."
            );
        }
        Err(e) => {
            eprintln!(
                "warning: could not run swift build: {e}. \
                 System audio capture will not be available."
            );
        }
    }
}
