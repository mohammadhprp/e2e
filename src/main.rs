mod artifacts;
mod cli;
mod config;
mod drivers;
mod exchange;
mod json_path;
mod mcp;
mod project;
mod report;
mod result;
mod runner;
mod spec;
mod template;
mod yaml;

fn main() -> std::process::ExitCode {
    cli::run()
}
