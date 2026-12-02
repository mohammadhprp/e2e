//! Suite input models, file discovery, and validation.

use crate::{
    json_path,
    template::{identifier, interpolate, map_json},
    yaml,
};
use anyhow::{Context, Result, bail, ensure};
use reqwest::{
    Method,
    header::{HOST, HeaderName},
};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Suite {
    #[serde(skip)]
    pub path: PathBuf,
    pub version: u32,
    pub name: String,
    pub scenarios: Vec<Scenario>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    pub name: String,
    #[serde(default)]
    pub steps: Vec<Step>,
    pub driver: Option<crate::drivers::Driver>,
    #[serde(default)]
    pub cleanup: Vec<Step>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub name: String,
    pub request: Request,
    pub expect: Expect,
    #[serde(default)]
    pub capture: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub method: String,
    pub url: String,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    #[serde(default, deserialize_with = "present_json")]
    pub json: Option<Value>,
}

fn present_json<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Value>, D::Error> {
    Value::deserialize(deserializer).map(Some)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expect {
    pub status: u16,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    #[serde(default)]
    pub json: BTreeMap<String, Value>,
}

pub(crate) fn load_suites(path: &Path) -> Result<Vec<Suite>> {
    fn discover(path: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
        for entry in fs::read_dir(path).with_context(|| format!("list {}", path.display()))? {
            let entry = entry?;
            let kind = entry.file_type()?;
            let path = entry.path();
            if kind.is_dir() {
                discover(&path, files)?;
            } else if kind.is_file()
                && matches!(
                    path.extension().and_then(|x| x.to_str()),
                    Some("yaml" | "yml")
                )
            {
                files.push(path);
            }
        }
        Ok(())
    }
    let mut files = Vec::new();
    if path.is_dir() {
        discover(path, &mut files)?;
        files.sort();
    } else {
        files.push(path.to_owned());
    }
    ensure!(!files.is_empty(), "no YAML suites found");
    files
        .into_iter()
        .map(|path| {
            let mut suite: Suite = yaml::read(&path)?;
            suite.path = path.clone();
            suite
                .validate()
                .with_context(|| format!("validate {}", path.display()))?;
            Ok(suite)
        })
        .collect()
}

impl Suite {
    fn validate(&self) -> Result<()> {
        ensure!(self.version == 1, "unsupported suite version (expected 1)");
        ensure!(
            !self.name.trim().is_empty() && !self.scenarios.is_empty(),
            "suite needs a name and scenarios"
        );
        let mut names = HashSet::new();
        for scenario in &self.scenarios {
            ensure!(
                !scenario.name.trim().is_empty() && names.insert(&scenario.name),
                "scenario names must be nonempty and unique within a suite"
            );
            if let Some(driver) = &scenario.driver {
                ensure!(
                    scenario.steps.is_empty() && scenario.cleanup.is_empty(),
                    "driver scenarios cannot contain HTTP steps or cleanup"
                );
                driver
                    .validate()
                    .with_context(|| format!("scenario {}", scenario.name))?;
                continue;
            }
            ensure!(
                !scenario.steps.is_empty(),
                "scenario {} has no steps",
                scenario.name
            );
            let mut vars = HashSet::new();
            for (cleanup, step) in scenario
                .steps
                .iter()
                .map(|s| (false, s))
                .chain(scenario.cleanup.iter().map(|s| (true, s)))
            {
                step.validate(&vars)
                    .with_context(|| format!("scenario {}, step {}", scenario.name, step.name))?;
                ensure!(
                    !cleanup || step.capture.is_empty(),
                    "cleanup steps cannot capture values"
                );
                for key in step.capture.keys() {
                    ensure!(
                        identifier(key) && vars.insert(key.as_str()),
                        "invalid or duplicate capture name {key}"
                    );
                }
            }
        }
        Ok(())
    }
}

impl Step {
    pub(crate) fn header_templates(&self) -> impl Iterator<Item = &str> {
        self.request
            .headers
            .values()
            .chain(self.expect.headers.values())
            .map(String::as_str)
    }

    pub(crate) fn json_templates(&self) -> impl Iterator<Item = &Value> {
        self.request.json.iter().chain(self.expect.json.values())
    }

    fn validate(&self, vars: &HashSet<&str>) -> Result<()> {
        ensure!(!self.name.trim().is_empty(), "step name is required");
        Method::from_bytes(self.request.method.as_bytes()).context("invalid HTTP method")?;
        ensure!(
            (100..=599).contains(&self.expect.status),
            "invalid expected HTTP status"
        );
        let mut headers = HashSet::new();
        for name in self.request.headers.keys() {
            let header = HeaderName::from_bytes(name.as_bytes()).context("invalid header name")?;
            ensure!(
                header != HOST,
                "request cannot override the configured host"
            );
            ensure!(headers.insert(header), "duplicate request header {name}");
        }
        for name in self.expect.headers.keys() {
            HeaderName::from_bytes(name.as_bytes()).context("invalid expected header name")?;
        }
        for path in self.capture.values().chain(self.expect.json.keys()) {
            json_path::validate(path).with_context(|| format!("invalid JSON path {path}"))?;
        }
        let check = |text: &str| {
            interpolate(text, |key| {
                if key == "base_url" || key.strip_prefix("env.").is_some_and(identifier) {
                    return Ok("placeholder".into());
                }
                if let Some(name) = key.strip_prefix("vars.") {
                    ensure!(
                        vars.contains(name),
                        "capture {name} must be defined by an earlier step"
                    );
                    return Ok("placeholder".into());
                }
                bail!("unknown template expression ${{{key}}}");
            })
        };
        let url = &self.request.url;
        ensure!(
            url == "${base_url}"
                || url.starts_with("${base_url}/")
                || url.starts_with("${base_url}?"),
            "request URL must start with ${{base_url}}"
        );
        let preview = check(url)?;
        ensure!(
            !preview.contains('#') && !preview.contains('\\'),
            "request URL cannot contain fragments or backslashes"
        );
        for text in self.header_templates() {
            check(text)?;
        }
        for value in self.json_templates() {
            map_json(value, &mut |text| Ok(Value::String(check(text)?)))?;
        }
        Ok(())
    }
}
