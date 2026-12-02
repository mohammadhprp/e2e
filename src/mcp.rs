use crate::project;
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, Write},
    path::PathBuf,
};

fn catalog() -> Vec<Value> {
    let tools = [
        ("list_scenarios", "Discover scenario IDs and drivers", None),
        (
            "validate_suites",
            "Validate suites and environment configuration offline",
            None,
        ),
        (
            "run_scenario",
            "Execute one declared scenario",
            Some("scenario_id"),
        ),
        ("get_run", "Read a saved run", Some("run_id")),
    ];
    tools.into_iter().map(|(name, description, argument)| {
        let mut properties = json!({});
        if let Some(key) = argument {
            properties[key] = json!({"type": "string"});
        }
        json!({
            "name": name, "description": description,
            "inputSchema": {"type": "object", "properties": properties,
                "required": argument.into_iter().collect::<Vec<_>>(), "additionalProperties": false}
        })
    }).collect()
}

pub fn serve(path: PathBuf, config: PathBuf, env: String, state: PathBuf) -> Result<()> {
    let mut out = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let msg = match serde_json::from_str::<Value>(&line?) {
            Ok(msg) => msg,
            Err(_) => {
                writeln!(
                    out,
                    "{}",
                    json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Parse error"}})
                )?;
                out.flush()?;
                continue;
            }
        };
        let Some(id) = msg.get("id") else { continue };
        let mut reply = json!({"jsonrpc":"2.0","id":id});
        match msg["method"].as_str() {
            Some("initialize") => {
                let supported = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
                let version = msg["params"]["protocolVersion"]
                    .as_str()
                    .filter(|version| supported.contains(version))
                    .unwrap_or(supported[0]);
                reply["result"] = json!({"protocolVersion":version,"capabilities":{"tools":{}},"serverInfo":{"name":"e2e","version":env!("CARGO_PKG_VERSION")}});
            }
            Some("ping") => reply["result"] = json!({}),
            Some("tools/list") => reply["result"] = json!({"tools":catalog()}),
            Some("tools/call") => {
                let p = &msg["params"];
                let args = &p["arguments"];
                let result = (|| -> Result<(Value, bool)> {
                    let key = |k: &str| args[k].as_str().context("missing string argument");
                    match p["name"].as_str() {
                        Some("list_scenarios") => Ok((project::list(&path)?, false)),
                        Some("validate_suites") => {
                            Ok((project::validate(&path, Some(&config))?, false))
                        }
                        Some("get_run") => {
                            Ok((json!(project::show(&state, key("run_id")?, false)?), false))
                        }
                        Some("run_scenario") => {
                            let id = key("scenario_id")?;
                            ensure!(
                                project::list(&path)?["scenarios"]
                                    .as_array()
                                    .context("invalid catalog")?
                                    .iter()
                                    .any(|s| s["id"] == id),
                                "unknown scenario ID"
                            );
                            let (run, _) =
                                project::run(&path, &config, &env, Some(id), &state, None)?;
                            let failed = run.counts().1 > 0;
                            Ok((json!(run), failed))
                        }
                        _ => anyhow::bail!("unknown tool"),
                    }
                })();
                let (data, error) =
                    result.unwrap_or_else(|e| (json!({"error":format!("{e:#}")}), true));
                reply["result"] = json!({"content":[{"type":"text","text":data.to_string()}],"structuredContent":data,"isError":error});
            }
            _ => reply["error"] = json!({"code":-32601,"message":"Method not found"}),
        }
        writeln!(out, "{reply}")?;
        out.flush()?;
    }
    Ok(())
}
