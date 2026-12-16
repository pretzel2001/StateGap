---
name: drift-comparison
description: Rules for SHA-256 fingerprinting, byte-exact comparison, and finding classification.
---

# Drift Comparison

- Compute exact SHA-256 digests of raw bytes without whitespace or line-ending normalization.
- Never include raw configuration bytes in terminal or JSON output, except the opt-in terminal-only `--diff`.
- Statuses:
  - `match`: both source and runtime bytes were read and are identical.
  - `drift`: both source and runtime bytes were read and differ.
  - `missing`: container was running and checked, but the target path does not exist.
  - `unavailable`: container is missing, stopped, or runtime target could not be read (e.g., permission/API error).
  - `unsupported`: Compose config declaration or target form is outside verified v0.1 support.
