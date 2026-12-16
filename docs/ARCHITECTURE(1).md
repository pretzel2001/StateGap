# StateGap — Architecture

## 1. Architectural approach

Use a small, layered Rust CLI with a strict boundary between:

- Compose declaration parsing;
- source resolution;
- Docker runtime discovery and inspection;
- comparison/classification;
- output formatting.

The analysis core should be mostly pure Rust so it can be unit-tested without Docker.

## 2. High-level flow

```text
CLI arguments
    |
    v
Command handler (inspect)
    |
    +--------------------------+
    |                          |
    v                          v
Compose loader             Docker client
    |                          |
    v                          v
Compose model              Project/container discovery
    |                          |
    v                          v
Source resolver             Runtime target reader
    |                          |
    +------------+-------------+
                 |
                 v
          Comparison engine
                 |
                 v
          Finding collection
                 |
          +------+------+
          |             |
          v             v
    Terminal output   JSON output
```

## 3. Suggested project layout

```text
stategap/
├── Cargo.toml
├── Cargo.lock
├── README.md
├── src/
│   ├── main.rs
│   ├── cli.rs
│   ├── commands/
│   │   └── inspect.rs
│   ├── compose/
│   │   ├── mod.rs
│   │   ├── loader.rs
│   │   ├── model.rs
│   │   ├── parser.rs
│   │   └── resolver.rs
│   ├── docker/
│   │   ├── mod.rs
│   │   ├── client.rs
│   │   ├── discovery.rs
│   │   └── runtime_reader.rs
│   ├── analysis/
│   │   ├── mod.rs
│   │   ├── fingerprint.rs
│   │   ├── compare.rs
│   │   └── finding.rs
│   └── output/
│       ├── mod.rs
│       ├── terminal.rs
│       └── json.rs
└── tests/
    ├── fixtures/
    ├── compose_parser.rs
    ├── comparison.rs
    └── docker_integration.rs
```

Keep the initial implementation smaller if needed. Do not create empty abstraction layers just to fill this structure.

## 4. Module responsibilities

### `cli`

- Define commands and flags with `clap`.
- Validate incompatible options.
- Convert parsed arguments into a command configuration.
- Keep business logic out of `main.rs`.

### `compose::loader`

- Read the requested Compose YAML file.
- Return path-aware errors.
- Do not silently merge multiple Compose files in v0.1.

### `compose::parser` and `compose::model`

- Deserialize only the fields needed for the supported subset.
- Preserve enough raw/typed information to distinguish supported and unsupported forms.
- Model top-level config declarations and service-level config references.
- Avoid pretending a partial Compose parser fully implements the Compose specification.

### `compose::resolver`

- Resolve a service's config reference to its top-level declaration.
- Resolve file-backed sources relative to the correct Compose project/base directory.
- Determine the expected target path using verified Compose defaults.
- Reject path traversal or ambiguous cases where appropriate.
- Return an explicit `SupportedSource` or `UnsupportedSource` result.

### `docker::client`

- Create a Bollard Docker client using the supported local connection mechanism.
- Surface connection and permission failures clearly.
- Do not silently switch Docker contexts.

### `docker::discovery`

- Identify containers by Compose project and service labels.
- Handle zero, one or multiple matching containers.
- Record container ID, service, state and labels needed for reporting.
- Never infer a match from container names alone when Compose labels are available.

### `docker::runtime_reader`

- Read the target file from a running container using a documented Docker Engine API mechanism.
- Keep the implementation read-only.
- Avoid invoking a shell inside the container.
- Return distinct errors for stopped container, missing path, permission failure and unsupported read method.
- Verify the chosen Docker API method against supported Engine versions before implementation.

### `analysis::fingerprint`

- Hash byte sequences with SHA-256.
- Keep raw bytes out of logs and default output.
- Treat text normalization as opt-in and out of scope initially.

### `analysis::compare`

- Compare expected source bytes with observed runtime bytes.
- Produce `match` or `drift` only when both sides were successfully read.
- Map operational conditions to `missing`, `unavailable` or `unsupported`.

