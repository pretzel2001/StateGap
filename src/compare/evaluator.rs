use std::fmt::Write as _;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use similar::TextDiff;

use crate::cli::FailOnPolicy;
use crate::docker::RuntimeReadOutcome;

/// Classification of a single config-to-container inspection check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingStatus {
    Match,
    Drift,
    Missing,
    Unavailable,
    Unsupported,
}

impl FindingStatus {
    pub fn as_label(self) -> &'static str {
        match self {
            Self::Match => "MATCH",
            Self::Drift => "DRIFT",
            Self::Missing => "MISSING",
            Self::Unavailable => "UNAVAILABLE",
            Self::Unsupported => "UNSUPPORTED",
        }
    }
}

/// Structured inspection finding for one service/container/config target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    pub project: String,
    pub service: String,
    pub container_id: Option<String>,
    pub container_name: Option<String>,
    pub source: String,
    pub target: String,
    pub status: FindingStatus,
    pub expected_sha256: Option<String>,
    pub observed_sha256: Option<String>,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guidance: Option<String>,
    /// Opt-in terminal-only diff; never serialized to JSON.
    #[serde(skip)]
    pub diff: Option<String>,
}

/// Aggregate counts across all findings in an inspection run.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InspectionSummary {
    pub total: usize,
    pub matches: usize,
    pub drift: usize,
    pub missing: usize,
    pub unavailable: usize,
    pub unsupported: usize,
}

impl InspectionSummary {
    pub fn from_findings(findings: &[Finding]) -> Self {
        let mut summary = Self {
            total: findings.len(),
            ..Default::default()
        };
        for finding in findings {
            match finding.status {
                FindingStatus::Match => summary.matches += 1,
                FindingStatus::Drift => summary.drift += 1,
                FindingStatus::Missing => summary.missing += 1,
                FindingStatus::Unavailable => summary.unavailable += 1,
                FindingStatus::Unsupported => summary.unsupported += 1,
            }
        }
        summary
    }
}

/// Complete inspection report emitted to terminal or JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InspectionReport {
    pub project: String,
    pub compose_file: String,
    pub findings: Vec<Finding>,
    pub summary: InspectionSummary,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remediation_command: Option<String>,
}

impl InspectionReport {
    pub fn new(project: String, compose_file: String, findings: Vec<Finding>) -> Self {
        let summary = InspectionSummary::from_findings(&findings);
        Self {
            project,
            compose_file,
            findings,
            summary,
            remediation_command: None,
        }
    }

    /// Exit code policy (default `FailOnPolicy::Drift`):
    /// - `1` if one or more `drift` or `missing` findings exist
    /// - `0` otherwise
    pub fn exit_code(&self) -> i32 {
        self.exit_code_with_policy(FailOnPolicy::Drift)
    }

    /// Exit code under the requested `FailOnPolicy`.
    pub fn exit_code_with_policy(&self, policy: FailOnPolicy) -> i32 {
        let has_drift_or_missing = self.summary.drift > 0 || self.summary.missing > 0;
        let has_unavailable = self.summary.unavailable > 0;
        match policy {
            FailOnPolicy::Drift => i32::from(has_drift_or_missing),
            FailOnPolicy::Unavailable => i32::from(has_drift_or_missing || has_unavailable),
        }
    }
}

/// Computes lowercase hex SHA-256 digest of raw bytes without normalization.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}

