use serde_json::Value;
use std::{
    fs,
    process::{Command, Output},
    thread,
    time::Duration,
};
use tempfile::TempDir;
use tiny_http::{Header, Response, Server};

const SUITE: &str = r#"
version: 1
name: "<Users & friends>"
scenarios:
  - name: Lifecycle
    steps:
      - name: Create
        request:
          method: POST
          url: "${base_url}/users"
          headers:
            Authorization: "Bearer ${env.FLOW_TEST_TOKEN}"
          json: { name: Test User }
        expect:
          status: 201
          json: { "$.name": Test User }
        capture: { user_id: "$.items[0].id" }
      - name: Read
        request:
          method: GET
          url: "${base_url}/users/${vars.user_id}"
        expect:
          status: 200
          headers: { x-demo: expected }
          json: { "$.id": "${vars.user_id}" }
    cleanup:
      - name: Delete
        request:
          method: DELETE
          url: "${base_url}/users/${vars.user_id}"
          json: { id: "${vars.user_id}" }
        expect: { status: 204 }
"#;

const SECRET: &str = "flow-test-credential-do-not-log";

fn flow(dir: &TempDir, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_e2e"))
        .current_dir(dir.path())
        .env("FLOW_TEST_TOKEN", SECRET)
        .args(args)
        .output()
        .expect("execute flow CLI")
}

