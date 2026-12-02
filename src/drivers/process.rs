use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::{
    io::Write,
    process::{Command, Stdio},
};

pub(super) fn invoke(mut cmd: Command, input: Option<&str>) -> Result<Value> {
    let program = cmd.get_program().to_string_lossy().into_owned();
    let mut child = cmd
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .with_context(|| format!("launch {program} (check PATH)"))?;
    if let Some(input) = input {
        let write = child
            .stdin
            .take()
            .context("open driver stdin")?
            .write_all(input.as_bytes());
        if let Err(e) = write {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e.into());
        }
    }
    let out = child.wait_with_output()?;
    ensure!(out.status.success(), "{program} exited with {}", out.status);
    serde_json::from_slice(&out.stdout).context("driver returned invalid JSON")
}
