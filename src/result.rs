//! Persisted run data shared by the executor and report renderers.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Outcome {
    Passed,
    Failed,
    Skipped,
}

impl Outcome {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Passed => "passed",
            Self::Failed => "failed",
            Self::Skipped => "skipped",
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct Run {
    pub(crate) version: u32,
    pub(crate) id: String,
    pub(crate) started_at: DateTime<Utc>,
    pub(crate) environment: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) config_file: Option<String>,
    pub(crate) duration_ms: u64,
    pub(crate) scenarios: Vec<ScenarioResult>,
}

impl Run {
    pub(crate) fn counts(&self) -> (usize, usize) {
        let passed = self
            .scenarios
            .iter()
            .filter(|s| s.outcome == Outcome::Passed)
            .count();
        (passed, self.scenarios.len() - passed)
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct ScenarioResult {
    #[serde(default)]
    pub(crate) id: Option<String>,
    pub(crate) suite: String,
    pub(crate) name: String,
    pub(crate) outcome: Outcome,
    pub(crate) duration_ms: u64,
    pub(crate) steps: Vec<StepResult>,
}

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct StepResult {
    pub(crate) name: String,
    pub(crate) method: String,
    pub(crate) cleanup: bool,
    pub(crate) outcome: Outcome,
    pub(crate) duration_ms: u64,
    pub(crate) expected_status: Option<u16>,
    pub(crate) status: Option<u16>,
    pub(crate) messages: Vec<String>,
}
