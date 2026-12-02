mod browser;
mod grpc;
mod process;
use crate::{
    config::Environment,
    json_path,
    result::{Outcome, ScenarioResult, StepResult},
};
use anyhow::{Result, ensure};
use grpc::grpc;
use serde::Deserialize;
use serde_json::Value;
use std::{collections::BTreeMap, time::Instant};

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Driver {
    Browser {
        path: String,
        actions: Vec<Action>,
    },
    Webrtc {},
    Grpc {
        method: String,
        #[serde(default)]
        request: Value,
        expect: BTreeMap<String, Value>,
    },
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Click { selector: String },
    Fill { selector: String, value: String },
    ExpectText { selector: String, text: String },
}

impl Driver {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Browser { .. } => "browser",
            Self::Webrtc {} => "webrtc",
            Self::Grpc { .. } => "grpc",
        }
    }

    pub fn validate(&self) -> Result<()> {
        match self {
            Self::Browser { path, actions } => {
                ensure!(
                    path.starts_with('/') && !path.starts_with("//") && !path.contains('\\'),
                    "browser path must be origin-relative"
                );
                ensure!(!actions.is_empty(), "a browser scenario needs actions");
                for action in actions {
                    let selector = match action {
                        Action::Click { selector }
                        | Action::Fill { selector, .. }
                        | Action::ExpectText { selector, .. } => selector,
                    };
                    ensure!(
                        !selector.trim().is_empty() && !selector.starts_with('-'),
                        "invalid browser selector"
                    );
                }
            }
            Self::Grpc {
                method,
                request,
                expect,
            } => {
                ensure!(
                    method.split('/').count() == 2
                        && method.split('/').all(|s| !s.is_empty()
                            && s.bytes()
                                .all(|c| c.is_ascii_alphanumeric() || b"_.".contains(&c))),
                    "expected package.Service/Method"
                );
                ensure!(
                    request.is_null() || request.is_object(),
                    "gRPC request must be an object"
                );
                ensure!(!expect.is_empty(), "gRPC needs response assertions");
                for path in expect.keys() {
                    json_path::validate(path)?;
                }
            }
            Self::Webrtc {} => {}
        }
        Ok(())
    }

    pub fn execute(&self, suite: &str, name: &str, env: &Environment) -> ScenarioResult {
        let start = Instant::now();
        let result = match self {
            Self::Grpc {
                method,
                request,
                expect,
            } => grpc(env, method, request, expect),
            Self::Browser { path, actions } => browser::frontend(env, path, actions),
            Self::Webrtc {} => browser::webrtc(env),
        };
        let elapsed = start.elapsed().as_millis() as u64;
        let outcome = if result.is_ok() {
            Outcome::Passed
        } else {
            Outcome::Failed
        };
        ScenarioResult {
            id: None,
            suite: suite.into(),
            name: name.into(),
            outcome,
            duration_ms: elapsed,
            steps: vec![StepResult {
                name: name.into(),
                method: self.kind().into(),
                cleanup: false,
                outcome,
                duration_ms: elapsed,
                expected_status: None,
                status: None,
                messages: result.err().map(|e| format!("{e:#}")).into_iter().collect(),
            }],
        }
    }
}
