use crate::{
    artifacts,
    config::Config,
    report,
    result::{Outcome, Run},
    runner, spec,
};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// Create both starter files without replacing existing user data.
pub fn init() -> Result<()> {
    use std::{fs, io::Write};
    ensure!(!Path::new("flow.yaml").exists(), "existing Flow project");
    let suite = Path::new("suites/health.yaml");
    let manifest = Path::new("e2e.yaml");
    ensure!(
        !manifest.exists() && !suite.exists(),
        "starter files already exist"
    );
    fs::create_dir_all("suites")?;
    let open = |path: &Path| {
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
    };
    let mut config = open(manifest)?;
    let result = (|| -> Result<()> {
        config.write_all(include_bytes!("../examples/http/e2e.yaml"))?;
        let mut sample = open(suite)?;
        if let Err(error) = sample.write_all(include_bytes!("../examples/http/suites/health.yaml"))
        {
            fs::remove_file(suite)?;
            return Err(error.into());
        }
        Ok(())
    })();
    if result.is_err() {
        fs::remove_file(manifest)?;
    }
    result
}

pub fn manifest(explicit: Option<PathBuf>) -> Result<PathBuf> {
    if let Some(path) = explicit {
        return Ok(path);
    }
    let legacy = Path::new("flow.yaml").is_file();
    let current = Path::new("e2e.yaml").is_file();
    ensure!(
        !(legacy && current),
        "both manifests exist; select one with --config"
    );
    Ok(if legacy { "flow.yaml" } else { "e2e.yaml" }.into())
}

pub fn list(path: &Path) -> Result<Value> {
    let mut items = Vec::new();
    for suite in spec::load_suites(path)? {
        for s in &suite.scenarios {
            items.push(json!({"id":runner::scenario_id(&suite,s),"suite":suite.name,"name":s.name,"file":suite.path,"driver":s.driver.as_ref().map_or("http",|d| d.kind())}));
        }
    }
    Ok(json!({"version":1,"scenarios":items}))
}

pub fn validate(path: &Path, config: Option<&Path>) -> Result<Value> {
    let suites = spec::load_suites(path)?;
    if let Some(file) = config {
        Config::load(file)?;
    }
    Ok(json!({"version":1,"suites":suites.len(),"valid":true}))
}

pub fn run(
    path: &Path,
    config: &Path,
    env: &str,
    scenario: Option<&str>,
    state: &Path,
    html: Option<&Path>,
) -> Result<(Run, artifacts::Paths)> {
    let suites = spec::load_suites(path)?;
    let cfg = Config::load(config)?;
    if let Some(query) = scenario {
        let matches = suites
            .iter()
            .flat_map(|s| s.scenarios.iter().map(move |c| (s, c)))
            .filter(|(s, c)| c.name == query || runner::scenario_id(s, c) == query)
            .count();
        ensure!(
            matches == 1,
            "expected one matching scenario; found {matches}. Use an ID from list"
        );
    }
    let mut run = runner::run(&suites, scenario, env.into(), cfg.environment(env)?)?;
    run.config_file = config.file_name().map(|s| s.to_string_lossy().into_owned());
    let paths = artifacts::save(&run, state, html, &report::render_html(&run))?;
    Ok((run, paths))
}

pub fn show(state: &Path, id: &str, failed: bool) -> Result<Run> {
    let mut run = artifacts::history(state)?
        .runs
        .into_iter()
        .find(|r| r.id == id)
        .context("unknown run ID")?;
    if failed {
        run.scenarios.retain(|s| s.outcome == Outcome::Failed);
    }
    Ok(run)
}
