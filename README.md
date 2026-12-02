# e2e

A Rust CLI and local MCP server for end-to-end testing. Describe a scenario in YAML, run it against a named environment, and inspect the same result from a terminal or coding agent.

| Driver | Coverage | Runtime |
| --- | --- | --- |
| HTTP | Ordered requests, response assertions, captures and cleanup | Built in |
| Browser | Navigate, fill inputs, click and check rendered text | agent-browser CLI and Chrome |
| WebRTC | Negotiate two browser peers and verify data channel delivery on one machine | agent-browser CLI and Chrome |
| gRPC | Unary calls to reflection-enabled services, with assertions on response fields | grpcurl |

## Quick start

Install the latest GitHub Release on macOS or Linux (Intel/AMD or ARM64). Sign in with `gh auth login` using an account with access to this private repository.

```sh
curl -fsSL -H "Authorization: Bearer $(gh auth token)" \
  -H 'Accept: application/vnd.github.raw+json' \
  https://api.github.com/repos/mohammadhprp/e2e/contents/install.sh \
  -o install-e2e.sh && sh install-e2e.sh
```

The installer verifies the release binary's SHA-256 checksum and installs it to `~/.local/bin/e2e`. Add `~/.local/bin` to your `PATH` or set `E2E_INSTALL_DIR` to choose another directory. To install a specific release, pass its tag to `sh install-e2e.sh`. Pushes to `main` publish a new release after CI passes.

To build from source with Rust 1.88 or later, run `cargo install --locked --path .` from this checkout.

Start a test project:

```sh
mkdir my-tests && cd my-tests
e2e init
e2e list --json
e2e validate --config e2e.yaml
```

Set the target in `e2e.yaml` and adapt the starter health check to your service. Run it with:

```sh
e2e run --env local --json
e2e show <run-id> --failed --json
```

The run writes JSON and an offline HTML report to `.e2e/runs/`. Exit codes are 0 for success, 1 for a failed scenario, and 2 for invalid input or configuration and artifact errors. Existing Flow HTTP suites and `flow.yaml` work directly. When both manifests exist, supply `--config`.

## Browser and protocol tests

Install browser support with `npm install -g agent-browser@0.45.0` and `agent-browser install`. Install the upstream agent skill with `npx skills add vercel-labs/agent-browser`. Read the installed version's guide with `agent-browser skills get core`. Each browser scenario runs in a uniquely named session. To author a scenario, use `agent-browser --session author snapshot -i --json` on an open page and save stable selectors in YAML.

For gRPC, install grpcurl and set the environment's base URL to the service address. An HTTP scheme selects plaintext and HTTPS selects TLS. WebRTC uses a local peer pair with host candidates. Testing a meeting application's signaling, audio/video or TURN deployment requires application-specific scenarios.

[Driver examples](examples/drivers/) · [HTTP suite format](docs/reference.md) · [agent-browser](https://github.com/vercel-labs/agent-browser) · [grpcurl](https://github.com/fullstorydev/grpcurl)

## MCP

Start `e2e mcp` from a test project. For clients that choose their own working directory, configure absolute paths:

```json
{"mcpServers":{"e2e":{"command":"e2e","args":["--state-dir","/project/.e2e","mcp","/project/suites","--config","/project/e2e.yaml","--env","local"]}}}
```

Discover scenarios with `list_scenarios`, validate offline with `validate_suites`, execute one ID with `run_scenario`, then inspect its run ID with `get_run`. The server uses stdio. Configure it for trusted suites and the environment you intend to test.

[Contributing](CONTRIBUTING.md) · [MIT License](LICENSE)
