//! The v1 JSON selector grammar: root, object fields, and array indices.

use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;

enum Segment<'a> {
    Field(&'a str),
    Index(usize),
}

fn parse(path: &str) -> Result<Vec<Segment<'_>>> {
    let mut rest = path
        .strip_prefix('$')
        .context("JSON path must start with $")?;
    let mut segments = Vec::new();
    while !rest.is_empty() {
        if let Some(field) = rest.strip_prefix('.') {
            let end = field.find(['.', '[']).unwrap_or(field.len());
            let (name, next) = field.split_at(end);
            ensure!(
                !name.is_empty()
                    && name
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-')),
                "invalid JSON field name"
            );
            segments.push(Segment::Field(name));
            rest = next;
        } else if let Some(index) = rest.strip_prefix('[') {
            let (digits, next) = index.split_once(']').context("unclosed JSON array index")?;
            ensure!(
                !digits.is_empty() && digits.bytes().all(|c| c.is_ascii_digit()),
                "invalid JSON array index"
            );
            segments.push(Segment::Index(digits.parse()?));
            rest = next;
        } else {
            bail!("invalid JSON path");
        }
    }
    Ok(segments)
}

pub(crate) fn validate(path: &str) -> Result<()> {
    parse(path).map(|_| ())
}

pub(crate) fn select<'a>(mut value: &'a Value, path: &str) -> Option<&'a Value> {
    for segment in parse(path).ok()? {
        value = match segment {
            Segment::Field(field) => value.get(field)?,
            Segment::Index(i) => value.get(i)?,
        };
    }
    Some(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn selects_nested_values_and_distinguishes_null_from_missing() {
        let value = json!({"items": [{"id": null}]});
        assert_eq!(select(&value, "$"), Some(&value));
        assert_eq!(select(&value, "$.items[0].id"), Some(&Value::Null));
        assert_eq!(select(&value, "$.items[1].id"), None);
        assert!(validate("$.items[*].id").is_err());
    }
}
