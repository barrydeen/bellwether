use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tracing::{debug, warn};

use crate::models::{DiscoverModelsResponse, TestLlmResponse};

#[derive(Clone)]
pub struct LlmClient {
    http: Client,
}

#[derive(Debug, Clone)]
pub struct LlmCompletion {
    pub content: String,
    pub model_used: String,
}

#[derive(Debug, Deserialize)]
struct ModelsListResponse {
    data: Vec<ModelEntry>,
}

#[derive(Debug, Deserialize)]
struct ModelEntry {
    id: String,
}

#[derive(Debug, Serialize)]
struct ChatCompletionRequest<'a> {
    model: &'a str,
    messages: Vec<ChatMessage<'a>>,
    temperature: f32,
    max_tokens: u32,
}

#[derive(Debug, Serialize)]
struct ChatMessage<'a> {
    role: &'a str,
    content: &'a str,
}

#[derive(Debug, Deserialize)]
struct ChatCompletionResponse {
    model: Option<String>,
    choices: Vec<ChatChoice>,
}

#[derive(Debug, Deserialize)]
struct ChatChoice {
    message: ChatChoiceMessage,
}

#[derive(Debug, Deserialize)]
struct ChatChoiceMessage {
    content: Option<String>,
    #[serde(default)]
    reasoning_content: Option<String>,
}

impl Default for LlmClient {
    fn default() -> Self {
        Self::new()
    }
}

impl LlmClient {
    pub fn new() -> Self {
        let http = Client::builder()
            .timeout(Duration::from_secs(240))
            .connect_timeout(Duration::from_secs(15))
            .build()
            .expect("Failed to build reqwest client for LLM");
        Self { http }
    }

    pub async fn list_models(&self, base_url: &str, api_key: &str) -> Result<Vec<String>> {
        let base = normalize_base_url(base_url)?;
        let url = format!("{base}/models");

        let mut req = self.http.get(&url).timeout(Duration::from_secs(20));
        if !api_key.trim().is_empty() {
            req = req.bearer_auth(api_key.trim());
        }

        let resp = req
            .send()
            .await
            .with_context(|| format!("Failed to reach LLM endpoint at {url}"))?;

        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(anyhow!(
                "LLM /models returned HTTP {}: {}",
                status,
                truncate(&body, 300)
            ));
        }

        let parsed: ModelsListResponse = serde_json::from_str(&body)
            .with_context(|| format!("Failed to parse /models JSON: {}", truncate(&body, 300)))?;