fn code(output: &Output, expected: i32) {
    assert_eq!(
        output.status.code(),
        Some(expected),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn log(dir: &TempDir) -> Value {
    let path = run_directory(dir);
    let text = fs::read_to_string(path.join("run.json")).unwrap();
    assert!(!text.contains(SECRET), "JSON log leaked credential");
    serde_json::from_str(&text).unwrap()
}

fn run_directory(dir: &TempDir) -> std::path::PathBuf {
    let mut runs = fs::read_dir(dir.path().join(".e2e/runs/local")).unwrap();
    let path = runs
        .next()
        .expect("expected a run directory")
        .unwrap()
        .path();
    assert!(runs.next().is_none(), "expected exactly one run");
    path
}

#[derive(Clone, Copy)]
enum Fixture {
    Success,
    BadCreateAssertion,
    MissingCapture,
    CleanupFailure,
}

fn run_fixture(fixture: Fixture) -> (TempDir, Output, Value) {
    let dir = tempfile::tempdir().unwrap();
    let server = Server::http("127.0.0.1:0").unwrap();
    let address = server.server_addr().to_ip().unwrap();
    fs::write(
        dir.path().join("flow.yaml"),
        format!("version: 1\nenvironments:\n  local:\n    base_url: http://{address}\n"),
    )
    .unwrap();
    fs::write(dir.path().join("suite.yaml"), SUITE).unwrap();
    let worker = thread::spawn(move || {
        let receive = || {
            server
                .recv_timeout(Duration::from_secs(8))
                .unwrap()
                .expect("expected an HTTP request")
        };
        let mut create = receive();
        assert_eq!(create.method(), &tiny_http::Method::Post);
        assert_eq!(create.url(), "/users");
        assert!(create.headers().iter().any(|header| {
            header.field.equiv("Authorization")
                && header.value.as_str() == format!("Bearer {SECRET}")
        }));
        let input: Value = serde_json::from_reader(create.as_reader()).unwrap();
        assert_eq!(input["name"], "Test User");
        let response = match fixture {
            Fixture::MissingCapture => r#"{"name":"Test User","items":[]}"#,
            Fixture::BadCreateAssertion => r#"{"name":"Wrong name","items":[{"id":42}]}"#,
            _ => r#"{"name":"Test User","items":[{"id":42}]}"#,
        };
        create
            .respond(Response::from_string(response).with_status_code(201))
            .unwrap();
        if matches!(fixture, Fixture::MissingCapture) {
            assert!(
                server
                    .recv_timeout(Duration::from_millis(350))
                    .unwrap()
                    .is_none(),
                "no requests should be made without the captured ID"
            );
            return;
        }
        if matches!(fixture, Fixture::Success | Fixture::CleanupFailure) {
            let read = receive();
            assert_eq!(read.method(), &tiny_http::Method::Get);
            assert_eq!(read.url(), "/users/42");
            read.respond(
                Response::from_string(r#"{"id":42}"#)
                    .with_header(Header::from_bytes("X-Demo", "expected").unwrap()),
            )
            .unwrap();
        }
        let mut delete = receive();
        assert_eq!(delete.method(), &tiny_http::Method::Delete);
        assert_eq!(delete.url(), "/users/42");
        let input: Value = serde_json::from_reader(delete.as_reader()).unwrap();
        assert_eq!(input["id"], 42, "exact JSON templates preserve numeric IDs");
        let status = if matches!(fixture, Fixture::CleanupFailure) {
            500
        } else {
            204
        };
        delete.respond(Response::empty(status)).unwrap();
    });
    let output = flow(&dir, &["run", "suite.yaml", "--report", "out/report.html"]);
    worker.join().unwrap();
    let log = log(&dir);
    (dir, output, log)
}

#[test]
fn runs_http_lifecycle_and_writes_safe_artifacts() {
    let (dir, output, log) = run_fixture(Fixture::Success);
    code(&output, 0);
    let steps = log["scenarios"][0]["steps"].as_array().unwrap();
    assert_eq!(steps.len(), 3);
    assert!(steps.iter().all(|step| step["outcome"] == "passed"));
    let html = fs::read_to_string(dir.path().join("out/report.html")).unwrap();
    let directory = run_directory(&dir);
    assert_eq!(
        html,
        fs::read_to_string(directory.join("report.html")).unwrap()
    );
    let started_at = log["started_at"]
        .as_str()
        .unwrap()
        .parse::<chrono::DateTime<chrono::Utc>>()
        .unwrap();
    let id = log["id"].as_str().unwrap();
    let expected_folder = format!(
        "{}-{}",
        started_at.format("%Y-%m-%dT%H-%M-%S%.3fZ"),
        &id[..6]
    );
    assert_eq!(directory.file_name().unwrap(), expected_folder.as_str());
    assert_eq!(log["config_file"], "flow.yaml");
    assert!(html.contains("&lt;Users &amp; friends&gt;"));
    assert!(!html.contains("<Users & friends>") && !html.contains(SECRET));
    let history = flow(&dir, &["history", "--limit", "1"]);
    code(&history, 0);
    assert!(String::from_utf8_lossy(&history.stdout).contains("1 passed / 0 failed"));
}

#[test]
fn history_sorts_nested_environments_and_legacy_logs() {
    let dir = tempfile::tempdir().unwrap();
    let runs = dir.path().join(".e2e/runs");
    for (path, id, environment, day) in [
        ("local/first/run.json", "first", "local", 24),
        ("staging/last/run.json", "last", "staging", 26),
        ("legacy.json", "legacy", "local", 25),
    ] {
        let path = runs.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let run = serde_json::json!({
            "version": 1, "id": id, "environment": environment,
            "started_at": format!("2026-11-{day}T00:00:00Z"), "duration_ms": 0, "scenarios": []
        });
        fs::write(path, run.to_string()).unwrap();
    }
    let output = flow(&dir, &["history", "--limit", "2"]);
    code(&output, 0);
    let stdout = String::from_utf8(output.stdout).unwrap();
    let lines: Vec<_> = stdout.lines().collect();
    assert_eq!(lines.len(), 2);
    assert!(lines[0].contains("last  staging"));
    assert!(lines[1].contains("legacy  local"));
}

#[test]
fn rejects_path_components_as_environment_names() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("suite.yaml"), SUITE).unwrap();
    fs::write(
        dir.path().join("flow.yaml"),
        "version: 1\nenvironments:\n  '../escape':\n    base_url: http://127.0.0.1:3000\n",
    )
    .unwrap();
    let output = flow(&dir, &["validate", "suite.yaml", "--config", "flow.yaml"]);
    code(&output, 2);
    assert!(String::from_utf8_lossy(&output.stderr).contains("invalid environment name"));
}

#[test]
fn cleanup_runs_after_failed_assertion_on_capture_step() {
    let (_, output, log) = run_fixture(Fixture::BadCreateAssertion);
    code(&output, 1);
    let steps = &log["scenarios"][0]["steps"];
    assert_eq!(steps[0]["outcome"], "failed");
    assert_eq!(steps[1]["outcome"], "skipped");
    assert_eq!(steps[2]["outcome"], "passed");
    assert_eq!(steps[2]["cleanup"], true);
}

#[test]
fn unavailable_capture_skips_dependent_requests() {
    let (_, output, log) = run_fixture(Fixture::MissingCapture);
    code(&output, 1);
    let steps = &log["scenarios"][0]["steps"];
    assert_eq!(steps[0]["outcome"], "failed");
    assert_eq!(steps[1]["outcome"], "skipped");
    assert_eq!(steps[2]["outcome"], "skipped");
}

#[test]
fn cleanup_failure_makes_run_fail() {
    let (_, output, log) = run_fixture(Fixture::CleanupFailure);
    code(&output, 1);
    assert_eq!(log["scenarios"][0]["steps"][2]["status"], 500);
}

#[test]
fn validates_without_credentials_and_rejects_invalid_suites() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("suite.yaml");
    fs::write(&path, SUITE).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_e2e"))
        .current_dir(dir.path())
        .env_remove("FLOW_TEST_TOKEN")
        .args(["validate", "suite.yaml"])
        .output()
        .unwrap();
    code(&output, 0);
    for (input, message) in [
        (
            SUITE.replace("${vars.user_id}", "${vars.not_defined}"),
            "must be defined",
        ),
        (
            SUITE.replace("version: 1", "version: 1\nunknown: true"),
            "unknown field",
        ),
        (
            SUITE.replace("$.items[0].id", "$.items[*].id"),
            "invalid JSON path",
        ),
        (SUITE.replace("Authorization:", "Host:"), "cannot override"),
    ] {
        fs::write(&path, input).unwrap();
        let output = flow(&dir, &["validate", "suite.yaml"]);
        code(&output, 2);
        assert!(String::from_utf8_lossy(&output.stderr).contains(message));
    }
}
