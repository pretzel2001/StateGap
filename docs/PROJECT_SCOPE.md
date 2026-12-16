# StateGap — Project Scope

## 1. Problem statement

A developer edits a configuration source referenced by a Docker Compose project and assumes the running service now uses that content. Depending on the Compose feature and the operation performed, the running container may continue to expose previously created content or otherwise differ from the current source.

This creates a debugging gap: developers can inspect the Compose file and the running container separately, but may not have a quick, focused report that connects the declared source to the observed target inside the container.

StateGap aims to make that discrepancy visible.

## 2. Product definition

StateGap is a **read-only local CLI** that:

1. Reads a Compose project definition.
2. Resolves a deliberately limited set of declared configuration sources.
3. Identifies the corresponding running service containers.
4. Reads the expected target inside those containers when accessible.
5. Compares expected and observed bytes.
6. Reports stale, missing, inaccessible or unsupported cases without changing anything.

The core value is not simply hashing files. It is tracing a supported Compose declaration from source to a concrete runtime target and reporting what could actually be verified.

## 3. Target user and use case

**Target user:** a developer running a local multi-container application with Docker Compose.

**Primary use case:** after editing a Compose config source, the developer runs `stategap inspect` to check whether the relevant running container exposes the expected content.

## 4. MVP goals

- Discover or accept an explicit Compose file path.
- Parse Compose YAML.
- Resolve supported top-level `configs` declarations.
- Map service-level config references to container target paths.
- Find containers belonging to the Compose project and service.
- Read the target file from a running container using Docker Engine APIs.
- Compare expected and observed content using SHA-256.
- Print a clear summary with actionable, non-destructive guidance.
- Emit stable JSON output for scripting.
- Return documented exit codes.
- Include unit tests and at least one Docker-backed integration test.

## 5. Supported scope for v0.1

The initial support matrix should be conservative:

| Feature | v0.1 decision | Notes |
|---|---|---|
| Local Compose YAML file | In scope | Explicit `-f/--file` path; define default discovery behavior |
| Top-level `configs` with `file:` source | Candidate in scope | Verify Compose behavior and permissions |
| Top-level `configs` with `content:` | Candidate in scope | Verify supported Compose version and runtime behavior |
| Service-level config target | In scope | Resolve default and explicit target paths |
| Running local containers | In scope | Use the selected Docker context only if explicitly supported |
| Stopped containers | Report status | Cannot inspect runtime target |
| Multiple replicas | In scope if time permits | Inspect each matching container separately |
| `configs: external:` | Out of scope initially | No local source content to compare |
| Docker secrets | Out of scope | Different security and runtime semantics |
| Environment variables | Out of scope | Avoid exposing secret values |
| Arbitrary bind mounts / volumes | Out of scope | Different source and mount semantics |
| Remote Docker contexts | Out of scope | Avoid network/context complexity in MVP |
| Kubernetes / Swarm | Out of scope | Different orchestration models |

**Do not assume every Compose config is readable as an ordinary file inside every container.** Verify the actual behavior for the supported Compose and Engine versions. If a feature cannot be inspected reliably, return `unsupported` rather than a false `match` or `drift`.

## 6. CLI contract

Proposed commands:

```text
stategap inspect [OPTIONS]

Options:
  -f, --file <PATH>   Compose file (repeatable only if merge support is implemented)
  -p, --project <NAME>  Compose project name, if needed for discovery
      --json          Emit JSON instead of terminal formatting
      --no-color      Disable ANSI colors
  -h, --help          Print help
  -V, --version       Print version
```

For the 8-hour MVP, avoid implementing multiple `-f` files unless the parser and merge semantics are tested. A single explicit Compose file is sufficient.

Future command, not required for v0.1:

```bash
stategap diff
```

The initial `inspect` output should include:
- project and Compose file identity;
- service and container identity;
- source reference and resolved target path;
- status (`match`, `drift`, `missing`, `unavailable`, `unsupported`);
- expected and observed fingerprints where safe;
- a concise explanation and suggested next diagnostic step.

## 7. Finding definitions

| Status | Meaning |
|---|---|
| `match` | Expected and observed bytes are equal |
| `drift` | Both sides were read and bytes differ |
| `missing` | Expected target is absent inside the container |
| `unavailable` | Runtime could not be inspected, e.g. stopped container or permission/API error |
| `unsupported` | Compose feature or source form is outside verified support |

Do not classify a container as `drift` when the runtime file could not be read. Keep operational failures distinct from content differences.

## 8. Non-functional requirements

- **Read-only:** no create, update, delete, restart, recreate or exec-shell actions.
- **Local-first:** no telemetry, account, hosted service or database.
- **Safe output:** never print configuration contents by default; avoid printing secrets.
- **Deterministic:** same inputs and runtime state should yield the same structured findings.
- **Useful errors:** identify whether parsing, Docker connection, container discovery or file inspection failed.
- **Testable:** core comparison logic must not require Docker.
- **Portable:** target Windows, macOS and Linux where Docker Engine access is available, subject to integration-test coverage.

## 9. Security and privacy

- Treat Compose files and container contents as untrusted input.
- Do not log full configuration values.
- Do not read environment variables or Docker secrets in v0.1.
- Do not mount host paths or create helper containers.
- Use Docker API operations only for metadata inspection and reading the supported target files.
- Make clear that access to the Docker socket is effectively privileged access to the Docker host.
- JSON output must not include raw content by default.

## 10. MVP acceptance criteria

The MVP is complete when:

1. It parses a valid supported Compose fixture.
2. It reports a matching runtime file as `match`.
3. It reports changed runtime content as `drift`.
4. It reports a missing target as `missing`.
5. It reports stopped/unreadable containers as `unavailable`.
6. It labels unsupported declarations as `unsupported`.
7. It does not mutate Docker resources.
8. `--json` emits valid, documented JSON.
9. Unit tests cover parsing, target resolution, hashing and classification.
10. A documented integration fixture reproduces at least one real Compose config scenario against a supported Docker version.

## 11. Explicitly deferred

- Unified textual diff output.
- Watch mode.
- Baselines and historical snapshots.
- CI exit-code policy configuration.
- Policy files and allowlists.
- Automatic remediation.
- Compose multi-file merge support.
- Bind mount and volume drift detection.
- Secret and environment variable auditing.
