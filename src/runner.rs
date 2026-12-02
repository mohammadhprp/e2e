//! Schedule scenarios and control normal-step and cleanup ordering.

use crate::{
    config::Environment,
    exchange::Api,
    result::{Outcome, Run, ScenarioResult, StepResult},
    spec::{Scenario, Step, Suite},
    template::{Captures, missing_capture},
};
use anyhow::{Result, ensure};
use chrono::Utc;
use std::time::Instant;
use uuid::Uuid;

pub(crate) fn run(
    suites: &[Suite],
    filter: Option<&str>,
    environment_name: String,
    environment: &Environment,
) -> Result<Run> {
    let api = Api::new(environment)?;
    let started_at = Utc::now();
    let start = Instant::now();
    let api = &api;
    let scenarios: Vec<_> = suites
        .iter()
        .flat_map(|suite| {
            suite
                .scenarios
                .iter()
                .filter(move |scenario| {
                    filter.is_none_or(|name| {
                        name == scenario.name || name == scenario_id(suite, scenario)
                    })
                })
                .map(move |scenario| {
                    let mut result = match &scenario.driver {
                        Some(driver) => driver.execute(&suite.name, &scenario.name, environment),
                        None => run_scenario(&suite.name, scenario, api),
                    };
                    result.id = Some(scenario_id(suite, scenario));
                    result
                })
        })
        .collect();
    ensure!(!scenarios.is_empty(), "no scenarios match --scenario");
    Ok(Run {
        version: 1,
        id: Uuid::new_v4().to_string(),
        started_at,
        environment: environment_name,
        config_file: None,
        duration_ms: elapsed(start),
        scenarios,
    })
}

#[derive(Clone, Copy)]
enum Phase {
    Test,
    Cleanup,
}

fn run_scenario(suite_name: &str, scenario: &Scenario, api: &Api) -> ScenarioResult {
    let start = Instant::now();
    let mut captures = Captures::new();
    let mut failed = false;
    let mut steps = Vec::with_capacity(scenario.steps.len() + scenario.cleanup.len());
    let phases = [
        (Phase::Test, &scenario.steps),
        (Phase::Cleanup, &scenario.cleanup),
    ];
    for (phase, group) in phases {
        for step in group {
            let skip_reason = match phase {
                Phase::Test if failed => Some("An earlier step failed".to_owned()),
                Phase::Test => None,
                Phase::Cleanup => missing_capture(
                    std::iter::once(step.request.url.as_str()).chain(step.header_templates()),
                    step.json_templates(),
                    &captures,
                )
                .map(|name| format!("Capture {name} is unavailable")),
            };
            let result = run_step(step, phase, api, &mut captures, skip_reason);
            failed |= result.outcome == Outcome::Failed;
            steps.push(result);
        }
    }
    ScenarioResult {
        id: None,
        suite: suite_name.to_owned(),
        name: scenario.name.clone(),
        duration_ms: elapsed(start),
        outcome: if failed {
            Outcome::Failed
        } else {
            Outcome::Passed
        },
        steps,
    }
}

fn run_step(
    step: &Step,
    phase: Phase,
    api: &Api,
    captures: &mut Captures,
    skip_reason: Option<String>,
) -> StepResult {
    let start = Instant::now();
    let (outcome, status, messages) = if let Some(reason) = skip_reason {
        (Outcome::Skipped, None, vec![reason])
    } else {
        let observation = api.execute(step, captures);
        let outcome = if observation.messages.is_empty() {
            Outcome::Passed
        } else {
            Outcome::Failed
        };
        (outcome, observation.status, observation.messages)
    };
    StepResult {
        name: step.name.clone(),
        method: step.request.method.clone(),
        cleanup: matches!(phase, Phase::Cleanup),
        outcome,
        duration_ms: elapsed(start),
        expected_status: Some(step.expect.status),
        status,
        messages,
    }
}

fn elapsed(start: Instant) -> u64 {
    start.elapsed().as_millis().try_into().unwrap_or(u64::MAX)
}

pub(crate) fn scenario_id(suite: &Suite, scenario: &Scenario) -> String {
    format!("{}#{}", suite.path.display(), scenario.name)
}
