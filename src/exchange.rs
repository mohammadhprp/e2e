//! Prepare a single HTTP exchange and evaluate its assertions and captures.

use crate::{
    config::Environment,
    json_path,
    spec::{Expect, Request, Step},
    template::{Captures, Scope},
};
use anyhow::{Context, Result, anyhow, ensure};
use reqwest::{
    Method, Url,
    blocking::{Client, RequestBuilder, Response},
    header::{HeaderMap, HeaderName, HeaderValue},
    redirect::Policy,
};
use serde_json::Value;
use std::io::{ErrorKind, Read};

/// Only JSON assertions and captures require reading the response body.
const MAX_JSON_BYTES: u64 = 1024 * 1024;

pub(crate) struct Api {
    client: Client,
    base: Url,
}

#[derive(Default)]
pub(crate) struct Observation {
    pub(crate) status: Option<u16>,
    pub(crate) messages: Vec<String>,
}

impl Api {
    pub(crate) fn new(environment: &Environment) -> Result<Self> {
        let client = Client::builder()
            .timeout(environment.timeout)
            .redirect(Policy::none())
            .build()
            .context("build HTTP client")?;
        Ok(Self {
            client,
            base: environment.base_url.clone(),
        })
    }

    pub(crate) fn execute(&self, step: &Step, captures: &mut Captures) -> Observation {
        let mut observed = Observation::default();
        if let Err(error) = self.observe(step, captures, &mut observed) {
            observed.messages.push(error.to_string());
        }
        observed
    }

    fn observe(
        &self,
        step: &Step,
        captures: &mut Captures,
        observed: &mut Observation,
    ) -> Result<()> {
        let scope = Scope {
            base: &self.base,
            captures,
        };
        // Resolve expectations before sending a potentially state-changing request.
        let expected = Expectations::render(&step.expect, &scope)?;
        let response = self
            .prepare(&step.request, &scope)?
            .send()
            .map_err(|error| {
                // reqwest's error text can include the expanded URL.
                anyhow!(if error.is_timeout() {
                    "HTTP request timed out"
                } else if error.is_connect() {
                    "Could not connect to the API"
                } else {
                    "HTTP request failed"
                })
            })?;
        let status = response.status().as_u16();
        observed.status = Some(status);
        expected.check_metadata(status, response.headers(), &mut observed.messages);
        if expected.json.is_empty() && step.capture.is_empty() {
            return Ok(());
        }
        let json = read_json(response)?;
        expected.check_json(&json, &mut observed.messages);
        // Keep successful captures even when assertions fail, so cleanup can run.
        for (name, path) in &step.capture {
            if let Some(value) = json_path::select(&json, path) {
                captures.insert(name.clone(), value.clone());
            } else {
                observed
                    .messages
                    .push(format!("Capture {name}: JSON path {path} was missing"));
            }
        }
        Ok(())
    }

    fn prepare(&self, spec: &Request, scope: &Scope<'_>) -> Result<RequestBuilder> {
        let method = Method::from_bytes(spec.method.as_bytes())?;
        let url = scope.url(&spec.url)?;
        let mut headers = HeaderMap::new();
        for (name, template) in &spec.headers {
            let mut value = HeaderValue::from_str(&scope.text(template)?)
                .with_context(|| format!("Invalid request header value for {name}"))?;
            value.set_sensitive(true);
            headers.insert(HeaderName::from_bytes(name.as_bytes())?, value);
        }
        let request = self.client.request(method, url).headers(headers);
        match &spec.json {
            Some(json) => Ok(request.json(&scope.json(json)?)),
            None => Ok(request),
        }
    }
}

struct Expectations<'a> {
    status: u16,
    headers: Vec<(&'a str, String)>,
    json: Vec<(&'a str, Value)>,
}

impl<'a> Expectations<'a> {
    fn render(spec: &'a Expect, scope: &Scope<'_>) -> Result<Self> {
        let headers = spec
            .headers
            .iter()
            .map(|(name, value)| Ok((name.as_str(), scope.text(value)?)))
            .collect::<Result<_>>()?;
        let json = spec
            .json
            .iter()
            .map(|(path, value)| Ok((path.as_str(), scope.json(value)?)))
            .collect::<Result<_>>()?;
        Ok(Self {
            status: spec.status,
            headers,
            json,
        })
    }

    fn check_metadata(&self, status: u16, headers: &HeaderMap, messages: &mut Vec<String>) {
        if status != self.status {
            messages.push(format!("Expected HTTP {}, got {status}", self.status));
        }
        for (name, expected) in &self.headers {
            if !headers
                .get_all(*name)
                .iter()
                .any(|value| value.as_bytes() == expected.as_bytes())
            {
                messages.push(format!(
                    "Header {name} was missing or did not match (values omitted)"
                ));
            }
        }
    }

    fn check_json(&self, json: &Value, messages: &mut Vec<String>) {
        for (path, expected) in &self.json {
            match json_path::select(json, path) {
                None => messages.push(format!("JSON path {path} was missing")),
                Some(actual) if actual != expected => {
                    messages.push(format!(
                        "JSON value at {path} did not match (values omitted)"
                    ));
                }
                _ => {}
            }
        }
    }
}

fn read_json(response: Response) -> Result<Value> {
    let mut body = Vec::new();
    response
        .take(MAX_JSON_BYTES + 1)
        .read_to_end(&mut body)
        .map_err(|error| {
            anyhow!(if error.kind() == ErrorKind::TimedOut {
                "Reading HTTP response timed out"
            } else {
                "Could not read HTTP response body"
            })
        })?;
    ensure!(
        body.len() as u64 <= MAX_JSON_BYTES,
        "JSON response exceeds the 1 MiB limit"
    );
    serde_json::from_slice(&body).map_err(|_| anyhow!("Response body is not valid JSON"))
}
