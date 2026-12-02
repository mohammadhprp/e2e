use super::process::invoke;
use crate::{config::Environment, json_path};
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::{collections::BTreeMap, process::Command};

pub(super) fn grpc(
    env: &Environment,
    method: &str,
    request: &Value,
    expect: &BTreeMap<String, Value>,
) -> Result<()> {
    let mut cmd = Command::new("grpcurl");
    if env.base_url.scheme() == "http" {
        cmd.arg("-plaintext");
    }
    let host = env.base_url.host().context("missing host")?.to_string();
    let port = env
        .base_url
        .port_or_known_default()
        .context("missing port")?;
    let target = format!("{host}:{port}");
    cmd.args([
        "-max-time",
        &env.timeout.as_secs_f64().to_string(),
        "-d",
        "@",
        &target,
        method,
    ]);
    let response = invoke(
        cmd,
        Some(&if request.is_null() {
            "{}".into()
        } else {
            request.to_string()
        }),
    )?;
    for (path, expected) in expect {
        ensure!(
            json_path::select(&response, path) == Some(expected),
            "gRPC response differs at {path}"
        );
    }
    Ok(())
}