        let models: Vec<String> = parsed.data.into_iter().map(|m| m.id).collect();
        Ok(models)
    }

    pub async fn resolve_model(
        &self,
        base_url: &str,
        api_key: &str,
        requested_model: &str,
    ) -> Result<String> {
        let trimmed = requested_model.trim();
        if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case("auto") {
            return Ok(trimmed.to_string());
        }

        let models = self.list_models(base_url, api_key).await?;
        models
            .into_iter()
            .next()
            .ok_or_else(|| anyhow!("No models returned by {base_url}/models"))
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn chat_completion(
        &self,
        base_url: &str,
        api_key: &str,
        model: &str,
        system_prompt: &str,
        user_prompt: &str,
        temperature: f32,
        max_tokens: u32,
    ) -> Result<LlmCompletion> {
        let base = normalize_base_url(base_url)?;
        let resolved_model = self.resolve_model(&base, api_key, model).await?;
        let url = format!("{base}/chat/completions");

        let payload = ChatCompletionRequest {
            model: &resolved_model,
            messages: vec![
                ChatMessage {
                    role: "system",
                    content: system_prompt,
                },
                ChatMessage {
                    role: "user",
                    content: user_prompt,
                },
            ],
            temperature,
            max_tokens,
        };

        debug!(
            model = %resolved_model,
            url = %url,
            max_tokens = max_tokens,
            "Sending chat completion request"
        );

        let mut req = self.http.post(&url).json(&payload);
        if !api_key.trim().is_empty() {
            req = req.bearer_auth(api_key.trim());
        }

        let resp = req
            .send()
            .await
            .with_context(|| format!("LLM chat completion request failed to {url}"))?;

        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(anyhow!(
                "LLM /chat/completions returned HTTP {}: {}",
                status,
                truncate(&body, 400)
            ));
        }

        let parsed: ChatCompletionResponse = serde_json::from_str(&body).with_context(|| {
            format!(
                "Failed to parse /chat/completions JSON: {}",
                truncate(&body, 400)
            )
        })?;

        let choice = parsed
            .choices
            .into_iter()
            .next()
            .ok_or_else(|| anyhow!("LLM response contained zero choices"))?;

        let raw_content = choice
            .message
            .content
            .filter(|s| !s.trim().is_empty())
            .or(choice.message.reasoning_content)
            .unwrap_or_default();

        let cleaned = strip_think_blocks(&raw_content);
        if cleaned.is_empty() {
            warn!("LLM returned empty content after stripping think tags");
        }

        Ok(LlmCompletion {
            content: cleaned,
            model_used: parsed.model.unwrap_or(resolved_model),
        })
    }

    pub async fn discover_models(&self, base_url: &str, api_key: &str) -> DiscoverModelsResponse {
        let start = Instant::now();
        if base_url.trim().is_empty() {
            return DiscoverModelsResponse {
                ok: false,
                models: vec![],
                latency_ms: 0,
                error: Some("LLM base URL is not configured".to_string()),
            };
        }

        match self.list_models(base_url, api_key).await {
            Ok(models) => DiscoverModelsResponse {
                ok: true,
                models,
                latency_ms: start.elapsed().as_millis() as u64,
                error: None,
            },
            Err(err) => DiscoverModelsResponse {
                ok: false,
                models: vec![],
                latency_ms: start.elapsed().as_millis() as u64,
                error: Some(err.to_string()),
            },
        }
    }

    pub async fn test_connection(
        &self,
        base_url: &str,
        api_key: &str,
        requested_model: &str,
    ) -> TestLlmResponse {
        let start = Instant::now();
        if base_url.trim().is_empty() {
            return TestLlmResponse {
                ok: false,
                latency_ms: 0,
                models: vec![],
                active_model: None,
                sample_response: None,
                error: Some("LLM base URL is not configured".to_string()),
            };
        }

        let models = match self.list_models(base_url, api_key).await {
            Ok(m) => m,
            Err(err) => {
                return TestLlmResponse {
                    ok: false,
                    latency_ms: start.elapsed().as_millis() as u64,
                    models: vec![],
                    active_model: None,
                    sample_response: None,
                    error: Some(err.to_string()),
                };
            }
        };

        let chosen_model = if !requested_model.trim().is_empty()
            && !requested_model.trim().eq_ignore_ascii_case("auto")
        {
            requested_model.trim().to_string()
        } else if let Some(first) = models.first() {
            first.clone()
        } else {
            return TestLlmResponse {
                ok: false,
                latency_ms: start.elapsed().as_millis() as u64,
                models,
                active_model: None,
                sample_response: None,
                error: Some("Connected to /models, but no models are available".to_string()),
            };
        };

        match self
            .chat_completion(
                base_url,
                api_key,
                &chosen_model,
                "You are a concise health-check responder. Answer immediately without lengthy reasoning.",
                "Reply with exactly: BELLWETHER_OK",
                0.0,
                1024,
            )
            .await
        {
            Ok(completion) => TestLlmResponse {
                ok: true,
                latency_ms: start.elapsed().as_millis() as u64,
                models,
                active_model: Some(completion.model_used),
                sample_response: Some(truncate(&completion.content, 120)),
                error: None,
            },
            Err(err) => TestLlmResponse {
                ok: false,
                latency_ms: start.elapsed().as_millis() as u64,
                models,
                active_model: Some(chosen_model),
                sample_response: None,
                error: Some(err.to_string()),
            },
        }
    }
}

pub fn normalize_base_url(raw: &str) -> Result<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err(anyhow!("LLM base URL is empty"));
    }
    if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
        return Err(anyhow!(
            "LLM base URL must start with http:// or https:// (got: {trimmed})"
        ));
    }
    Ok(trimmed.to_string())
}

/// Strips `<think>...</think>` blocks emitted by reasoning models (e.g. DeepSeek-R1, Qwen3-Thinking),
/// including unclosed `<think>` preambles if output was truncated mid-thought.
pub fn strip_think_blocks(input: &str) -> String {
    let mut result = input.to_string();
    loop {
        let lower = result.to_ascii_lowercase();
        let Some(start_idx) = lower.find("<think>") else {
            break;
        };
        if let Some(rel_end) = lower[start_idx..].find("</think>") {
            let end_idx = start_idx + rel_end + "</think>".len();
            result.replace_range(start_idx..end_idx, "");
        } else {
            // Unclosed <think> tag: if there is content before it, keep that; otherwise strip tag only
            let before = result[..start_idx].trim();
            if !before.is_empty() {
                result.truncate(start_idx);
            } else {
                result.replace_range(start_idx..start_idx + "<think>".len(), "");
            }
            break;
        }
    }
    result.trim().to_string()
}

