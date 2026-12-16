# StateGap

**StateGap** is a local, read-only CLI that checks whether selected Docker Compose `configs` declarations match the corresponding files visible inside running containers.

The initial release focuses on file-backed (`file:`) and inline (`content:`) Compose `configs`. It reports differences between the expected source content and the observed runtime content, where Docker's configuration model makes that comparison meaningful.

> **Important scope boundary:** StateGap is not a general-purpose Docker security scanner, Compose validator, deployment manager, or universal configuration-drift detector. Docker Compose features have different runtime semantics. Version 0.1 deliberately supports a narrow, testable subset.

## Goals

- Detect stale or missing supported configuration files in running Compose services.
- Explain the source, target path, container and observed result for each finding.
- Produce human-readable terminal output and machine-readable JSON.
- Never modify containers, files, Compose projects or Docker resources.

## Non-goals for v0.1

- Automatically recreate or restart containers.
- Modify Compose files or runtime files.
- Support Kubernetes, Swarm, remote Docker contexts or multi-host orchestration.
- Claim coverage of all mounts, secrets, environment variables or every Compose implementation.
- Store scan history in a database or send data to a cloud service.

## Usage

```bash
stategap inspect
stategap inspect -f path/to/compose.yaml
stategap inspect -p my_project --json
stategap inspect --no-color
```

### Exit Codes

| Exit code | Meaning |
|---:|---|
| `0` | Inspection completed; no `drift` or `missing` findings |
| `1` | Inspection completed; one or more `drift` or `missing` findings |
| `2` | CLI invocation, Compose discovery/parsing, or source-read error |
| `3` | Docker Engine unavailable or API error prevented inspection |

### Finding Statuses

- `match`: Expected and observed bytes are identical (SHA-256).
- `drift`: Both source and runtime target were read and bytes differ.
- `missing`: Container was running and checked, but the target path does not exist.
- `unavailable`: Container is missing/stopped, or runtime target could not be read (permission error, symlink, directory, or API error).
- `unsupported`: Compose declaration is outside v0.1 scope (e.g., `external: true`, `environment:`, or undeclared config).

## Development

```bash
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
```

To enable Docker-backed integration tests when a local Docker daemon is running:

```bash
STATEGAP_DOCKER_TESTS=1 cargo test --test docker_integration
```

## Documentation

- [Project scope](docs/PROJECT_SCOPE.md)
- [Architecture](docs/ARCHITECTURE(1).md)
- [Implementation plan](docs/IMPLEMENTATION_PLAN.md)
- [Technical decisions and risks](docs/TECHNICAL_DECISIONS.md)
