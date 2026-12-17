use std::path::PathBuf;

use assert_cmd::Command;
use predicates::prelude::*;
use stategap::cli::FailOnPolicy;
use stategap::compare::{
    build_remediation_command, compute_line_diff, evaluate_runtime_result, sha256_hex,
    unavailable_container_finding, unsupported_finding, FindingStatus, InspectionReport,
};
use stategap::docker::{extract_file_from_tar, resolve_container_symlink, RuntimeReadOutcome};
use stategap::output::{render_json, render_terminal_with_color};
use tar::{Builder, EntryType, Header};
use tempfile::TempDir;

#[test]
fn sha256_is_deterministic_and_byte_exact() {
    let a = b"key=value\n";
    let b = b"key=value\r\n";
    assert_eq!(sha256_hex(a), sha256_hex(a));
    assert_ne!(sha256_hex(a), sha256_hex(b));
}

#[test]
fn detects_subtle_whitespace_and_crlf_drift() {
    let expected = b"port=8080\n";
    let crlf = evaluate_runtime_result(
        "proj",
        "api",
        "abcdef1234567890",
        "proj-api-1",
        "file:./app.env",
        "/app.env",
        expected,
        RuntimeReadOutcome::Found(b"port=8080\r\n".to_vec()),
    );
    assert_eq!(crlf.status, FindingStatus::Drift);

    let trailing_space = evaluate_runtime_result(
        "proj",
        "api",
        "abcdef1234567890",
        "proj-api-1",
        "file:./app.env",
        "/app.env",
        expected,
        RuntimeReadOutcome::Found(b"port=8080 \n".to_vec()),
    );
    assert_eq!(trailing_space.status, FindingStatus::Drift);

    let empty_observed = evaluate_runtime_result(
        "proj",
        "api",
        "abcdef1234567890",
        "proj-api-1",
        "file:./app.env",
        "/app.env",
        expected,
        RuntimeReadOutcome::Found(Vec::new()),
    );
    assert_eq!(empty_observed.status, FindingStatus::Drift);
}

#[test]
fn evaluates_match_drift_missing_and_unavailable() {
    let expected = b"secret_free_config=1\n";

    let matched = evaluate_runtime_result(
        "proj",
        "api",
        "abcdef1234567890",
        "proj-api-1",
        "file:./cfg.env",
        "/etc/cfg.env",
        expected,
        RuntimeReadOutcome::Found(expected.to_vec()),
    );
    assert_eq!(matched.status, FindingStatus::Match);
    assert_eq!(matched.expected_sha256, matched.observed_sha256);

    let drifted = evaluate_runtime_result(
        "proj",
        "api",
        "abcdef1234567890",
        "proj-api-1",
        "file:./cfg.env",
        "/etc/cfg.env",
        expected,
        RuntimeReadOutcome::Found(b"secret_free_config=2\n".to_vec()),
    );
    assert_eq!(drifted.status, FindingStatus::Drift);
    assert_ne!(drifted.expected_sha256, drifted.observed_sha256);

    let missing = evaluate_runtime_result(
        "proj",
        "api",
        "abcdef1234567890",
        "proj-api-1",
        "file:./cfg.env",
        "/etc/cfg.env",
        expected,
        RuntimeReadOutcome::Missing,
    );
    assert_eq!(missing.status, FindingStatus::Missing);
    assert!(missing.observed_sha256.is_none());

    let unavailable = evaluate_runtime_result(
        "proj",
        "api",
        "abcdef1234567890",
        "proj-api-1",
        "file:./cfg.env",
        "/etc/cfg.env",
        expected,
        RuntimeReadOutcome::Unavailable {
            reason: "permission denied".to_string(),
        },
    );
    assert_eq!(unavailable.status, FindingStatus::Unavailable);
}

