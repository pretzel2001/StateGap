# StateGap

A small, read-only Rust CLI that checks whether Docker Compose `configs` in your YAML actually match the files inside your running containers.

When you edit an inline config or forget to recreate a container after changing a Compose file, the container can quietly keep serving old config bytes. `stategap inspect` reads the declared source on disk and pulls the live target file through the Docker Engine API (no `docker exec`), compares their SHA-256 hashes, and tells you what matches, what drifted, and what couldn't be checked.

### Matching & Drift Detection

![stategap inspect match output](assets/Screenshot%202026-12-16%20223738.png)

![stategap inspect drift output](assets/Screenshot%202026-12-16%20224033.png)

## Install

Download a binary for Linux x86_64 or Windows x86_64 from the
[latest release](https://github.com/pretzel2001/StateGap/releases/latest), or build from source.

### Prerequisites

- **Docker Engine** or **Docker Desktop** running locally (needed at runtime so `stategap` can query containers and read target files).
- **Rust toolchain** (`cargo` and `rustc` 1.75+) to build from source:
  - macOS / Linux: install via [rustup.rs](https://rustup.rs/)
  - Windows: install Rustup (`winget install Rustlang.Rustup`) plus either Visual Studio C++ Build Tools or MinGW-w64 (`winget install BrechtSanders.WinLibs.POSIX.UCRT` with `rustup toolchain install stable-x86_64-pc-windows-gnu`)

### Install from GitHub

```bash
cargo install --git https://github.com/pretzel2001/StateGap.git --locked
```

Or clone and install locally:

```bash
git clone https://github.com/pretzel2001/StateGap.git
cd StateGap
cargo install --path . --locked
```

Once installed, `stategap` has no external runtime dependencies other than a running local Docker daemon.

## Usage

Run inside a folder containing `compose.yaml`, `compose.yml`, `docker-compose.yaml`, or `docker-compose.yml`:

```bash
stategap inspect
```

Or point to a specific file / project:

```bash
stategap inspect -f path/to/compose.yaml
stategap inspect -p my_project --json
stategap inspect --no-color
stategap inspect -f compose.yaml -f compose.override.yaml   # later files win
stategap inspect --diff                  # unified diff on drift; PRINTS FILE CONTENTS
stategap inspect --fail-on unavailable   # also exit 1 for stopped/absent containers
stategap inspect --watch 5               # re-check every 5 seconds until Ctrl+C
```

### Try it with the included test fixture

`stategap` itself runs natively on your machine (not inside a Docker container), so nothing appears in Docker Desktop until you start a Compose project. To test it against a real container:

```bash
docker compose -f tests/fixtures/compose/basic-compose.yaml up -d
stategap inspect -f tests/fixtures/compose/basic-compose.yaml
docker compose -f tests/fixtures/compose/basic-compose.yaml down
```

### What gets checked

- Top-level `configs` with `file:` or inline `content:`.
- Single-file bind mounts in service `volumes` (short and long syntax). Directory mounts and named volumes report `UNSUPPORTED`.
- `$VAR` / `${VAR}` interpolation (with `:-`, `-`, `:?`, `?`, `:+`, `+`, `$$`) from the shell environment and the `.env` next to the first Compose file.

### Remote Docker

`DOCKER_HOST` is honored for `unix://`, `npipe://`, `tcp://` and TLS (`DOCKER_TLS_VERIFY=1` with `DOCKER_CERT_PATH`). `ssh://` hosts and `docker context use` are not; for SSH, forward the socket and point at it:

```bash
ssh -nNT -L 2375:/var/run/docker.sock user@host &
DOCKER_HOST=tcp://127.0.0.1:2375 stategap inspect
```

That local port gives full control of the remote Docker to anything on your machine, so close the tunnel when done.

### Statuses & Exit Codes

| Status | Meaning |
|---|---|
| `MATCH` | Source and container bytes are identical (SHA-256) |
| `DRIFT` | Both sides were read and the bytes differ |
| `MISSING` | Container is running, but the target path does not exist |
| `UNAVAILABLE` | Container is missing/stopped, or the target couldn't be read (e.g. permission error, or more than 4 symlink hops) |
| `UNSUPPORTED` | Config uses a form outside the supported scope (`external: true`, `environment:`, etc.) |

Exit codes: `0` (no drift/missing), `1` (drift or missing found, or unavailable with `--fail-on unavailable`), `2` (CLI or Compose parse/source error), `3` (Docker unavailable/API error).

## More Examples

<details>
<summary>JSON output, stopped containers, unsupported forms, errors, and test suite</summary>

**JSON output (`--json`)**

![stategap inspect json output](assets/Screenshot%202026-12-16%20223857.png)

**Plain-text output (`--no-color`)**

![stategap inspect no-color output](assets/Screenshot%202026-12-17%20131548.png)

**Stopped container (`UNAVAILABLE`)**

![stategap inspect stopped container](assets/Screenshot%202026-12-16%20224203.png)

**Unsupported Compose config forms (`UNSUPPORTED`)**

![stategap inspect unsupported configs](assets/Screenshot%202026-12-16%20224303.png)

**Missing Compose file (exit code `2`)**

![stategap inspect missing compose file](assets/Screenshot%202026-12-16%20224332.png)

**Unit & live Docker integration tests (`cargo test`)**

![cargo test unit and parser tests](assets/Screenshot%202026-12-16%20224633.png)

![cargo test docker integration tests](assets/Screenshot%202026-12-16%20224708.png)

</details>

## Scope & Non-Goals

StateGap is intentionally narrow: it checks local Compose `configs` (`file:` and inline `content:`) and single-file bind mounts against running containers via the Docker Engine API, without `docker exec` or mutating state.

**Deliberate non-goals:**

- **Auto-remediation (`--apply` / `--fix`):** StateGap is strictly read-only. On drift or missing targets, it prints the exact `docker compose up -d --force-recreate <service>` command so you stay in control of container restarts.
- **Secrets & environment variables:** Comparing secret payloads conflicts with the "never print or handle raw secret contents" guarantee, and declared environment settings are handled by Compose pre-flight tools.
- **Directory mounts & named volumes:** Directory bind mounts do not suffer from the single-file inode-staleness bug, and hashing arbitrary volume data over the Docker tar stream is slow and noisy.
- **Docker Swarm, `ssh://` hosts, and Docker contexts:** Different orchestration and transport architectures outside local Compose workflows (`--env-file` is also not supported).

## Development

```bash
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
```

To include the live Docker Compose integration test (requires Docker running):

```bash
STATEGAP_DOCKER_TESTS=1 cargo test --test docker_integration
```

More design notes live in [docs/](docs/PROJECT_SCOPE.md).
