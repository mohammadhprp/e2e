//! Write report files and load locally recorded history.

use crate::result::Run;
use anyhow::{Context, Result};
use std::{
    ffi::OsStr,
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

pub(crate) struct Paths {
    pub(crate) log: PathBuf,
    pub(crate) html: PathBuf,
}

pub(crate) fn save(
    run: &Run,
    state_dir: &Path,
    html_path: Option<&Path>,
    html: &str,
) -> Result<Paths> {
    let environment_dir = state_dir.join("runs").join(&run.environment);
    fs::create_dir_all(&environment_dir)
        .with_context(|| format!("create {}", environment_dir.display()))?;
    let timestamp = run.started_at.format("%Y-%m-%dT%H-%M-%S%.3fZ");
    let suffix: String = run.id.chars().take(6).collect();
    let directory = environment_dir.join(format!("{timestamp}-{suffix}"));
    // Never overwrite a run, even if two IDs share the displayed prefix.
    fs::create_dir(&directory).with_context(|| format!("create {}", directory.display()))?;
    let paths = Paths {
        log: directory.join("run.json"),
        html: directory.join("report.html"),
    };
    write(&paths.log, &serde_json::to_vec_pretty(run)?)?;
    write(&paths.html, html.as_bytes())?;
    if let Some(path) = html_path.filter(|path| *path != paths.html) {
        write(path, html.as_bytes())?;
    }
    Ok(paths)
}

fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
        fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
    }
    fs::write(path, bytes).with_context(|| format!("write {}", path.display()))
}

#[derive(Default)]
pub(crate) struct History {
    pub(crate) runs: Vec<Run>,
    pub(crate) warnings: Vec<String>,
}

pub(crate) fn history(state_dir: &Path) -> Result<History> {
    let directory = state_dir.join("runs");
    let entries = match fs::read_dir(&directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(History::default()),
        Err(error) => return Err(error).with_context(|| format!("read {}", directory.display())),
    };
    let mut history = History::default();
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        let kind = entry.file_type()?;
        if kind.is_dir() {
            read_environment(&path, &mut history)?;
        } else if kind.is_file() && path.extension() == Some(OsStr::new("json")) {
            // Earlier versions stored all run logs directly in the runs directory.
            history.read_log(&path);
        }
    }
    history.runs.sort_unstable_by(|a, b| {
        b.started_at
            .cmp(&a.started_at)
            .then_with(|| a.id.cmp(&b.id))
    });
    Ok(history)
}

fn read_environment(path: &Path, history: &mut History) -> Result<()> {
    for entry in fs::read_dir(path).with_context(|| format!("read {}", path.display()))? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let log = entry.path().join("run.json");
        match fs::symlink_metadata(&log) {
            Ok(metadata) if metadata.is_file() => history.read_log(&log),
            Ok(_) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => history.warn(&log, &error),
        }
    }
    Ok(())
}

impl History {
    fn read_log(&mut self, path: &Path) {
        match read_run(path) {
            Ok(run) => self.runs.push(run),
            Err(error) => self.warn(path, &error),
        }
    }

    fn warn(&mut self, path: &Path, error: &impl std::fmt::Display) {
        self.warnings
            .push(format!("skipping {}: {error}", path.display()));
    }
}

fn read_run(path: &Path) -> Result<Run> {
    Ok(serde_json::from_reader(fs::File::open(path)?)?)
}
