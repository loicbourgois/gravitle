#[cfg(test)]
#[path = "tests.rs"]
mod tests;

use serde_json::json;
use std::time::Duration;

pub fn openrouter_api_key() -> Result<String, Box<dyn std::error::Error>> {
    let home = std::env::var_os("HOME").ok_or("HOME is not set")?;
    let path =
        std::path::PathBuf::from(home).join("github.com/loicbourgois/gravitle_local/secrets.yml");

    read_api_key(&path)
}

fn read_api_key(path: &std::path::Path) -> Result<String, Box<dyn std::error::Error>> {
    let display_path = crate::logging::display_path(path);
    let contents = std::fs::read_to_string(path).map_err(|error| {
        format!("Could not read OpenRouter secrets file {display_path}: {error}")
    })?;

    let secrets: serde_yaml::Value = serde_yaml::from_str(&contents).map_err(|error| {
        format!("Could not parse OpenRouter secrets file {display_path}: {error}")
    })?;

    let key = secrets
        .get("openrouter")
        .and_then(|openrouter| openrouter.get("key"))
        .and_then(serde_yaml::Value::as_str)
        .ok_or_else(|| {
            format!(
                "OpenRouter secrets file {display_path} must contain a string at openrouter.key"
            )
        })?
        .trim();

    if key.is_empty() {
        return Err(
            format!("OpenRouter API key at openrouter.key in {display_path} is empty").into(),
        );
    }

    Ok(key.to_owned())
}

fn routed_request(provider: &str, model: &str, reasoning: &str, prompt: &str) -> serde_json::Value {
    json!({
        "model": model,
        "messages": [{"role": "user", "content": prompt}],
        "reasoning": {"effort": reasoning},
        "provider": {
            "only": [provider],
            "allow_fallbacks": false
        }
    })
}

fn parse_response_content(body: &str) -> Result<String, Box<dyn std::error::Error>> {
    let parsed: serde_json::Value = serde_json::from_str(body)?;

    let content = parsed["choices"][0]["message"]["content"]
        .as_str()
        .ok_or("OpenRouter response is missing message content")?;

    if content.trim().is_empty() {
        return Err("OpenRouter response contains empty message content".into());
    }

    // Validate without changing the model's Markdown formatting.
    Ok(content.to_owned())
}

pub fn call_openrouter_routed(
    api_key: &str,
    provider: &str,
    model: &str,
    reasoning: &str,
    prompt: &str,
) -> Result<String, Box<dyn std::error::Error>> {
    request_openrouter(api_key, &routed_request(provider, model, reasoning, prompt))
}

pub fn call_openrouter(
    api_key: &str,
    model: &str,
    prompt: &str,
) -> Result<String, Box<dyn std::error::Error>> {
    let components: Vec<_> = model.split('/').collect();

    if components
        .iter()
        .any(|component| component.is_empty() || component.trim() != *component)
    {
        return Err(
            "Model route components must be nonempty and have no surrounding whitespace"
                .into(),
        );
    }

    match components.as_slice() {
        ["openrouter", provider, namespace, name, reasoning] => {
            let routed_model = format!("{namespace}/{name}");
            call_openrouter_routed(api_key, provider, &routed_model, reasoning, prompt)
        }
        ["openai", name, reasoning] => call_openai(name, reasoning, prompt),
        _ => Err(
            "Expected openrouter/<provider>/<namespace>/<model>/<reasoning> \
             or openai/<model>/<reasoning>"
                .into(),
        ),
    }
}

pub(crate) fn call_openai(
    model: &str,
    reasoning: &str,
    prompt: &str,
) -> Result<String, Box<dyn std::error::Error>> {
    let key = std::env::var("OPENAI_API_KEY").map_err(|_| "OPENAI_API_KEY is not set")?;

    if key.trim().is_empty() {
        return Err("OPENAI_API_KEY is empty".into());
    }

    let response = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(5 * 60))
        .build()?
        .post("https://api.openai.com/v1/chat/completions")
        .bearer_auth(key.trim())
        .json(&json!({
            "model": model,
            "reasoning_effort": reasoning,
            "messages": [{"role": "user", "content": prompt}]
        }))
        .send()?;

    let status = response.status();
    let body = response.text()?;

    if !status.is_success() {
        return Err(format!("OpenAI request failed with {status}: {body}").into());
    }

    let parsed: serde_json::Value = serde_json::from_str(&body)?;
    let content = parsed["choices"][0]["message"]["content"]
        .as_str()
        .filter(|content| !content.trim().is_empty())
        .ok_or("OpenAI response is missing nonempty message content")?;

    Ok(content.to_owned())
}

fn request_openrouter(
    api_key: &str,
    request: &serde_json::Value,
) -> Result<String, Box<dyn std::error::Error>> {
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(5 * 60))
        .build()?;

    let response = client
        .post("https://openrouter.ai/api/v1/chat/completions")
        .bearer_auth(api_key)
        .json(request)
        .send()?;

    let status = response.status();
    let body = response.text()?;

    if !status.is_success() {
        return Err(format!("OpenRouter request failed with {status}: {body}").into());
    }

    parse_response_content(&body)
}
