# Contributing to e2e

Use Rust 1.88 or newer. From the repository root:

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-targets
```

The Rust HTTP tests use loopback servers on ephemeral ports. No external API, credentials, or sibling project is needed.

## Code map

| Area | Files |
| --- | --- |
| Command parsing and terminal output | [`cli.rs`](src/cli.rs) |
| Environments and suite validation | [`config.rs`](src/config.rs), [`spec.rs`](src/spec.rs) |
| Template and JSON selectors | [`template.rs`](src/template.rs), [`json_path.rs`](src/json_path.rs) |
| Scenario scheduling and HTTP exchange | [`runner.rs`](src/runner.rs), [`exchange.rs`](src/exchange.rs) |
| Structured results, offline rendering, and storage | [`result.rs`](src/result.rs), [`report.rs`](src/report.rs), [`artifacts.rs`](src/artifacts.rs) |
| CLI integration tests | [`tests/cli.rs`](tests/cli.rs) |

Prefer small changes with tests for observable behavior. If a change affects YAML, CLI output, or saved results, update the [reference](docs/reference.md) and consider existing suites and history logs. Never include real credentials or unreviewed API artifacts in an issue or pull request.
