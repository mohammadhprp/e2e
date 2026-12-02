use crate::{artifacts, project, result::Run};
use anyhow::Result;
use clap::{Parser, Subcommand};
use std::{path::PathBuf, process::ExitCode};

#[derive(Parser)]
#[command(version, about = "Run HTTP, browser, WebRTC and gRPC scenarios")]
struct Cli {
    /// Directory for saved run logs and default HTML reports
    #[arg(long, global = true, default_value = ".e2e")]
    state_dir: PathBuf,
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Initialize a new test project
    Init,
    /// List scenarios with IDs and drivers
    List {
        #[arg(default_value = "suites")]
        path: PathBuf,
    },
    /// Inspect a saved run
    Show {
        id: String,
        #[arg(long)]
        failed: bool,
    },
    /// Serve MCP tools on stdin/stdout for a fixed suite and environment
    Mcp {
        #[arg(default_value = "suites")]
        path: PathBuf,
        #[arg(long)]
        config: Option<PathBuf>,
        #[arg(long, default_value = "local")]
        env: String,
    },
    /// Check a suite file or directory without making requests
    Validate {
        #[arg(default_value = "suites")]
        path: PathBuf,
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// Run a suite file or directory
    Run {
        #[arg(default_value = "suites")]
        path: PathBuf,
        #[arg(long)]
        config: Option<PathBuf>,
        #[arg(long, default_value = "local")]
        env: String,
        /// Also write a copy of the HTML report to this path
        #[arg(long)]
        report: Option<PathBuf>,
        /// Run scenarios with this exact name
        #[arg(long)]
        scenario: Option<String>,
    },
    /// List saved runs, newest first
    History {
        #[arg(long, default_value_t = 10)]
        limit: usize,
    },
}

fn execute(cli: Cli) -> Result<ExitCode> {
    match cli.command {
        Command::Init => {
            use std::{fs, io::Write};
            let path = std::path::Path::new("e2e.yaml");
            anyhow::ensure!(
                !std::path::Path::new("flow.yaml").exists(),
                "existing Flow project"
            );
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(path)?;
            file.write_all(include_bytes!("../examples/http/e2e.yaml"))?;
            fs::create_dir_all("suites")?;
            fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open("suites/health.yaml")?
                .write_all(include_bytes!("../examples/http/suites/health.yaml"))?;
            println!("{}", serde_json::json!({"created":"e2e.yaml"}));
        }
        Command::List { path } => {
            let data = project::list(&path)?;
            if cli.json {
                println!("{data}");
            } else if let Some(items) = data["scenarios"].as_array() {
                for item in items {
                    println!(
                        "{}  {}",
                        item["driver"].as_str().unwrap_or_default(),
                        item["id"].as_str().unwrap_or_default()
                    );
                }
            }
        }
        Command::Show { id, failed } => {
            let run = project::show(&cli.state_dir, &id, failed)?;
            if cli.json {
                println!("{}", serde_json::to_string(&run)?);
            } else {
                print_run(&run);
            }
        }
        Command::Mcp { path, config, env } => {
            crate::mcp::serve(path, project::manifest(config)?, env, cli.state_dir)?;
        }
        Command::Validate { path, config } => {
            let data = project::validate(&path, config.as_deref())?;
            if cli.json {
                println!("{data}");
            } else {
                println!("Validated {} suite(s)", data["suites"]);
            }
        }
        Command::Run {
            path,
            config,
            env,
            report: html,
            scenario,
        } => {
            let (run, paths) = project::run(
                &path,
                &project::manifest(config)?,
                &env,
                scenario.as_deref(),
                &cli.state_dir,
                html.as_deref(),
            )?;
            if cli.json {
                println!("{}", serde_json::to_string(&run)?);
            } else {
                print_run(&run);
                println!(
                    "Report: {}\nLog:    {}",
                    paths.html.display(),
                    paths.log.display()
                );
                if let Some(path) = html.as_ref().filter(|path| **path != paths.html) {
                    println!("Copy:   {}", path.display());
                }
            }
            if run.counts().1 != 0 {
                return Ok(ExitCode::from(1));
            }
        }
        Command::History { limit } => {
            let mut h = artifacts::history(&cli.state_dir)?;
            if cli.json {
                h.runs.truncate(limit);
                println!(
                    "{}",
                    serde_json::json!({"runs":h.runs,"warnings":h.warnings})
                );
            } else {
                print_history(h, limit);
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

pub(crate) fn run() -> ExitCode {
    let cli = Cli::parse();
    let json = cli.json;
    match execute(cli) {
        Ok(code) => code,
        Err(error) => {
            if json {
                println!(
                    "{}",
                    serde_json::json!({"error":{"code":"command_failed","message":format!("{error:#}")}})
                );
            } else {
                eprintln!("error: {error:#}");
            }
            ExitCode::from(2)
        }
    }
}

fn print_run(run: &Run) {
    for scenario in &run.scenarios {
        println!(
            "[{}] {} / {} ({} ms)",
            scenario.outcome.label(),
            scenario.suite,
            scenario.name,
            scenario.duration_ms
        );
        for step in &scenario.steps {
            let phase = if step.cleanup { "cleanup: " } else { "" };
            println!(
                "  {:7} {phase}{} ({} ms)",
                step.outcome.label(),
                step.name,
                step.duration_ms
            );
            for message in &step.messages {
                println!("          {message}");
            }
        }
    }
    let (passed, failed) = run.counts();
    println!("{passed} passed, {failed} failed in {} ms", run.duration_ms);
}

fn print_history(history: artifacts::History, limit: usize) {
    for warning in history.warnings {
        eprintln!("warning: {warning}");
    }
    if history.runs.is_empty() {
        println!("No saved runs");
    }
    for run in history.runs.iter().take(limit) {
        let (passed, failed) = run.counts();
        println!(
            "{}  {}  {}  {passed} passed / {failed} failed  {} ms",
            run.started_at.to_rfc3339(),
            run.id,
            run.environment,
            run.duration_ms
        );
    }
}
