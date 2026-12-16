use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use compute_core::{Settings, credential, field};
use serde_json::{Value, json};
use std::{path::Path, time::Duration};

pub fn image_url(path: &Path) -> Result<Value> {
    ensure!(
        path.is_file() && path.metadata()?.len() <= 20 * 1024 * 1024,
        "image missing or exceeds 20 MiB"
    );
    let bytes = std::fs::read(path)?;
    let mime = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png"
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        "image/jpeg"
    } else {
        anyhow::bail!("expected PNG or JPEG")
    };
    Ok(
        json!({"type":"image_url","image_url":{"url":format!("data:{mime};base64,{}",STANDARD.encode(bytes))}}),
    )
}
pub fn chat(cfg: &Settings, spec: &Value, draft_key: Option<&str>) -> Result<Value> {
    cfg.validate()?;
    ensure!(
        spec.get("baseUrl").is_none() && spec.get("apiKey").is_none(),
        "configure endpoints and credentials using provider settings"
    );
    let name = spec["profile"].as_str().unwrap_or(&cfg.active);
    let profile = cfg.profiles.get(name).context("unknown model profile")?;
    let id = spec["provider"].as_str().unwrap_or(&profile.provider);
    let provider = cfg.providers.get(id).context("unknown provider")?;
    let model = spec["model"].as_str().unwrap_or(&profile.model);
    let mut body = json!(profile.parameters);
    body["model"] = json!(model);
    body["temperature"] = json!(profile.temperature);
    for (k, v) in spec.as_object().context("invalid chat parameters")? {
        let k = match k.as_str() {
            "maxOutputTokens" | "maxTokens" => "max_tokens",
            "topP" => "top_p",
            "toolChoice" => "tool_choice",
            "responseFormat" => "response_format",
            "parallelToolCalls" => "parallel_tool_calls",
            v => v,
        };
        if matches!(
            k,
            "temperature"
                | "max_tokens"
                | "max_completion_tokens"
                | "top_p"
                | "tools"
                | "tool_choice"
                | "parallel_tool_calls"
                | "messages"
                | "response_format"
                | "reasoning"
                | "stop"
                | "seed"
        ) {
            body[k] = v.clone()
        }
    }
    let messages = body["messages"]
        .as_array_mut()
        .context("messages required")?;
    ensure!(!messages.is_empty(), "messages required");
    for msg in messages {
        if let Some(parts) = msg["content"].as_array_mut() {
            for part in parts {
                if part["type"] == "image_path" {
                    *part = image_url(Path::new(field(part, "path")?))?
                }
            }
        }
    }
    let ms = spec["timeoutMs"].as_u64().unwrap_or(profile.timeout * 1000);
    ensure!((1..=3600000).contains(&ms), "invalid timeout");
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_millis(ms))
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let mut req = client
        .post(format!(
            "{}/chat/completions",
            provider.endpoint.trim_end_matches('/')
        ))
        .json(&body);
    if provider.authenticated {
        let key = match draft_key {
            Some(k) => k.to_string(),
            None => credential(&format!("key-{id}"))?.context("provider API key required")?,
        };
        ensure!(!key.trim().is_empty(), "missing provider key");
        req = req.bearer_auth(key);
    }
    let r: Value = req.send()?.error_for_status()?.json()?;
    let choice = &r["choices"][0];
    ensure!(choice["message"].is_object(), "missing assistant message");
    Ok(
        json!({"provider":id,"model":model,"message":choice["message"],"finishReason":choice["finish_reason"],"usage":r["usage"]}),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_missing_messages() {
        assert!(chat(&Settings::default(), &json!({}), None).is_err());
    }
    #[test]
    fn mock_completion() {
        use std::{
            io::{Read, Write},
            net::TcpListener,
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut s = Settings::default();
        s.providers.get_mut("local").unwrap().endpoint =
            format!("http://{}", listener.local_addr().unwrap());
        let thread = std::thread::spawn(move || {
            let (mut c, _) = listener.accept().unwrap();
            let mut buf = [0; 8192];
            let n = c.read(&mut buf).unwrap();
            assert!(String::from_utf8_lossy(&buf[..n]).starts_with("POST /chat/completions"));
            c.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{\"choices\":[{\"message\":{\"content\":\"ok\"}}]}").unwrap();
        });
        assert_eq!(
            chat(
                &s,
                &json!({"messages":[{"role":"user","content":"test"}]}),
                None
            )
            .unwrap()["message"]["content"],
            "ok"
        );
        thread.join().unwrap();
    }
}
