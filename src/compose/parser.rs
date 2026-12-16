use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use crate::error::StateGapError;

/// Subset of a Docker Compose YAML document needed for v0.1 config inspection.
#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct ComposeDocument {
    #[serde(default)]
    pub name: Option<String>,

    #[serde(default)]
    pub services: BTreeMap<String, ServiceSpec>,

    #[serde(default)]
    pub configs: BTreeMap<String, TopLevelConfig>,
}

/// Service-level fields relevant to config references.
#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct ServiceSpec {
    #[serde(default)]
    pub configs: Vec<ServiceConfigRef>,
}

/// A service-level reference to a top-level config (short or long syntax).
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(untagged)]
pub enum ServiceConfigRef {
    Short(String),
    Long(LongConfigRef),
}

/// Long-syntax service config reference.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct LongConfigRef {
    pub source: String,
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub uid: Option<String>,
    #[serde(default)]
    pub gid: Option<String>,
    #[serde(default)]
    pub mode: Option<u32>,
}

/// Top-level `configs` entry.
#[derive(Debug, Clone, Deserialize, Default, PartialEq)]
pub struct TopLevelConfig {
    #[serde(default)]
    pub file: Option<String>,

    #[serde(default)]
    pub content: Option<String>,

    #[serde(default)]
    pub external: Option<serde_yaml::Value>,

    #[serde(default)]
    pub environment: Option<String>,

    #[serde(default)]
    pub name: Option<String>,
}

/// Parses a Compose YAML string into a `ComposeDocument`.
pub fn parse_compose_str(yaml: &str, path: &Path) -> Result<ComposeDocument, StateGapError> {
    serde_yaml::from_str::<ComposeDocument>(yaml).map_err(|source| {
        StateGapError::ComposeParseError {
            path: path.to_path_buf(),
            source,
        }
    })
}

/// Reads and parses a Compose YAML file from disk.
pub fn parse_compose_file(path: &Path) -> Result<ComposeDocument, StateGapError> {
    let raw = std::fs::read_to_string(path).map_err(|source| StateGapError::ComposeReadError {
        path: path.to_path_buf(),
        source,
    })?;
    parse_compose_str(&raw, path)
}
