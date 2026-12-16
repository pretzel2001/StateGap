---
name: rust-cli
description: Conventions for StateGap CLI structure, error handling, output formatting, and exit codes.
---

# Rust CLI Conventions

- Keep `src/main.rs` minimal: parse CLI args, run `app::run`, print fatal errors to stderr, and exit with the documented exit code.
- Use `clap` derive macros in `src/cli.rs` for `inspect` subcommand and flags (`-f/--file`, `-p/--project`, `--json`, `--no-color`, `--diff`, `--fail-on`, `--watch`).
- Use `thiserror` in `src/error.rs` for typed domain errors (`ComposeFileNotFound`, `ComposeParseError`, `UnsupportedComposeFeature`, `SourceReadError`, `DockerUnavailable`, etc.).
- Exit codes:
  - `0`: Inspection completed; no `drift` or `missing` findings.
  - `1`: Inspection completed; one or more `drift` or `missing` findings.
  - `2`: CLI invocation, Compose discovery/parsing, or fatal setup error.
  - `3`: Docker Engine unavailable or inspection could not be completed.
