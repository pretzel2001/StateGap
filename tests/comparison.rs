use std::path::PathBuf;

use stategap::compare::{
    evaluate_runtime_result, sha256_hex, unsupported_finding, FindingStatus, InspectionReport,
};
use stategap::docker::{extract_file_from_tar, RuntimeReadOutcome};
use stategap::output::{render_json, render_terminal_with_color};
use tar::{Builder, Header};

#[test]
fn sha256_is_deterministic_and_byte_exact() {
    let a = b"key=value\n";
    let b = b"key=value\r\n";
    assert_eq!(sha256_hex(a), sha256_hex(a));
    assert_ne!(sha256_hex(a), sha256_hex(b));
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
