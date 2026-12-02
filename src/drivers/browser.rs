use super::{Action, process::invoke};
use crate::config::Environment;
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::{process::Command, time::Duration};
use uuid::Uuid;

struct Session {
    name: String,
    timeout: Duration,
}

impl Session {
    fn call(&self, args: &[&str], input: Option<&str>) -> Result<Value> {
        let mut command = Command::new("agent-browser");
        command
            .env(
                "AGENT_BROWSER_DEFAULT_TIMEOUT",
                self.timeout.as_millis().to_string(),
            )
            .args(["--session", &self.name, "--json"])
            .args(args);
        let response = invoke(command, input)?;
        ensure!(response["success"] == true, "agent-browser command failed");
        Ok(response["data"].clone())
    }

    fn perform(&self, action: &Action) -> Result<()> {
        match action {
            Action::Click { selector } => {
                self.call(&["click", "--", selector], None)?;
            }
            Action::Fill { selector, value } => {
                self.call(&["fill", "--", selector, value], None)?;
            }
            Action::ExpectText { selector, text } => {
                self.call(&["wait", selector], None)?;
                let data = self.call(&["get", "text", selector], None)?;
                ensure!(
                    data["text"]
                        .as_str()
                        .is_some_and(|actual| actual.contains(text)),
                    "text assertion failed"
                );
            }
        }
        Ok(())
    }
}

fn with_session(timeout: Duration, execute: impl FnOnce(&Session) -> Result<()>) -> Result<()> {
    let session = Session {
        name: format!("e2e-{}", Uuid::new_v4().simple()),
        timeout,
    };
    let result = execute(&session);
    let cleanup = session.call(&["close"], None);
    result.and(cleanup.map(|_| ()))
}

pub(super) fn frontend(env: &Environment, path: &str, actions: &[Action]) -> Result<()> {
    let url = env.base_url.join(path)?;
    ensure!(
        url.origin() == env.base_url.origin(),
        "browser start URL must use configured origin"
    );
    with_session(env.timeout, |session| {
        session
            .call(&["open", url.as_str()], None)
            .context("open browser page")?;
        for (index, action) in actions.iter().enumerate() {
            session
                .perform(action)
                .with_context(|| format!("browser action {}", index + 1))?;
        }
        Ok(())
    })
}

pub(super) fn webrtc(env: &Environment) -> Result<()> {
    with_session(env.timeout, |session| {
        session.call(&["open", "about:blank"], None)?;
        let data = session.call(&["eval", "--stdin"], Some(include_str!("webrtc.js")))?;
        ensure!(
            data["result"] == "delivered",
            "WebRTC message was not delivered"
        );
        Ok(())
    })
}
