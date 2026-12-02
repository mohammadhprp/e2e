---
name: e2e
description: Author, discover and run e2e YAML scenarios for HTTP, browser, WebRTC and gRPC tests using the Rust CLI or MCP.
---

Use `e2e list --json` to discover the target scenario. Inspect its YAML and select the intended environment before running it. Run `e2e validate --config e2e.yaml --json` offline. Use the returned scenario ID with `e2e run --scenario '<id>' --env local --json`. Use `e2e show '<run-id>' --failed --json` for diagnosis. A failed scenario can already have changed the target.

For interactive browser discovery, load the installed upstream instructions with `agent-browser skills get core`. Open the target in your own named session, use `snapshot -i --json`, and refresh the snapshot after navigation or DOM changes. Use the current snapshot's refs for exploration. Save stable selectors in repeatable YAML scenarios. Close the session when finished. Keep credentials out of suite files, labels and reports.

MCP exposes list_scenarios, validate_suites, run_scenario and get_run. The server operator selects the suite path, environment and manifest at startup.