### `analysis::finding`

A finding should be a structured value, not a preformatted string.

Suggested fields:

```rust
struct Finding {
    project: String,
    service: String,
    container_id: String,
    source: String,
    target: String,
    status: FindingStatus,
    expected_sha256: Option<String>,
    observed_sha256: Option<String>,
    message: String,
}
```

Use an enum for `FindingStatus`. Consider shortening container IDs in terminal output while preserving full IDs in JSON.

### `output`

- Terminal renderer: concise, colored where supported, with a `--no-color` option.
- JSON renderer: stable schema and no raw configuration content by default.
- Output formatting must not change analysis behavior.

## 5. Data flow in detail

1. Parse CLI arguments.
2. Load one Compose file.
3. Parse supported config declarations and service references.
4. Resolve source bytes and target paths.
5. Connect to the selected local Docker Engine.
6. Discover containers with Compose project/service labels.
7. For each supported service config reference, read the corresponding target from each relevant running container.
8. Compare byte sequences.
9. Create a typed finding for each result.
10. Render terminal or JSON output.
11. Return an exit code based on documented policy.

## 6. Docker API design constraint

Prefer Docker Engine API operations over `docker exec` shell commands. A shell may not exist in minimal/distroless images, and invoking one creates quoting and portability problems.

Investigate the Engine API's container archive/read mechanisms (for example, archive retrieval) and their behavior for the target path. Confirm whether the API returns the file or a tar archive and handle that format safely.

Do not assume that a Compose config's runtime representation is identical across local Compose, Swarm, file-backed and inline forms. Only compare forms proven by integration tests.

## 7. Error model

Use typed errors at module boundaries. Example categories:

- `ComposeFileNotFound`
- `ComposeParseError`
- `UnsupportedComposeFeature`
- `SourceReadError`
- `DockerUnavailable`
- `ContainerNotFound`
- `ContainerNotRunning`
- `RuntimePathNotFound`
- `RuntimeReadDenied`
- `RuntimeReadError`

The user-facing finding model should distinguish an inspection result from a fatal application error.

## 8. Exit-code proposal

| Exit code | Meaning |
|---:|---|
| `0` | Inspection completed; no drift or missing targets |
| `1` | Inspection completed; one or more drift/missing findings |
| `2` | Invocation, Compose parsing or fatal setup error |
| `3` | Docker unavailable or inspection could not be completed |

Document the exact policy. If partial inspection is possible, decide whether it returns `3` while still emitting findings.

## 9. Testing strategy

### Unit tests (no Docker required)

- YAML parsing of supported fixtures.
- Missing and invalid config references.
- Relative source path resolution.
- Default and explicit target resolution.
- SHA-256 determinism.
- Match/drift/missing/unavailable/unsupported classification.
- JSON schema and exit-code mapping.

### Integration tests (Docker required)

- Supported file-backed config with matching runtime target.
- Change source after container creation and verify whether drift is observable.
- Missing target.
- Stopped container.
- Multiple replicas, if supported.
- Permission or inaccessible target behavior.

Pin or record Docker Engine and Compose versions in test documentation. Integration tests should skip with a clear reason when Docker is unavailable.

## 10. Dependency recommendations

Initial dependencies:

- `clap` — CLI parser and help.
- `serde` — typed serialization/deserialization.
- `serde_yaml` — YAML parsing (check current maintenance and compatibility before locking it in).
- `bollard` — Docker Engine API client.
- `sha2` — SHA-256.
- `anyhow` — top-level error context.
- `thiserror` — typed library errors.
- `serde_json` — JSON output.
- `owo-colors` or `anstyle` — terminal styling.

Development/testing:
- `assert_cmd` — executable integration tests.
- `predicates` — CLI output assertions.
- `tempfile` — temporary fixture directories.

Do not add `ratatui` for v0.1. A full-screen TUI is unnecessary for a focused inspection command.
