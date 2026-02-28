use anyhow::{Context, Result};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};

#[derive(Serialize)]
struct GenerateRequest {
    model: String,
    prompt: String,
    stream: bool,
}

#[derive(Deserialize)]
struct GenerateResponse {
    response: String,
    done: bool,
}

/// Stream a completion from the Ollama API, calling `on_token` for each token.
/// Returns the full concatenated response.
pub async fn generate(
    endpoint: &str,
    model: &str,
    prompt: &str,
    mut on_token: impl FnMut(&str),
) -> Result<String> {
    let url = format!("{endpoint}/api/generate");

    let request = GenerateRequest {
        model: model.to_string(),
        prompt: prompt.to_string(),
        stream: true,
    };

    let client = reqwest::Client::new();
    let response = client
        .post(&url)
        .json(&request)
        .send()
        .await
        .with_context(|| format!("failed to connect to Ollama at {endpoint}"))?;

    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        anyhow::bail!("Ollama returned {status}: {body}");
    }

    let mut full_response = String::new();
    let mut stream = response.bytes_stream();

    while let Some(chunk) = stream.next().await {
        let chunk = chunk.context("error reading Ollama stream")?;
        let text = String::from_utf8_lossy(&chunk);

        // Each line is a JSON object
        for line in text.lines() {
            if line.is_empty() {
                continue;
            }
            if let Ok(parsed) = serde_json::from_str::<GenerateResponse>(line) {
                on_token(&parsed.response);
                full_response.push_str(&parsed.response);
                if parsed.done {
                    return Ok(full_response);
                }
            }
        }
    }

    Ok(full_response)
}
