use super::{Action, Driver, process::invoke};
use crate::config::Environment;
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::process::Command;
use uuid::Uuid;

pub(super) fn browser(env: &Environment, driver: &Driver) -> Result<()> {
    let session = format!("e2e-{}", Uuid::new_v4().simple());
    let call = |args: &[&str], input: Option<&str>| -> Result<Value> {
        let mut cmd = Command::new("agent-browser");
        cmd.env(
            "AGENT_BROWSER_DEFAULT_TIMEOUT",
            env.timeout.as_millis().to_string(),
        )
        .args(["--session", &session, "--json"])
        .args(args);
        let response = invoke(cmd, input)?;
        ensure!(response["success"] == true, "agent-browser command failed");
        Ok(response["data"].clone())
    };
    let result = (|| -> Result<()> {
        match driver {
            Driver::Browser { path, actions } => {
                let url = env.base_url.join(path)?;
                ensure!(
                    url.origin() == env.base_url.origin(),
                    "browser start URL must use configured origin"
                );
                call(&["open", url.as_str()], None).context("open browser page")?;
                for (i, action) in actions.iter().enumerate() {
                    let step = (|| -> Result<()> {
                        match action {
                            Action::Click { selector } => {
                                call(&["click", selector], None)?;
                            }
                            Action::Fill { selector, value } => {
                                call(&["fill", selector, value], None)?;
                            }
                            Action::ExpectText { selector, text } => {
                                call(&["wait", selector], None)?;
                                let data = call(&["get", "text", selector], None)?;
                                ensure!(
                                    data["text"].as_str().is_some_and(|v| v.contains(text)),
                                    "text assertion failed"
                                );
                            }
                        }
                        Ok(())
                    })();
                    step.with_context(|| format!("browser action {}", i + 1))?;
                }
            }
            Driver::Webrtc {} => {
                call(&["open", "about:blank"], None)?;
                let data = call(&["eval", "--stdin"], Some(include_str!("webrtc.js")))?;
                ensure!(
                    data["result"] == "delivered",
                    "WebRTC message was not delivered"
                );
            }
            Driver::Grpc { .. } => unreachable!(),
        }
        Ok(())
    })();
    let closed = call(&["close"], None);
    result.and(closed.map(|_| ()))
}
