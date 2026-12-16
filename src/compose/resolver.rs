use std::path::{Path, PathBuf};

use crate::compose::parser::{ComposeDocument, ServiceConfigRef, TopLevelConfig};
use crate::error::StateGapError;

const DEFAULT_COMPOSE_FILENAMES: &[&str] = &[
    "compose.yaml",
    "compose.yml",
    "docker-compose.yaml",
    "docker-compose.yml",
];

/// Represents how the expected configuration content is sourced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExpectedSource {
    /// File-backed config resolved relative to the Compose project directory.
    File {
        display_source: String,
        resolved_path: PathBuf,
    },
    /// Inline `content:` config declared directly in the Compose file.
    Inline {
        display_source: String,
        content: Vec<u8>,
    },
    /// Declaration outside verified v0.1 support.
    Unsupported {
        display_source: String,
        reason: String,
    },
}

/// A resolved service-level config expectation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedConfigExpectation {
    pub service: String,
    pub config_name: String,
    pub target_path: String,
    pub source: ExpectedSource,
}

/// Discovers a Compose file from an explicit `-f` path or default filenames in `cwd`.
pub fn discover_compose_file(
    explicit: Option<&Path>,
    cwd: &Path,
) -> Result<PathBuf, StateGapError> {
    if let Some(path) = explicit {
        if path.is_file() {
            return Ok(path.to_path_buf());
        }
        return Err(StateGapError::ComposeFileNotFound(path.to_path_buf()));
    }

    for candidate in DEFAULT_COMPOSE_FILENAMES {
        let path = cwd.join(candidate);
        if path.is_file() {
            return Ok(path);
        }
    }

    Err(StateGapError::NoComposeFileDiscovered(cwd.to_path_buf()))
}

/// Discovers one or more Compose files from `-f` flags or default filenames in `cwd`.
pub fn discover_compose_files(
    explicit: &[PathBuf],
    cwd: &Path,
) -> Result<Vec<PathBuf>, StateGapError> {
    if explicit.is_empty() {
        return Ok(vec![discover_compose_file(None, cwd)?]);
    }
    let mut paths = Vec::with_capacity(explicit.len());
    for path in explicit {
        paths.push(discover_compose_file(Some(path), cwd)?);
    }
    Ok(paths)
}

/// Derives the Docker Compose project name using CLI override, `name:` field, or directory name.
pub fn derive_project_name(
    cli_override: Option<&str>,
    compose_name: Option<&str>,
    compose_dir: &Path,
) -> String {
    if let Some(override_name) = cli_override.filter(|s| !s.trim().is_empty()) {
        return sanitize_project_name(override_name);
    }
    if let Some(doc_name) = compose_name.filter(|s| !s.trim().is_empty()) {
        return sanitize_project_name(doc_name);
    }
    let dir_name = compose_dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("default");
    let sanitized = sanitize_project_name(dir_name);
    if sanitized.is_empty() {
        "default".to_string()
    } else {
        sanitized
    }
}

fn sanitize_project_name(raw: &str) -> String {
    raw.to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect()
}

/// Resolves all service config references in a `ComposeDocument` into typed expectations.
pub fn resolve_expectations(
    doc: &ComposeDocument,
    compose_dir: &Path,
) -> Vec<ResolvedConfigExpectation> {
    let mut expectations = Vec::new();

    for (service_name, service) in &doc.services {
        for config_ref in &service.configs {
            let (config_name, target_path) = match config_ref {
                ServiceConfigRef::Short(name) => (name.clone(), format!("/{name}")),
                ServiceConfigRef::Long(long) => {
                    let target = long
                        .target
                        .clone()
                        .unwrap_or_else(|| format!("/{}", long.source));
                    (long.source.clone(), target)
                }
            };

            let source = if !target_path.starts_with('/') {
                ExpectedSource::Unsupported {
                    display_source: format!("config:{config_name}"),
                    reason: format!(
                        "relative or invalid container target path '{target_path}' is not supported"
                    ),
                }
            } else if let Some(top_level) = doc.configs.get(&config_name) {
                classify_top_level_config(&config_name, top_level, compose_dir)
            } else {
                ExpectedSource::Unsupported {
                    display_source: format!("config:{config_name}"),
                    reason: format!("config '{config_name}' is not declared in top-level configs"),
                }
            };

            expectations.push(ResolvedConfigExpectation {
                service: service_name.clone(),
                config_name,
                target_path,
                source,
            });
        }
    }

    expectations
}

fn classify_top_level_config(
    config_name: &str,
    cfg: &TopLevelConfig,
    compose_dir: &Path,
) -> ExpectedSource {
    if is_truthy_external(&cfg.external) {
        return ExpectedSource::Unsupported {
            display_source: format!("config:{config_name} (external)"),
            reason: "external configs have no local source content to compare".to_string(),
        };
    }

    if cfg.environment.is_some() {
        return ExpectedSource::Unsupported {
            display_source: format!("config:{config_name} (environment)"),
            reason: "environment-backed configs are out of scope in v0.1".to_string(),
        };
    }

    match (&cfg.file, &cfg.content) {
        (Some(_), Some(_)) => ExpectedSource::Unsupported {
            display_source: format!("config:{config_name}"),
            reason: "config declares both 'file' and 'content'".to_string(),
        },
        (Some(file_rel), None) => {
            let file_path = Path::new(file_rel);
            let resolved_path = if file_path.is_absolute() {
                file_path.to_path_buf()
            } else {
                compose_dir.join(file_path)
            };
            ExpectedSource::File {
                display_source: format!("file:{file_rel}"),
                resolved_path,
            }
        }
        (None, Some(inline)) => ExpectedSource::Inline {
            display_source: format!("inline:{config_name}"),
            content: inline.as_bytes().to_vec(),
        },
        (None, None) => ExpectedSource::Unsupported {
            display_source: format!("config:{config_name}"),
            reason: "config must declare either 'file' or 'content'".to_string(),
        },
    }
}

fn is_truthy_external(external: &Option<serde_yaml::Value>) -> bool {
    match external {
        None => false,
        Some(serde_yaml::Value::Bool(b)) => *b,
        Some(serde_yaml::Value::Null) => false,
        Some(_) => true,
    }
}

/// Loads expected raw bytes for a supported source.
/// Returns `Ok(None)` for `Unsupported` sources.
pub fn load_expected_bytes(source: &ExpectedSource) -> Result<Option<Vec<u8>>, StateGapError> {
    match source {
        ExpectedSource::File { resolved_path, .. } => {
            let bytes =
                std::fs::read(resolved_path).map_err(|err| StateGapError::SourceReadError {
                    path: resolved_path.clone(),
                    source: err,
                })?;
            Ok(Some(bytes))
        }
        ExpectedSource::Inline { content, .. } => Ok(Some(content.clone())),
        ExpectedSource::Unsupported { .. } => Ok(None),
    }
}
