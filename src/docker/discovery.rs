use std::collections::HashMap;

use bollard::container::ListContainersOptions;
use bollard::Docker;

use crate::error::StateGapError;

/// Metadata for a container discovered via Docker Compose labels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredContainer {
    pub id: String,
    pub name: String,
    pub service: String,
    pub state: String,
    pub status_text: String,
}

impl DiscoveredContainer {
    /// Returns true when the container is in the `running` state.
    pub fn is_running(&self) -> bool {
        self.state.eq_ignore_ascii_case("running")
    }
}

/// Discovers all containers (running or stopped) matching the Compose project and service labels.
pub async fn discover_service_containers(
    docker: &Docker,
    project: &str,
    service: &str,
) -> Result<Vec<DiscoveredContainer>, StateGapError> {
    let mut filters = HashMap::new();
    filters.insert(
        "label".to_string(),
        vec![
            format!("com.docker.compose.project={project}"),
            format!("com.docker.compose.service={service}"),
        ],
    );

    let options = ListContainersOptions {
        all: true,
        filters,
        ..Default::default()
    };

    let summaries = docker
        .list_containers(Some(options))
        .await
        .map_err(|err| StateGapError::DockerApiError(err.to_string()))?;

    let mut containers: Vec<DiscoveredContainer> = summaries
        .into_iter()
        .map(|summary| {
            let id = summary.id.unwrap_or_default();
            let name = summary
                .names
                .and_then(|names| names.into_iter().next())
                .map(|n| n.trim_start_matches('/').to_string())
                .unwrap_or_else(|| id.chars().take(12).collect());
            let state = summary.state.unwrap_or_else(|| "unknown".to_string());
            let status_text = summary.status.unwrap_or_else(|| state.clone());

            DiscoveredContainer {
                id,
                name,
                service: service.to_string(),
                state,
                status_text,
            }
        })
        .collect();

    containers.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(containers)
}
