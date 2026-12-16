use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::compose::parser::{volume_parts, ComposeDocument, ServiceConfigRef, TopLevelConfig};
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

/// Loads `.env` from the project directory; a missing or unreadable file yields no variables.
/// shortcut: no multi-line values or escape sequences; add a dotenv parser if anyone needs them.
pub fn load_dotenv_file(compose_dir: &Path) -> HashMap<String, String> {
    let raw = std::fs::read_to_string(compose_dir.join(".env")).unwrap_or_default();
    let mut vars = HashMap::new();

    for line in raw.lines() {
        let line = line.trim();
        let line = line.strip_prefix("export ").unwrap_or(line);
        let Some((key, val)) = line.split_once('=') else {
            continue;
        };
        let (key, val) = (key.trim(), val.trim());
        if key.is_empty() || key.starts_with('#') {
            continue;
        }
        // Single-quoted values are literal; the others may reference earlier variables.
        let value = match val.chars().next() {
            Some(q @ ('\'' | '"')) if val[1..].contains(q) => {
                let inner = &val[1..1 + val[1..].find(q).unwrap_or_default()];
                if q == '\'' {
                    inner.to_string()
                } else {
                    interpolate_vars(inner, &vars).unwrap_or_else(|_| inner.to_string())
                }
            }
            _ => {
                let bare = val.split(" #").next().unwrap_or_default().trim_end();
                interpolate_vars(bare, &vars).unwrap_or_else(|_| bare.to_string())
            }
        };
        vars.insert(key.to_string(), value);
    }

    vars
}

/// Expands Compose interpolation (`$VAR`, `${VAR}`, `:-` `-` `:?` `?` `:+` `+`, `$$`).
/// The process environment wins over `.env`. Errors name the variable, never a value.
pub fn interpolate_vars(input: &str, vars: &HashMap<String, String>) -> Result<String, String> {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;

    while let Some(pos) = rest.find('$') {
        out.push_str(&rest[..pos]);
        rest = &rest[pos + 1..];
        if let Some(after) = rest.strip_prefix('$') {
            out.push('$');
            rest = after;
        } else if let Some(after) = rest.strip_prefix('{') {
            let mut depth = 0usize;
            let end = after
                .char_indices()
                .find(|&(_, c)| {
                    let closes = c == '}' && depth == 0;
                    match c {
                        '{' => depth += 1,
                        '}' => depth = depth.saturating_sub(1),
                        _ => {}
                    }
                    closes
                })
                .map(|(i, _)| i)
                .ok_or("unterminated '${' in interpolation")?;
            out.push_str(&expand(&after[..end], vars)?);
            rest = &after[end + 1..];
        } else {
            let len = name_len(rest);
            if len == 0 {
                out.push('$');
            } else {
                out.push_str(&lookup_var(&rest[..len], vars).unwrap_or_default());
                rest = &rest[len..];
            }
        }
    }

    out.push_str(rest);
    Ok(out)
}

fn expand(expr: &str, vars: &HashMap<String, String>) -> Result<String, String> {
    let (name, op) = expr.split_at(name_len(expr));
    let unsupported = || "unsupported interpolation expression".to_string();
    if name.is_empty() {
        return Err(unsupported());
    }
    let value = lookup_var(name, vars);
    if op.is_empty() {
        return Ok(value.unwrap_or_default());
    }

    let (non_empty, op) = match op.strip_prefix(':') {
        Some(op) => (true, op),
        None => (false, op),
    };
    let value = value.filter(|v| !non_empty || !v.is_empty());
    let mut chars = op.chars();
    match (chars.next(), value) {
        (Some('-' | '?'), Some(value)) => Ok(value),
        (Some('-'), None) => interpolate_vars(chars.as_str(), vars),
        (Some('?'), None) => Err(format!("required variable '{name}' is not set")),
        (Some('+'), Some(_)) => interpolate_vars(chars.as_str(), vars),
        (Some('+'), None) => Ok(String::new()),
        _ => Err(unsupported()),
    }
}

fn name_len(s: &str) -> usize {
    if s.starts_with(|c: char| c.is_ascii_digit()) {
        return 0;
    }
    s.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(s.len())
}

fn lookup_var(name: &str, vars: &HashMap<String, String>) -> Option<String> {
    std::env::var(name).ok().or_else(|| vars.get(name).cloned())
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
    resolve_expectations_with_env(doc, compose_dir, &HashMap::new())
}

