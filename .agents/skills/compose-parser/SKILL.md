---
name: compose-parser
description: Rules for parsing Docker Compose YAML and resolving supported config and bind-mount declarations.
---

# Compose Parser & Resolver

- Support repeated `-f/--file <PATH>` (merged in order, later wins) or default discovery (`compose.yaml`, `compose.yml`, `docker-compose.yaml`, `docker-compose.yml` in the current directory).
- Supported top-level `configs` forms:
  - `file: <path>` (resolved relative to the Compose file's parent directory; reject `..` traversal outside project root if unsafe, and canonicalize cleanly).
  - `content: <string>` (inline UTF-8 content).
- Unsupported top-level `configs` forms (`external: true`, `environment`, etc.) must be preserved as `Unsupported` rather than silently skipped or misclassified.
- Service-level `configs` references support both short syntax (`- my_config`) and long syntax (`source`, `target`).
- Default container target path for short syntax or omitted `target` is `/<config_name>` per Compose specification.
- Single-file bind mounts in service `volumes` are compared; directories and named volumes are `Unsupported`.
- Interpolate from the environment and `.env`; an unverifiable expression is `Unsupported`, and displayed sources stay un-interpolated.