/// Extracts a JSON Value from LLM output that may contain markdown code fences or prose around JSON.
pub fn extract_json_value(raw: &str) -> Result<Value> {
    let cleaned = strip_think_blocks(raw);

    // 1. Direct parse
    if let Ok(v) = serde_json::from_str::<Value>(&cleaned) {
        return Ok(v);
    }

    // 2. Strip ```json ... ``` or ``` ... ``` fences
    if let Some(fenced) = extract_fenced_block(&cleaned) {
        if let Ok(v) = serde_json::from_str::<Value>(fenced) {
            return Ok(v);
        }
    }

    // 3. Find outermost { ... } or [ ... ]
    if let (Some(start), Some(end)) = (cleaned.find('{'), cleaned.rfind('}')) {
        if start < end {
            if let Ok(v) = serde_json::from_str::<Value>(&cleaned[start..=end]) {
                return Ok(v);
            }
        }
    }
    if let (Some(start), Some(end)) = (cleaned.find('['), cleaned.rfind(']')) {
        if start < end {
            if let Ok(v) = serde_json::from_str::<Value>(&cleaned[start..=end]) {
                return Ok(v);
            }
        }
    }

    // 4. Attempt to repair truncated JSON (e.g. if a reasoning model hit max_tokens mid-string)
    if let Some(v) = repair_truncated_json(&cleaned) {
        return Ok(v);
    }

    Err(anyhow!(
        "Could not parse JSON from LLM output: {}",
        truncate(&cleaned, 240)
    ))
}

/// Attempts to repair a JSON object/array truncated mid-generation (e.g., unterminated string
/// or missing closing braces/brackets) and returns a parsed `serde_json::Value` if recoverable.
pub fn repair_truncated_json(input: &str) -> Option<Value> {
    let start_obj = input.find('{');
    let start_arr = input.find('[');
    let start = match (start_obj, start_arr) {
        (Some(o), Some(a)) => o.min(a),
        (Some(o), None) => o,
        (None, Some(a)) => a,
        (None, None) => return None,
    };

    let mut slice = input[start..].trim();
    if let Some(stripped) = slice.strip_suffix("```") {
        slice = stripped.trim_end();
    }

    // Try closing directly first; if that fails (e.g. truncated mid-key or mid-token),
    // iteratively trim back to the last comma outside strings and re-close.
    if let Some(v) = try_close_json_fragment(slice) {
        return Some(v);
    }

    let mut candidate = slice;
    while let Some(pos) = candidate.rfind(',') {
        candidate = candidate[..pos].trim_end();
        if candidate.is_empty() {
            break;
        }
        if let Some(v) = try_close_json_fragment(candidate) {
            return Some(v);
        }
    }

    None
}

fn try_close_json_fragment(fragment: &str) -> Option<Value> {
    let mut out = String::with_capacity(fragment.len() + 32);
    let mut stack: Vec<char> = Vec::new();
    let mut in_string = false;
    let mut escaped = false;

    for ch in fragment.chars() {
        if in_string {
            if escaped {
                out.push(ch);
                escaped = false;
                continue;
            }
            match ch {
                '\\' => {
                    out.push(ch);
                    escaped = true;
                }
                '"' => {
                    out.push(ch);
                    in_string = false;
                }
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c => out.push(c),
            }
        } else {
            match ch {
                '"' => {
                    in_string = true;
                    out.push(ch);
                }
                '{' => {
                    stack.push('}');
                    out.push(ch);
                }
                '[' => {
                    stack.push(']');
                    out.push(ch);
                }
                '}' | ']' => {
                    if stack.last() == Some(&ch) {
                        stack.pop();
                        out.push(ch);
                        if stack.is_empty() {
                            break;
                        }
                    }
                }
                c => out.push(c),
            }
        }
    }

    if in_string {
        if escaped {
            out.pop();
        }
        out.push('"');
    }

    let trimmed = out.trim_end().trim_end_matches(',').trim_end();
    let mut closed = trimmed.to_string();
    if closed.ends_with(':') {
        closed.push_str(" null");
    }

    while let Some(delim) = stack.pop() {
        let t = closed.trim_end().trim_end_matches(',').trim_end().to_string();
        closed = t;
        closed.push(delim);
    }

    serde_json::from_str::<Value>(&closed).ok()
}

fn extract_fenced_block(s: &str) -> Option<&str> {
    let start = s.find("```")?;
    let after_ticks = &s[start + 3..];
    let body_start = after_ticks.find('\n')? + 1;
    let body = &after_ticks[body_start..];
    let end = body.rfind("```")?;
    Some(body[..end].trim())
}

fn truncate(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let taken: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{taken}...")
    } else {
        taken
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_strip_think_blocks() {
        let raw = "<think>let me calculate DCF...</think>\n\n# Executive Summary\nAlphabet is strong.";
        assert_eq!(
            strip_think_blocks(raw),
            "# Executive Summary\nAlphabet is strong."
        );
    }

    #[test]
    fn test_extract_json_fenced() {
        let raw = "<think>reasoning</think>\nHere is the JSON:\n```json\n{\"verdict\": \"Buy\", \"fair_value\": 210.5}\n```";
        let v = extract_json_value(raw).unwrap();
        assert_eq!(v["verdict"], "Buy");
        assert_eq!(v["fair_value"], 210.5);
    }
}
