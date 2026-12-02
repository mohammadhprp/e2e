use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Stdio},
};

#[test]
fn agent_discovers_validates_and_reads_a_failed_run() {
    let dir = tempfile::tempdir().unwrap();
    let binary = env!("CARGO_BIN_EXE_e2e");
    let cli = |args: &[&str]| {
        Command::new(binary)
            .current_dir(dir.path())
            .args(args)
            .output()
            .unwrap()
    };
    assert!(cli(&["init"]).status.success());
    assert!(!cli(&["init"]).status.success());
    let list: Value = serde_json::from_slice(&cli(&["list", "--json"]).stdout).unwrap();
    let id = &list["scenarios"][0]["id"];
    // A server responds with a known mismatch so the agent has a failure to inspect.
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    std::fs::write(
        dir.path().join("e2e.yaml"),
        format!(
            "version: 1\nenvironments:\n  local:\n    base_url: http://{}\n",
            server.server_addr()
        ),
    )
    .unwrap();
    let worker = std::thread::spawn(move || {
        server
            .recv_timeout(std::time::Duration::from_secs(10))
            .unwrap()
            .unwrap()
            .respond(tiny_http::Response::empty(409))
            .unwrap();
    });
    let mut child = Command::new(binary)
        .current_dir(dir.path())
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let requests = [
        json!({"id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}),
        json!({"method":"notifications/initialized"}),
        json!({"id":2,"method":"tools/list"}),
        json!({"id":3,"method":"tools/call","params":{"name":"list_scenarios"}}),
        json!({"id":4,"method":"tools/call","params":{"name":"validate_suites"}}),
        json!({"id":5,"method":"tools/call","params":{"name":"run_scenario","arguments":{"scenario_id":id}}}),
    ];
    for mut request in requests {
        request["jsonrpc"] = json!("2.0");
        writeln!(stdin, "{request}").unwrap();
    }
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let replies: Vec<Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(replies.len(), 5);
    assert_eq!(replies[1]["result"]["tools"].as_array().unwrap().len(), 4);
    assert_eq!(replies[2]["result"]["structuredContent"], list);
    assert_eq!(replies[3]["result"]["structuredContent"]["valid"], true);
    assert_eq!(replies[4]["result"]["isError"], true);
    let run = &replies[4]["result"]["structuredContent"];
    let show = cli(&["show", run["id"].as_str().unwrap(), "--failed", "--json"]);
    assert!(show.status.success());
    let saved: Value = serde_json::from_slice(&show.stdout).unwrap();
    assert_eq!(&saved, run);
    assert_eq!(saved["scenarios"][0]["steps"][0]["status"], 409);
    worker.join().unwrap();
}
