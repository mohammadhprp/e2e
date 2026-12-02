//! Render request and assertion templates for a single scenario.

use anyhow::{Context, Result, bail, ensure};
use reqwest::Url;
use serde_json::Value;
use std::{collections::BTreeMap, env, fmt::Write as _};

pub(crate) type Captures = BTreeMap<String, Value>;

pub(crate) struct Scope<'a> {
    pub(crate) base: &'a Url,
    pub(crate) captures: &'a Captures,
}

impl Scope<'_> {
    pub(crate) fn text(&self, input: &str) -> Result<String> {
        self.render(input, |value| Ok(value.to_owned()))
    }

    pub(crate) fn url(&self, input: &str) -> Result<Url> {
        let expanded = self.render(input, encode_url_value)?;
        let url = Url::parse(&expanded).context("Invalid expanded request URL")?;
        ensure!(
            url.origin() == self.base.origin()
                && url.username().is_empty()
                && url.password().is_none()
                && url.fragment().is_none(),
            "Expanded request URL is outside the configured origin or contains credentials or a fragment"
        );
        Ok(url)
    }

    pub(crate) fn json(&self, input: &Value) -> Result<Value> {
        map_json(input, &mut |text| {
            if let Some(name) = exact_capture(text) {
                return Ok(self.capture(name)?.clone());
            }
            Ok(Value::String(self.text(text)?))
        })
    }

    fn capture(&self, name: &str) -> Result<&Value> {
        self.captures
            .get(name)
            .with_context(|| format!("Capture {name} is unavailable"))
    }

    fn render(&self, text: &str, encode: impl Fn(&str) -> Result<String>) -> Result<String> {
        interpolate(text, |key| {
            if key == "base_url" {
                return Ok(self.base.as_str().trim_end_matches('/').into());
            }
            let value = if let Some(name) = key.strip_prefix("env.") {
                env::var(name)
                    .ok()
                    .filter(|v| !v.is_empty())
                    .with_context(|| format!("Environment variable {name} is missing or empty"))?
            } else if let Some(name) = key.strip_prefix("vars.") {
                match self.capture(name)? {
                    Value::String(text) => text.clone(),
                    scalar @ (Value::Number(_) | Value::Bool(_)) => scalar.to_string(),
                    _ => bail!("Capture {name} is not a string, number or boolean"),
                }
            } else {
                bail!("Unknown template expression");
            };
            encode(&value)
        })
    }
}

fn encode_url_value(text: &str) -> Result<String> {
    ensure!(
        !matches!(text, "." | ".."),
        "URL template value cannot be a dot segment"
    );
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'~' | b'.') {
            out.push(char::from(byte));
        } else {
            write!(out, "%{byte:02X}").expect("writing to a String cannot fail");
        }
    }
    Ok(out)
}

pub(crate) fn missing_capture<'a>(
    texts: impl IntoIterator<Item = &'a str>,
    json_values: impl IntoIterator<Item = &'a Value>,
    captures: &Captures,
) -> Option<String> {
    let mut missing = None;
    let mut check = |text: &str| {
        let _ = interpolate(text, |key| {
            if let Some(name) = key.strip_prefix("vars.")
                && !captures.contains_key(name)
            {
                missing.get_or_insert_with(|| name.to_owned());
            }
            Ok(String::new())
        });
        Ok(Value::Null)
    };
    for text in texts {
        let _ = check(text);
    }
    for value in json_values {
        let _ = map_json(value, &mut check);
    }
    missing
}

pub(crate) fn identifier(value: &str) -> bool {
    let mut bytes = value.bytes();
    bytes
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == b'_')
        && bytes.all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

pub(crate) fn interpolate(
    mut text: &str,
    mut resolve: impl FnMut(&str) -> Result<String>,
) -> Result<String> {
    let mut output = String::new();
    while let Some(start) = text.find("${") {
        let (literal, rest) = text.split_at(start);
        let (key, remaining) = rest[2..]
            .split_once('}')
            .context("unclosed template expression")?;
        output.push_str(literal);
        output.push_str(&resolve(key)?);
        text = remaining;
    }
    output.push_str(text);
    Ok(output)
}

pub(crate) fn map_json(
    value: &Value,
    render: &mut impl FnMut(&str) -> Result<Value>,
) -> Result<Value> {
    match value {
        Value::String(text) => render(text),
        Value::Array(items) => items.iter().map(|v| map_json(v, render)).collect(),
        Value::Object(fields) => fields
            .iter()
            .map(|(k, v)| Ok((k.clone(), map_json(v, render)?)))
            .collect(),
        other => Ok(other.clone()),
    }
}

fn exact_capture(text: &str) -> Option<&str> {
    text.strip_prefix("${vars.")
        .and_then(|text| text.strip_suffix('}'))
        .filter(|name| identifier(name))
}
