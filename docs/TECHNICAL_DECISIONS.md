# StateGap — Technical Decisions and Research Risks

## 1. Key decisions

### Native Rust CLI, not Laravel Rust

StateGap is a local systems utility. It needs filesystem access, Docker Engine communication, parsing and deterministic reporting. A web framework adds concepts and dependencies that do not help the MVP.

Use native Rust with `clap` and a modular application structure.

### Docker Engine API, not shelling out

Prefer a Docker API client for container discovery and file retrieval. This avoids depending on a shell or utilities inside the target image. It also gives structured errors.

A Docker CLI fallback may be considered later, but do not silently mix API and subprocess behavior in v0.1.

### Byte comparison first

Use exact byte comparison and SHA-256 fingerprints. Do not normalize whitespace, line endings or encoding in the first release: normalization can hide meaningful differences.

### Read-only by default

The tool reports findings and suggested commands. It never executes remediation.

### No database

The MVP is stateless. Historical snapshots can be considered only if users demonstrate a need.

## 2. Critical research questions to settle before coding

These questions are release blockers, not minor implementation details:

1. Which exact Compose config declaration forms are supported by the Compose version used in the demo?
2. Does the selected form create a readable target file in a local non-Swarm container?
3. Does editing the source and running `docker compose up -d` leave the old target in place for that form?
4. Does `docker compose restart` behave differently from container recreation?
5. Can the Docker Engine archive API read the target path reliably, including paths with spaces and symlinks?
6. How are relative source paths resolved when a Compose file is in a subdirectory?
7. How are project/service labels applied when project names are overridden?
8. What should happen when multiple containers implement one service?
9. Can the tool distinguish an absent target from an inaccessible target?
10. Which Windows, macOS and Linux Docker connection modes are practical to support?

## 3. Product claims to avoid

Do not claim:
- “Detects all Docker configuration drift.”
- “Works with every Compose config, secret, mount and environment variable.”
- “Detects changes Docker itself cannot detect.”
- “Guarantees that an application has loaded the file.”
- “Proves the application is using the inspected configuration.”

The tool can verify bytes at an observed path. It cannot prove that a process has reloaded the file or is actively using it.

## 4. Known limitations

- A file inside a container may differ from the source for reasons unrelated to stale Compose configuration.
- A process may cache configuration in memory even when the file matches.
- Permissions can prevent inspection.
- A container may be recreated between discovery and inspection.
- A target path may be a symlink or directory.
- Compose implementations and Engine versions may differ.
- A partial parser may not support all Compose YAML features, interpolation rules, profiles or merge behavior.

Report uncertainty explicitly rather than making a confident but incorrect classification.

## 5. Competitor differentiation

StateGap should not position itself as another general Docker manager, YAML linter or Compose validator.

Its intended narrow workflow is:

**Resolve a supported Compose config declaration → identify the live container target → read observed target bytes → compare against the declared source → explain the result.**

Before publishing a uniqueness claim, inspect the current source code and issue trackers of overlapping tools. Search for:
- Compose config source-to-runtime verification;
- file-backed and inline config comparisons;
- runtime target reads;
- behavior after source changes without container recreation.

Treat “not found in our initial search” as an unverified gap, not proof that no competitor implements it.

## 6. Definition of a trustworthy result

- `match` means both source and runtime bytes were read and are equal.
- `drift` means both were read and are unequal.
- `missing` means the target was successfully checked and does not exist.
- `unavailable` means the runtime state prevented a reliable check.
- `unsupported` means the declaration is outside the verified feature set.

A trustworthy `unsupported` is better than an incorrect `match`.
