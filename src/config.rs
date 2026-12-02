//! Load and validate the environments that a suite can target.

use crate::yaml;
use anyhow::{Context, Result, ensure};
use reqwest::Url;
use serde::Deserialize;
use std::{collections::BTreeMap, path::Path, time::Duration};

const DEFAULT_TIMEOUT_MS: u64 = 5_000;
const MAX_TIMEOUT_MS: u64 = 300_000;

pub(crate) struct Config {
    environments: BTreeMap<String, Environment>,
}

pub(crate) struct Environment {
    pub(crate) base_url: Url,
    pub(crate) timeout: Duration,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfigFile {
    version: u32,
    environments: BTreeMap<String, EnvironmentFile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EnvironmentFile {
    base_url: String,
    #[serde(default = "default_timeout_ms")]
    timeout_ms: u64,
}

fn default_timeout_ms() -> u64 {
    DEFAULT_TIMEOUT_MS
}

impl Config {
    pub(crate) fn load(path: &Path) -> Result<Self> {
        let file: ConfigFile = yaml::read(path)?;
        Self::validate(file).with_context(|| format!("validate {}", path.display()))
    }

    fn validate(file: ConfigFile) -> Result<Self> {
        ensure!(file.version == 1, "unsupported config version (expected 1)");
        ensure!(
            !file.environments.is_empty(),
            "config needs at least one environment"
        );
        let environments = file
            .environments
            .into_iter()
            .map(|(name, raw)| {
                let environment = Environment::validate(&name, raw)?;
                Ok((name, environment))
            })
            .collect::<Result<_>>()?;
        Ok(Self { environments })
    }

    pub(crate) fn environment(&self, name: &str) -> Result<&Environment> {
        self.environments
            .get(name)
            .with_context(|| format!("unknown environment {name:?}"))
    }
}

impl Environment {
    fn validate(name: &str, file: EnvironmentFile) -> Result<Self> {
        let mut bytes = name.bytes();
        ensure!(
            bytes.next().is_some_and(|c| c.is_ascii_alphanumeric())
                && bytes.all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')),
            "invalid environment name {name:?}; use letters, digits, hyphens or underscores, starting with a letter or digit"
        );
        let base_url =
            Url::parse(&file.base_url).with_context(|| format!("invalid base_url for {name}"))?;
        ensure!(
            matches!(base_url.scheme(), "http" | "https")
                && base_url.host().is_some()
                && base_url.username().is_empty()
                && base_url.password().is_none()
                && base_url.query().is_none()
                && base_url.fragment().is_none(),
            "base_url for {name} must be HTTP(S) without credentials, query or fragment"
        );
        let timeout_ms = file.timeout_ms;
        ensure!(
            (1..=MAX_TIMEOUT_MS).contains(&timeout_ms),
            "timeout_ms for {name} must be 1–{MAX_TIMEOUT_MS}"
        );
        Ok(Self {
            base_url,
            timeout: Duration::from_millis(timeout_ms),
        })
    }
}
