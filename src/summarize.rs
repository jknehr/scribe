use anyhow::{Context, Result};
use std::fs;
use std::io::{self, Write};

use crate::config::Config;
use crate::llm::ollama;
use crate::storage;

const PROMPT_SUMMARY: &str = "\
Summarize this meeting transcript concisely. \
Focus on decisions made and key discussion points.\n\n\
Transcript:\n";

const PROMPT_ACTION_ITEMS: &str = "\
Extract all action items and follow-ups from this meeting transcript. \
List each with the responsible person if mentioned.\n\n\
Transcript:\n";

pub async fn run(
    config: &Config,
    meeting_query: Option<&str>,
    prompt_name: Option<&str>,
) -> Result<()> {
    let meeting = storage::find_meeting(config, meeting_query)?;
    let transcript_path = meeting.path.join("transcript.txt");

    if !transcript_path.exists() {
        anyhow::bail!(
            "No transcript found for meeting '{}'. Record a meeting first.",
            meeting.name
        );
    }

    let transcript = fs::read_to_string(&transcript_path)
        .with_context(|| format!("failed to read {}", transcript_path.display()))?;

    if transcript.trim().is_empty() {
        anyhow::bail!("Transcript is empty for meeting '{}'", meeting.name);
    }

    let prompt_name = prompt_name.unwrap_or("both");

    let prompts: Vec<(&str, &str)> = match prompt_name {
        "summary" => vec![("Summary", PROMPT_SUMMARY)],
        "action-items" => vec![("Action Items", PROMPT_ACTION_ITEMS)],
        "both" => vec![
            ("Summary", PROMPT_SUMMARY),
            ("Action Items", PROMPT_ACTION_ITEMS),
        ],
        custom => {
            // Treat as a custom prompt
            vec![("Custom", custom)]
        }
    };

    println!("Summarizing meeting: {}", meeting.name);
    println!("Using model: {}\n", config.llm.model);

    let mut summary_content = String::new();

    for (label, prompt_template) in &prompts {
        println!("## {label}\n");
        summary_content.push_str(&format!("## {label}\n\n"));

        let full_prompt = if prompt_name == "summary"
            || prompt_name == "action-items"
            || prompt_name == "both"
        {
            format!("{prompt_template}{transcript}")
        } else {
            format!("{prompt_template}\n\nTranscript:\n{transcript}")
        };

        let result = ollama::generate(
            &config.llm.endpoint,
            &config.llm.model,
            &full_prompt,
            |token| {
                print!("{token}");
                io::stdout().flush().ok();
            },
        )
        .await?;

        summary_content.push_str(&result);
        summary_content.push_str("\n\n");
        println!("\n");
    }

    // Write summary to file
    let summary_path = meeting.path.join("summary.md");
    fs::write(&summary_path, &summary_content)?;
    println!("Summary saved to: {}", summary_path.display());

    Ok(())
}
