# StateGap — Agent Guidelines

StateGap is a read-only local Rust CLI that checks whether supported Docker Compose `configs` declarations match the corresponding files observed inside running local containers.

## Core Principles

1. **Read-only always:** Never create, modify, restart, recreate, or exec into containers, and never modify Compose or config files.
2. **Trustworthy classifications:** Only report `match` or `drift` when both source and runtime bytes were read. Classify absent targets as `missing`, stopped/inaccessible containers as `unavailable`, and unverified Compose forms as `unsupported`.
3. **No raw config leakage:** Never print or log raw configuration file contents in terminal output, JSON output, or error messages. Report SHA-256 fingerprints instead. The only exception is the opt-in `inspect --diff` terminal output.
4. **Testability:** Keep Compose parsing, target resolution, byte comparison, and output formatting pure and unit-testable without Docker.
5. **Project skills:** Consult `.agents/skills/*/SKILL.md` for module-specific conventions before modifying code.

## Verification Commands

```bash
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
```
