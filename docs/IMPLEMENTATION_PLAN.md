# StateGap — 8-Hour Implementation Plan

## Guiding rule

Deliver one reliable vertical slice. A small tool that correctly detects one verified class of drift is better than a broad tool that guesses about Docker behavior.

## Hour 0–1: Validate the runtime behavior and scaffold

- Choose one exact Compose config form for the first vertical slice.
- Create a minimal Compose fixture and a tiny container image that exposes the target file.
- Reproduce the source-change/runtime-content scenario manually.
- Record Docker Engine and Compose versions.
- Scaffold the Rust project and `clap` command.
- Add a clear `inspect` help screen.

**Exit condition:** a reproducible test case exists before implementing the detector.

## Hour 1–2: Compose parsing and source resolution

- Parse one Compose YAML file.
- Model only the fields required for the selected config form.
- Resolve source paths relative to the correct project directory.
- Resolve service references and target paths.
- Return `unsupported` for unimplemented declaration forms.

**Exit condition:** unit tests prove the parser resolves the fixture correctly.

## Hour 2–4: Docker discovery and runtime read

- Connect to the local Docker Engine through Bollard.
- Discover Compose containers using labels.
- Identify running versus stopped containers.
- Implement the selected read-only target-file retrieval method.
- Extract bytes safely from the Docker API response.

**Exit condition:** the CLI can print the bytes' SHA-256 fingerprint for the target without printing the content.

## Hour 4–5: Comparison engine

- Hash expected and observed bytes.
- Implement typed statuses.
- Distinguish drift from missing and unavailable.
- Add unit tests for every status.

**Exit condition:** comparison logic works independently of Docker.

## Hour 5–6: Output and CLI behavior

- Add concise terminal output.
- Add `--json`.
- Add `--no-color`.
- Define exit codes.
- Ensure no raw config values are printed.

**Exit condition:** output is useful to both a person and a script.

## Hour 6–8: Integration tests and documentation

- Run the real Docker fixture.
- Test a matching case and a changed-content case.
- Test stopped/missing/unsupported behavior.
- Add usage instructions and limitations to README.
- Capture one terminal example.
- Run formatting, linting and tests.

Suggested commands:

```bash
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
```

## Strict cut list

If time is running out, defer:
- multiple Compose files and override merging;
- multiple replicas;
- textual unified diffs;
- watch mode;
- config history;
- policy configuration;
- automatic remediation;
- bind mounts, volumes, secrets and environment variables.

Do not cut the real Docker integration test. It is the evidence that the core promise works.

## Demo scenario

1. Start the example Compose project.
2. Run `stategap inspect` and show `match`.
3. Change the supported source configuration.
4. Run the Compose operation that reproduces the documented stale runtime behavior.
5. Run `stategap inspect` again.
6. Show the `drift` finding and JSON output.
7. Explain the exact feature/version limitations.

If the chosen Compose feature does not reproduce drift reliably, revise the product claim rather than faking the demo.