/// Like `resolve_expectations`, interpolating with `.env` variables as well as the environment.
pub fn resolve_expectations_with_env(
    doc: &ComposeDocument,
    compose_dir: &Path,
    env_vars: &HashMap<String, String>,
) -> Vec<ResolvedConfigExpectation> {
    let mut expectations = Vec::new();

    for (service_name, service) in &doc.services {
        for config_ref in &service.configs {
            let (config_name, raw_target) = match config_ref {
                ServiceConfigRef::Short(name) => (name.clone(), format!("/{name}")),
                ServiceConfigRef::Long(long) => {
                    let target = long
                        .target
                        .clone()
                        .unwrap_or_else(|| format!("/{}", long.source));
                    (long.source.clone(), target)
                }
            };
            let target = interpolate_vars(&raw_target, env_vars);
            let target_error = target.as_ref().err().cloned();
            let target_path = target.unwrap_or(raw_target);

            let source = if let Some(reason) = target_error {
                ExpectedSource::Unsupported {
                    display_source: format!("config:{config_name}"),
                    reason,
                }
            } else if !target_path.starts_with('/') {
                ExpectedSource::Unsupported {
                    display_source: format!("config:{config_name}"),
                    reason: format!(
                        "relative or invalid container target path '{target_path}' is not supported"
                    ),
                }
            } else if let Some(top_level) = doc.configs.get(&config_name) {
                classify_top_level_config(&config_name, top_level, compose_dir, env_vars)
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

        for volume in &service.volumes {
            expectations.extend(volume_expectation(
                service_name,
                volume,
                compose_dir,
                env_vars,
            ));
        }
    }

    expectations
}

/// Single-file bind mounts are compared; other host sources are reported as unsupported.
fn volume_expectation(
    service: &str,
    volume: &serde_yaml::Value,
    compose_dir: &Path,
    env_vars: &HashMap<String, String>,
) -> Option<ResolvedConfigExpectation> {
    let (kind, raw_source, raw_target) = volume_parts(volume)?;
    let display_source = format!("volume:{raw_source}");
    let unsupported = |reason: String| ExpectedSource::Unsupported {
        display_source: display_source.clone(),
        reason,
    };

    let (target_path, source) = match (
        interpolate_vars(&raw_source, env_vars),
        interpolate_vars(&raw_target, env_vars),
    ) {
        (Ok(source), Ok(target)) => {
            let is_path =
                source.starts_with(['.', '/', '~', '\\']) || source.get(1..2) == Some(":");
            let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
            let path = match (source.strip_prefix('~'), home) {
                (Some(rest), Some(home)) => {
                    PathBuf::from(home).join(rest.trim_start_matches(['/', '\\']))
                }
                _ => compose_dir.join(&source),
            };
            let resolved = if kind == "volume" || (kind.is_empty() && !is_path) {
                unsupported("named volumes have no local source to compare".to_string())
            } else if !(kind.is_empty() || kind == "bind") {
                return None;
            } else if path.is_file() {
                ExpectedSource::File {
                    display_source: display_source.clone(),
                    resolved_path: path,
                }
            } else {
                unsupported("bind source is not a readable single file on this host".to_string())
            };
            (target, resolved)
        }
        (Err(reason), _) | (_, Err(reason)) => (raw_target.clone(), unsupported(reason)),
    };

    Some(ResolvedConfigExpectation {
        service: service.to_string(),
        config_name: "volume".to_string(),
        target_path,
        source,
    })
}

fn classify_top_level_config(
    config_name: &str,
    cfg: &TopLevelConfig,
    compose_dir: &Path,
    env_vars: &HashMap<String, String>,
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
        (Some(file_raw), None) => {
            let file_rel = match interpolate_vars(file_raw, env_vars) {
                Ok(path) => path,
                Err(reason) => {
                    return ExpectedSource::Unsupported {
                        display_source: format!("file:{file_raw}"),
                        reason,
                    }
                }
            };
            let file_path = Path::new(&file_rel);
            let resolved_path = if file_path.is_absolute() {
                file_path.to_path_buf()
            } else {
                compose_dir.join(file_path)
            };
            ExpectedSource::File {
                display_source: format!("file:{file_raw}"),
                resolved_path,
            }
        }
        (None, Some(inline)) => match interpolate_vars(inline, env_vars) {
            Ok(content) => ExpectedSource::Inline {
                display_source: format!("inline:{config_name}"),
                content: content.into_bytes(),
            },
            Err(reason) => ExpectedSource::Unsupported {
                display_source: format!("inline:{config_name}"),
                reason,
            },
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
