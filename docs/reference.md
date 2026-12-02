# HTTP suite reference

## Commands

| Command | Behavior |
| --- | --- |
| `e2e validate <file-or-directory> [--config e2e.yaml]` | Checks YAML and references without sending requests or resolving secrets. |
| `e2e run <file-or-directory> [--config e2e.yaml] [--env local]` | Runs suites in sorted path order and steps in declaration order. |
| `e2e history [--limit 10]` | Lists saved runs across environments, newest first. |

Directories are searched recursively for `.yaml` and `.yml` suites. Keep the environment manifest outside the suite directory. `run --scenario 'Exact name'` selects a unique matching scenario. `--state-dir` changes the default `.e2e` directory for both `run` and `history`.

| Exit code | Meaning |
| --- | --- |
| `0` | The command completed successfully. |
| `1` | At least one scenario failed. |
| `2` | The command could not complete, for example because of invalid arguments, configuration, or an artifact write error. |

## Environments and credentials

`e2e.yaml` (or legacy `flow.yaml`) has `version: 1` and a map of `environments`. Each environment needs an HTTP(S) `base_url` without credentials, query, or fragment. `timeout_ms` defaults to 5,000 and accepts 1–300,000. Names use ASCII letters, digits, hyphens, or underscores and start with a letter or digit.

Use `--env` to choose the target. Inject credentials through the shell or CI secret store and reference them as `${env.API_TOKEN}`. e2e does not read `.env` files.

## Chain requests and clean up

```yaml
version: 1
name: Users
scenarios:
  - name: Create and read a user
    steps:
      - name: Create user
        request:
          method: POST
          url: "${base_url}/users"
          headers:
            Authorization: "Bearer ${env.API_TOKEN}"
          json:
            name: Test User
        expect:
          status: 201
        capture:
          user_id: "$.id"
      - name: Read user
        request:
          method: GET
          url: "${base_url}/users/${vars.user_id}"
          headers:
            Authorization: "Bearer ${env.API_TOKEN}"
        expect:
          status: 200
          json:
            "$.id": "${vars.user_id}"
            "$.name": Test User
    cleanup:
      - name: Delete user
        request:
          method: DELETE
          url: "${base_url}/users/${vars.user_id}"
          headers:
            Authorization: "Bearer ${env.API_TOKEN}"
        expect:
          status: 204
```

e2e stops regular steps at the first failure, retains available captures, and then runs cleanup in declaration order. It skips cleanup steps that need an unavailable capture. A cleanup failure fails the scenario without hiding earlier failures. Cleanup is not guaranteed if the process is interrupted or the API never returns the resource ID.

## Suite format (v1)

- A suite has `version: 1`, `name`, and `scenarios`. Each scenario has a unique name, ordered `steps`, and optional `cleanup`.
- Each step has a `name`, `request` (`method`, `url`, optional `headers` and `json`), and `expect` (`status`, optional `headers` and `json`). Request bodies must be JSON. Response header names are case-insensitive; an expected value must match one complete header value.
- `expect.json` compares exact JSON values. Paths support `$`, `$.field`, and `$.items[0].id`. Missing paths are distinct from `null`. e2e reads at most 1 MiB of response data for JSON assertions and captures.
- `capture` maps names to response JSON paths. References must follow their declaration and stay within the same scenario. Cleanup cannot declare captures. In JSON, an entire string value such as `"${vars.user_id}"` preserves the captured type; embedded references require a string, number, or boolean.
- Request URLs start with `${base_url}`. Values substituted into URLs are percent-encoded. e2e sends requests only to the configured origin and does not follow redirects. Run only suites you trust against environments you intend to change.

## Artifacts

Each run saves `run.json` and `report.html` under `.e2e/runs/<environment>/<UTC-timestamp>-<short-id>/`. `--report <path>` writes an extra copy of the HTML. History also reads legacy flat JSON logs.

Artifacts show HTTP status, elapsed time, assertions, and cleanup outcomes. They omit expanded URLs, header values, bodies, and captured values. Keep secrets out of labels, and review artifacts before sharing them.
