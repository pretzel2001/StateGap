---
name: docker-inspection
description: Rules for Docker Engine API connection, Compose container discovery, and read-only file retrieval.
---

# Docker Inspection

- Connect to the local Docker Engine via `bollard::Docker::connect_with_defaults()` (honors `DOCKER_HOST`).
- Discover containers strictly via Compose labels (`com.docker.compose.project` and `com.docker.compose.service`). Never guess from container names alone.
- Inspect each matching container separately (supports multiple replicas).
- If a container is not running, do not attempt archive retrieval; classify its targets as `unavailable`.
- Read target files via Docker Engine's `download_from_container` (`/containers/{id}/archive`) API — never `docker exec` or shell commands.
- Parse the returned tar stream safely in memory, handling regular files, symlinks, and missing paths (`404`) distinctly.