#[test]
fn exit_codes_and_outputs_never_leak_raw_config() {
    let secret_like_payload = b"DO_NOT_LEAK_THIS_RAW_CONTENT_12345";
    let finding = evaluate_runtime_result(
        "proj",
        "api",
        "abcdef1234567890",
        "proj-api-1",
        "file:./cfg.txt",
        "/etc/cfg.txt",
        secret_like_payload,
        RuntimeReadOutcome::Found(b"DIFFERENT_CONTENT".to_vec()),
    );

    let report = InspectionReport::new(
        "proj".to_string(),
        "compose.yaml".to_string(),
        vec![finding],
    );
    assert_eq!(report.exit_code(), 1);

    let json = render_json(&report).expect("json renders");
    assert!(!json.contains("DO_NOT_LEAK_THIS_RAW_CONTENT_12345"));
    assert!(!json.contains("DIFFERENT_CONTENT"));

    let term = render_terminal_with_color(&report, false);
    assert!(!term.contains("DO_NOT_LEAK_THIS_RAW_CONTENT_12345"));
    assert!(term.contains("DRIFT"));

    let ok_report = InspectionReport::new(
        "proj".to_string(),
        "compose.yaml".to_string(),
        vec![unsupported_finding(
            "proj",
            "api",
            None,
            None,
            "config:ext",
            "/ext",
            "external",
        )],
    );
    assert_eq!(ok_report.exit_code(), 0);
}

#[test]
fn extracts_regular_file_from_docker_tar_archive() {
    let payload = b"hello tar world\n";
    let mut builder = Builder::new(Vec::new());
    let mut header = Header::new_gnu();
    header.set_size(payload.len() as u64);
    header.set_mode(0o644);
    header.set_cksum();
    builder
        .append_data(&mut header, "config.json", &payload[..])
        .unwrap();
    let tar_bytes = builder.into_inner().unwrap();

    let outcome = extract_file_from_tar(&tar_bytes);
    assert_eq!(outcome, RuntimeReadOutcome::Found(payload.to_vec()));
}

#[test]
fn tar_reader_rejects_symlink_directory_and_empty_archive() {
    // Symlink entry -> Unavailable
    let mut sym_builder = Builder::new(Vec::new());
    let mut sym_header = Header::new_gnu();
    sym_header.set_entry_type(EntryType::Symlink);
    sym_header.set_size(0);
    sym_header.set_mode(0o777);
    sym_header.set_cksum();
    sym_builder
        .append_link(&mut sym_header, "link.txt", "/etc/other.txt")
        .unwrap();
    let sym_tar = sym_builder.into_inner().unwrap();
    assert!(matches!(
        extract_file_from_tar(&sym_tar),
        RuntimeReadOutcome::Unavailable { .. }
    ));

    // Directory entry -> Unavailable
    let mut dir_builder = Builder::new(Vec::new());
    let mut dir_header = Header::new_gnu();
    dir_header.set_entry_type(EntryType::Directory);
    dir_header.set_size(0);
    dir_header.set_mode(0o755);
    dir_header.set_cksum();
    dir_builder
        .append_data(&mut dir_header, "conf.d/", &[][..])
        .unwrap();
    let dir_tar = dir_builder.into_inner().unwrap();
    assert!(matches!(
        extract_file_from_tar(&dir_tar),
        RuntimeReadOutcome::Unavailable { .. }
    ));

    // Empty tar archive -> Missing
    let empty_tar = Builder::new(Vec::new()).into_inner().unwrap();
    assert_eq!(
        extract_file_from_tar(&empty_tar),
        RuntimeReadOutcome::Missing
    );
}

#[test]
fn cli_exits_2_on_missing_or_invalid_compose_file() {
    let dir = TempDir::new().unwrap();
    let missing_path = dir.path().join("missing.yaml");

    Command::cargo_bin("stategap")
        .unwrap()
        .args(["inspect", "-f", missing_path.to_str().unwrap()])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("compose file not found"));

    let bad_path = dir.path().join("bad.yaml");
    std::fs::write(&bad_path, "services:\n  api: [broken\n").unwrap();

    Command::cargo_bin("stategap")
        .unwrap()
        .args(["inspect", "-f", bad_path.to_str().unwrap()])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("failed to parse compose YAML"));
}

