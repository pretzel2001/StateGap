use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use crate::error::StateGapError;

/// Subset of a Docker Compose YAML document needed for config inspection.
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
    #[serde(default)]
    pub volumes: Vec<serde_yaml::Value>,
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

/// Merges multiple parsed `ComposeDocument`s in order, where later documents override earlier ones.
pub fn merge_compose_documents(docs: Vec<ComposeDocument>) -> ComposeDocument {
    let mut merged = ComposeDocument::default();

    for doc in docs {
        if doc.name.is_some() {
            merged.name = doc.name;
        }
        for (cfg_name, cfg_spec) in doc.configs {
            merged.configs.insert(cfg_name, cfg_spec);
        }
        for (svc_name, svc_spec) in doc.services {
            let entry = merged.services.entry(svc_name).or_default();
            for volume in svc_spec.volumes {
                let target = volume_parts(&volume).map(|(_, _, target)| target);
                entry.volumes.retain(|existing| {
                    target.is_none() || volume_parts(existing).map(|(_, _, t)| t) != target
                });
                entry.volumes.push(volume);
            }
            for cfg_ref in svc_spec.configs {
                let target_key = ref_target_key(&cfg_ref);
                if let Some(pos) = entry
                    .configs
                    .iter()
                    .position(|existing| ref_target_key(existing) == target_key)
                {
                    entry.configs[pos] = cfg_ref;
                } else {
                    entry.configs.push(cfg_ref);
                }
            }
        }
    }

    merged
}

fn ref_target_key(cfg_ref: &ServiceConfigRef) -> String {
    match cfg_ref {
        ServiceConfigRef::Short(name) => format!("/{name}"),
        ServiceConfigRef::Long(long) => long
            .target
            .clone()
            .unwrap_or_else(|| format!("/{}", long.source)),
    }
}

/// Splits a volume entry into `(type, source, target)`, still un-interpolated.
/// `type` is empty for short syntax; `None` means there is no source to compare.
pub fn volume_parts(volume: &serde_yaml::Value) -> Option<(String, String, String)> {
    if let Some(short) = volume.as_str() {
        let mut parts = Vec::new();
        let (mut start, mut depth) = (0, 0usize);
        for (i, c) in short.char_indices() {
            match c {
                '{' => depth += 1,
                '}' => depth = depth.saturating_sub(1),
                // A lone leading letter before ':' is a Windows drive, not a separator.
                ':' if depth == 0
                    && !(i == start + 1
                        && short[start..].starts_with(|c: char| c.is_ascii_alphabetic())
                        && short[i + 1..].starts_with(['\\', '/'])) =>
                {
                    parts.push(&short[start..i]);
                    start = i + 1;
                }
                _ => {}
            }
        }
        parts.push(&short[start..]);
        return match parts[..] {
            [source, target, ..] => Some((String::new(), source.into(), target.into())),
            _ => None,
        };
    }
    let field = |key: &str| volume.get(key).and_then(|v| v.as_str()).map(str::to_string);
    Some((field("type")?, field("source")?, field("target")?))
}