/// Computes the opt-in unified diff from observed (container) to expected (source) text.
/// Control characters are escaped so file contents cannot drive the terminal.
pub fn compute_line_diff(expected: &[u8], observed: &[u8]) -> String {
    let (Ok(expected), Ok(observed)) =
        (std::str::from_utf8(expected), std::str::from_utf8(observed))
    else {
        return format!(
            "<binary content differs: expected {} bytes, observed {} bytes>",
            expected.len(),
            observed.len()
        );
    };

    let diff = TextDiff::from_lines(observed, expected)
        .unified_diff()
        .header("observed", "expected")
        .to_string();
    let mut out = String::with_capacity(diff.len());
    for c in diff.chars() {
        if c.is_control() && c != '\n' && c != '\t' {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }
    out.trim_end().to_string()
}

/// Evaluates expected source bytes against a runtime container read outcome without diff output.
#[allow(clippy::too_many_arguments)]
pub fn evaluate_runtime_result(
    project: &str,
    service: &str,
    container_id: &str,
    container_name: &str,
    source: &str,
    target: &str,
    expected_bytes: &[u8],
    outcome: RuntimeReadOutcome,
) -> Finding {
    evaluate_runtime_result_with_diff(
        project,
        service,
        container_id,
        container_name,
        source,
        target,
        expected_bytes,
        outcome,
        false,
    )
}

/// Evaluates expected source bytes against a runtime container read outcome, optionally computing diff.
#[allow(clippy::too_many_arguments)]
pub fn evaluate_runtime_result_with_diff(
    project: &str,
    service: &str,
    container_id: &str,
    container_name: &str,
    source: &str,
    target: &str,
    expected_bytes: &[u8],
    outcome: RuntimeReadOutcome,
    include_diff: bool,
) -> Finding {
    let expected_hash = sha256_hex(expected_bytes);

    match outcome {
        RuntimeReadOutcome::Found(observed_bytes) => {
            let observed_hash = sha256_hex(&observed_bytes);
            if expected_bytes == observed_bytes.as_slice() {
                Finding {
                    project: project.to_string(),
                    service: service.to_string(),
                    container_id: Some(container_id.to_string()),
                    container_name: Some(container_name.to_string()),
                    source: source.to_string(),
                    target: target.to_string(),
                    status: FindingStatus::Match,
                    expected_sha256: Some(expected_hash),
                    observed_sha256: Some(observed_hash),
                    message: "Runtime target bytes match the declared Compose source.".to_string(),
                    guidance: None,
                    diff: None,
                }
            } else {
                let diff = if include_diff {
                    Some(compute_line_diff(expected_bytes, &observed_bytes))
                } else {
                    None
                };
                Finding {
                    project: project.to_string(),
                    service: service.to_string(),
                    container_id: Some(container_id.to_string()),
                    container_name: Some(container_name.to_string()),
                    source: source.to_string(),
                    target: target.to_string(),
                    status: FindingStatus::Drift,
                    expected_sha256: Some(expected_hash),
                    observed_sha256: Some(observed_hash),
                    message: "Runtime target bytes differ from the declared Compose source."
                        .to_string(),
                    guidance: Some(format!(
                        "Recreate the '{service}' container (e.g. `docker compose up -d --force-recreate {service}`) to apply the updated config."
                    )),
                    diff,
                }
            }
        }
        RuntimeReadOutcome::Missing => Finding {
            project: project.to_string(),
            service: service.to_string(),
            container_id: Some(container_id.to_string()),
            container_name: Some(container_name.to_string()),
            source: source.to_string(),
            target: target.to_string(),
            status: FindingStatus::Missing,
            expected_sha256: Some(expected_hash),
            observed_sha256: None,
            message: format!("Expected target '{target}' does not exist inside the container."),
            guidance: Some(format!(
                "Verify the config mount in Compose and recreate '{service}' (`docker compose up -d {service}`)."
            )),
            diff: None,
        },
        RuntimeReadOutcome::Unavailable { reason } => Finding {
            project: project.to_string(),
            service: service.to_string(),
            container_id: Some(container_id.to_string()),
            container_name: Some(container_name.to_string()),
            source: source.to_string(),
            target: target.to_string(),
            status: FindingStatus::Unavailable,
            expected_sha256: Some(expected_hash),
            observed_sha256: None,
            message: reason,
            guidance: Some(
                "Check container permissions or inspect the target path manually.".to_string(),
            ),
            diff: None,
        },
    }
}

/// Creates an `Unsupported` finding for Compose declarations outside supported scope.
pub fn unsupported_finding(
    project: &str,
    service: &str,
    container_id: Option<&str>,
    container_name: Option<&str>,
    source: &str,
    target: &str,
    reason: &str,
) -> Finding {
    Finding {
        project: project.to_string(),
        service: service.to_string(),
        container_id: container_id.map(ToString::to_string),
        container_name: container_name.map(ToString::to_string),
        source: source.to_string(),
        target: target.to_string(),
        status: FindingStatus::Unsupported,
        expected_sha256: None,
        observed_sha256: None,
        message: reason.to_string(),
        guidance: Some(
            "Only local `file:` and inline `content:` Compose configs are supported.".to_string(),
        ),
        diff: None,
    }
}

/// Creates an `Unavailable` finding when a container is missing or not running.
#[allow(clippy::too_many_arguments)]
pub fn unavailable_container_finding(
    project: &str,
    service: &str,
    container_id: Option<&str>,
    container_name: Option<&str>,
    source: &str,
    target: &str,
    expected_sha256: Option<String>,
    message: String,
    guidance: Option<String>,
) -> Finding {
    Finding {
        project: project.to_string(),
        service: service.to_string(),
        container_id: container_id.map(ToString::to_string),
        container_name: container_name.map(ToString::to_string),
        source: source.to_string(),
        target: target.to_string(),
        status: FindingStatus::Unavailable,
        expected_sha256,
        observed_sha256: None,
        message,
        guidance,
        diff: None,
    }
}

/// Builds a deduplicated `docker compose up -d --force-recreate` command
/// for services with `drift` or `missing` findings.
pub fn build_remediation_command(
    compose_files: &[std::path::PathBuf],
    project: Option<&str>,
    findings: &[Finding],
) -> Option<String> {
    let mut services = Vec::new();
    for finding in findings {
        if matches!(
            finding.status,
            FindingStatus::Drift | FindingStatus::Missing
        ) && !services.iter().any(|s: &String| s == &finding.service)
        {
            services.push(finding.service.clone());
        }
    }

    if services.is_empty() {
        return None;
    }

    let mut parts = vec!["docker".to_string(), "compose".to_string()];
    for file in compose_files {
        parts.push("-f".to_string());
        parts.push(shell_quote(&file.display().to_string()));
    }
    if let Some(proj) = project {
        parts.push("-p".to_string());
        parts.push(shell_quote(proj));
    }
    parts.push("up".to_string());
    parts.push("-d".to_string());
    parts.push("--force-recreate".to_string());
    parts.extend(services.into_iter().map(|s| shell_quote(&s)));

    Some(parts.join(" "))
}

fn shell_quote(arg: &str) -> String {
    if arg.is_empty()
        || arg.bytes().any(|b| {
            !matches!(
                b,
                b'a'..=b'z'
                    | b'A'..=b'Z'
                    | b'0'..=b'9'
                    | b'-'
                    | b'_'
                    | b'.'
                    | b'/'
                    | b'\\'
                    | b':'
            )
        })
    {
        format!("'{}'", arg.replace('\'', "'\\''"))
    } else {
        arg.to_string()
    }
}
