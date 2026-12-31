#[cfg(test)]
#[path = "tests.rs"]
mod tests;

use serde_json::json;
use std::{collections::HashSet, time::Duration};

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Model {
    pub(crate) router: Option<String>,
    pub(crate) provider: String,
    pub(crate) model: String,
    pub(crate) reasoning: String,
}

impl Model {
    pub(crate) fn route(&self) -> String {
        let route = format!("{}/{}/{}", self.provider, self.model, self.reasoning);

        match &self.router {
            Some(router) => format!("{router}/{route}"),
            None => route,
        }
    }

    pub(crate) fn parse_all(values: &[String]) -> Result<Vec<Self>, Box<dyn std::error::Error>> {
        let models = values
            .iter()
            .map(|value| Self::parse(value))
            .collect::<Result<Vec<_>, _>>()?;

        if models.is_empty() {
            return Err("models must contain at least one model".into());
        }

        let mut output_names = HashSet::new();
        for model in &models {
            let output_name = model.short_name();
            if !output_names.insert(output_name) {
                return Err(
                    format!("Models have colliding response filenames: {output_name}").into(),
                );
            }
        }

        Ok(models)
    }

    pub(crate) fn parse(value: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let parts: Vec<_> = value.split('/').collect();

        if parts.iter().any(|part| {
            part.is_empty()
                || matches!(*part, "." | "..")
                || !part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"-._".contains(&byte))
        }) {
            return Err(format!("Invalid model route: {value}").into());
        }

        match parts.as_slice() {
            ["openrouter", provider, namespace, model, reasoning] => Ok(Self {
                router: Some("openrouter".into()),
                provider: (*provider).into(),
                model: format!("{namespace}/{model}"),
                reasoning: (*reasoning).into(),
            }),
            ["openai", model, reasoning] => Ok(Self {
                router: None,
                provider: "openai".into(),
                model: (*model).into(),
                reasoning: (*reasoning).into(),
            }),
            _ => Err(format!("Unsupported model route: {value}").into()),
        }
    }

    pub(crate) fn short_name(&self) -> &str {
        self.model.rsplit('/').next().unwrap_or(&self.model)
    }

    pub(crate) fn call(&self, prompt: &str) -> Result<String, Box<dyn std::error::Error>> {
        if self.router.as_deref() == Some("openrouter") {
            return call_openrouter_routed(
                &openrouter_api_key()?,
                &self.provider,
                &self.model,
                &self.reasoning,
                prompt,
            );
        }

        call_openai(&self.model, &self.reasoning, prompt)
    }
}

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
    parse_chat_completion_content(
        body,
        "OpenRouter response is missing message content",
        "OpenRouter response contains empty message content",
    )
}

fn parse_chat_completion_content(
    body: &str,
    missing_content_error: &'static str,
    empty_content_error: &'static str,
) -> Result<String, Box<dyn std::error::Error>> {
    let parsed: serde_json::Value = serde_json::from_str(body)?;

    let content = parsed["choices"][0]["message"]["content"]
        .as_str()
        .ok_or(missing_content_error)?;

    if content.trim().is_empty() {
        return Err(empty_content_error.into());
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
            "Model route components must be nonempty and have no surrounding whitespace".into(),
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

    let body = request_chat_completion(
        "OpenAI",
        "https://api.openai.com/v1/chat/completions",
        key.trim(),
        &json!({
            "model": model,
            "reasoning_effort": reasoning,
            "messages": [{"role": "user", "content": prompt}]
        }),
    )?;

    let content_error = "OpenAI response is missing nonempty message content";
    parse_chat_completion_content(&body, content_error, content_error)
}

fn request_openrouter(
    api_key: &str,
    request: &serde_json::Value,
) -> Result<String, Box<dyn std::error::Error>> {
    let body = request_chat_completion(
        "OpenRouter",
        "https://openrouter.ai/api/v1/chat/completions",
        api_key,
        request,
    )?;

    parse_response_content(&body)
}

fn request_chat_completion(
    provider: &str,
    endpoint: &str,
    api_key: &str,
    request: &serde_json::Value,
) -> Result<String, Box<dyn std::error::Error>> {
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(5 * 60))
        .build()?;

    let response = client
        .post(endpoint)
        .bearer_auth(api_key)
        .json(request)
        .send()?;

    let status = response.status();
    let body = response.text()?;

    if !status.is_success() {
        return Err(format!("{provider} request failed with {status}: {body}").into());
    }

    Ok(body)
}
