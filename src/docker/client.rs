use bollard::Docker;

use crate::error::StateGapError;

/// Connects to `DOCKER_HOST` (unix, npipe, tcp, TLS) or the local socket/pipe,
/// and verifies connectivity with a read-only ping.
pub async fn connect_local_docker() -> Result<Docker, StateGapError> {
    let docker = Docker::connect_with_defaults()
        .map_err(|err| StateGapError::DockerUnavailable(err.to_string()))?;

    docker
        .ping()
        .await
        .map_err(|err| StateGapError::DockerUnavailable(err.to_string()))?;

    Ok(docker)
}