#[test]
fn sample_report_fixture_deserializes() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("expected")
        .join("sample-report.json");
    let raw = std::fs::read_to_string(path).unwrap();
    let parsed: InspectionReport = serde_json::from_str(&raw).unwrap();
    assert_eq!(parsed.summary.matches, 1);
    assert_eq!(parsed.exit_code(), 0);
}

#[test]
fn diff_is_unified_and_escapes_control_characters() {
    let diff = compute_line_diff(b"a\nnew\nc\n", b"a\n\x1b[2Jold\r\nc\n");
    assert!(diff.contains("--- observed"), "{diff}");
    assert!(diff.contains("-\\u{1b}[2Jold\\r"), "{diff}");
    assert!(diff.contains("+new"), "{diff}");
    assert!(!diff.contains('\x1b'));
}

#[test]
fn fail_on_unavailable_changes_only_the_exit_code_for_unavailable() {
    let finding =
        unavailable_container_finding("p", "s", None, None, "file:a", "/a", None, "x".into(), None);
    let report = InspectionReport::new("p".into(), "c".into(), vec![finding]);
    assert_eq!(report.exit_code_with_policy(FailOnPolicy::Drift), 0);
    assert_eq!(report.exit_code_with_policy(FailOnPolicy::Unavailable), 1);
}

#[test]
fn resolves_container_symlinks() {
    assert_eq!(
        resolve_container_symlink("/etc/app/c.json", "v2/c.json"),
        "/etc/app/v2/c.json"
    );
    assert_eq!(
        resolve_container_symlink("/etc/app/c.json", "../c.json"),
        "/etc/c.json"
    );
    assert_eq!(resolve_container_symlink("/c", "/opt/./c"), "/opt/c");
}

#[test]
fn remediation_command_deduplicates_services_and_preserves_flags() {
    let drift_api_1 = evaluate_runtime_result(
        "proj",
        "api",
        "c1",
        "proj-api-1",
        "file:./a.json",
        "/a.json",
        b"new",
        RuntimeReadOutcome::Found(b"old".to_vec()),
    );
    let drift_api_2 = evaluate_runtime_result(
        "proj",
        "api",
        "c1",
        "proj-api-1",
        "file:./b.json",
        "/b.json",
        b"new",
        RuntimeReadOutcome::Found(b"old".to_vec()),
    );
    let missing_worker = evaluate_runtime_result(
        "proj",
        "worker",
        "c2",
        "proj-worker-1",
        "file:./w.json",
        "/w.json",
        b"new",
        RuntimeReadOutcome::Missing,
    );
    let match_web = evaluate_runtime_result(
        "proj",
        "web",
        "c3",
        "proj-web-1",
        "file:./web.json",
        "/web.json",
        b"same",
        RuntimeReadOutcome::Found(b"same".to_vec()),
    );

    let findings = vec![drift_api_1, drift_api_2, missing_worker, match_web];
    let files = vec![
        PathBuf::from("compose.yaml"),
        PathBuf::from("my overrides/compose.override.yaml"),
    ];

    let cmd = build_remediation_command(&files, Some("custom_proj"), &findings)
        .expect("remediation command should be present");
    assert_eq!(
        cmd,
        "docker compose -f compose.yaml -f 'my overrides/compose.override.yaml' -p custom_proj up -d --force-recreate api worker"
    );

    let mut report = InspectionReport::new("custom_proj".into(), "compose.yaml".into(), findings);
    report.remediation_command = Some(cmd.clone());

    let term = render_terminal_with_color(&report, false);
    assert!(term.contains(&format!("Recreate: {cmd}")), "{term}");

    let json = render_json(&report).expect("json renders");
    assert!(json.contains("\"remediation_command\""), "{json}");
}

#[test]
fn remediation_command_is_none_without_drift_or_missing() {
    let matched = evaluate_runtime_result(
        "proj",
        "api",
        "c1",
        "proj-api-1",
        "file:./a.json",
        "/a.json",
        b"same",
        RuntimeReadOutcome::Found(b"same".to_vec()),
    );
    assert!(build_remediation_command(&[], None, &[matched]).is_none());
}
