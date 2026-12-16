use std::path::PathBuf;
use thiserror::Error;

/// Domain and application errors for StateGap.
#[derive(Debug, Error)]
pub enum StateGapError {
    #[error("compose file not found: {0}")]
    ComposeFileNotFound(PathBuf),

    #[error(
        "no compose file found in {0} (checked compose.yaml, compose.yml, docker-compose.yaml, docker-compose.yml)"
    )]
    NoComposeFileDiscovered(PathBuf),

    #[error("failed to read compose file {path}: {source}")]
    ComposeReadError {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("failed to parse compose YAML in {path}: {source}")]
    ComposeParseError {
        path: PathBuf,
        #[source]
        source: serde_yaml::Error,
    },

    #[error("unsupported compose feature: {0}")]
    UnsupportedComposeFeature(String),

    #[error("failed to read source file {path}: {source}")]
    SourceReadError {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("docker engine unavailable: {0}")]
    DockerUnavailable(String),

    #[error("docker API error: {0}")]
    DockerApiError(String),
}

impl StateGapError {
    /// Returns the documented process exit code for this error.
    pub fn exit_code(&self) -> i32 {
        match self {
            Self::DockerUnavailable(_) | Self::DockerApiError(_) => 3,
            Self::ComposeFileNotFound(_)
            | Self::NoComposeFileDiscovered(_)
            | Self::ComposeReadError { .. }
            | Self::ComposeParseError { .. }
            | Self::UnsupportedComposeFeature(_)
            | Self::SourceReadError { .. } => 2,
        }
    }
}
