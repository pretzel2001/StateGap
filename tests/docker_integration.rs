use std::process::Command;

use assert_cmd::Command as AssertCommand;
use predicates::prelude::*;
use stategap::compare::{evaluate_runtime_result, FindingStatus, InspectionReport};
use stategap::compose::{
    load_expected_bytes, parse_compose_file, resolve_expectations, ExpectedSource,
};
use stategap::docker::{connect_local_docker, discover_service_containers, read_container_file};
use tempfile::TempDir;

struct ComposeCleanup<'a> {
    compose_file: &'a std::path::Path,
}

impl Drop for ComposeCleanup<'_> {
    fn drop(&mut self) {
        let _ = Command::new("docker")
            .args([
                "compose",
                "-f",
                &self.compose_file.to_string_lossy(),
                "down",
                "--remove-orphans",
            ])
            .output();
    }
}

#[tokio::test]
async fn docker_integration_match_drift_and_stopped() {
    if std::env::var("STATEGAP_DOCKER_TESTS").as_deref() != Ok("1") {
        eprintln!("skipping Docker integration test (set STATEGAP_DOCKER_TESTS=1 to enable)");
        return;
    }

    let docker = match connect_local_docker().await {
        Ok(client) => client,
        Err(err) => {
            eprintln!("skipping Docker integration test (Docker unavailable: {err})");
            return;
        }
    };

    let tmp = TempDir::new().expect("create temp dir");
    let project = format!("stategap_it_{}", std::process::id());
    let cfg_path = tmp.path().join("app.json");
    let compose_path = tmp.path().join("compose.yaml");

    std::fs::write(&cfg_path, "{\"version\":1}\n").unwrap();
    let initial_compose = format!(
        "name: {project}\nservices:\n  api:\n    image: alpine:3.20\n    command: [\"sleep\", \"infinity\"]\n    configs:\n      - source: app_cfg\n        target: /etc/app/config.json\n      - inline_cfg\nconfigs:\n  app_cfg:\n    file: ./app.json\n  inline_cfg:\n    content: \"v1\\n\"\n"
    );
    std::fs::write(&compose_path, initial_compose).unwrap();

    let _cleanup = ComposeCleanup {
        compose_file: &compose_path,
    };

    let up = Command::new("docker")
        .args(["compose", "-f", &compose_path.to_string_lossy(), "up", "-d"])
        .output()
        .expect("run docker compose up -d");
    assert!(
        up.status.success(),
        "docker compose up -d failed: {}",
        String::from_utf8_lossy(&up.stderr)
    );

    // 1. Verify Match for both file-backed and inline configs.
    let doc = parse_compose_file(&compose_path).unwrap();
    let expectations = resolve_expectations(&doc, tmp.path());
    let containers = discover_service_containers(&docker, &project, "api")
        .await
        .unwrap();
    assert_eq!(containers.len(), 1);
    let container = &containers[0];
    assert!(container.is_running());

    for exp in &expectations {
        let expected_bytes = load_expected_bytes(&exp.source).unwrap().unwrap();
        let display_source = match &exp.source {
            ExpectedSource::File { display_source, .. }
            | ExpectedSource::Inline { display_source, .. }
            | ExpectedSource::Unsupported { display_source, .. } => display_source.as_str(),
        };
        let outcome = read_container_file(&docker, &container.id, &exp.target_path).await;
        let finding = evaluate_runtime_result(
            &project,
            &exp.service,
            &container.id,
            &container.name,
            display_source,
            &exp.target_path,
            &expected_bytes,
            outcome,
        );
        assert_eq!(finding.status, FindingStatus::Match);
    }

    // 2. Edit inline config content without recreating the container and verify Drift + CLI exit code 1.
    let drifted_compose = format!(
        "name: {project}\nservices:\n  api:\n    image: alpine:3.20\n    command: [\"sleep\", \"infinity\"]\n    configs:\n      - source: app_cfg\n        target: /etc/app/config.json\n      - inline_cfg\nconfigs:\n  app_cfg:\n    file: ./app.json\n  inline_cfg:\n    content: \"v2-drifted\\n\"\n"
    );
    std::fs::write(&compose_path, drifted_compose).unwrap();

    let assert = AssertCommand::cargo_bin("stategap")
        .unwrap()
        .args(["inspect", "-f", compose_path.to_str().unwrap(), "--json"])
        .assert()
        .code(1);
    let report: InspectionReport =
        serde_json::from_slice(&assert.get_output().stdout).expect("valid JSON report");
    assert_eq!(report.summary.matches, 1);
    assert_eq!(report.summary.drift, 1);

    // 3. Stop container and verify discovery reports non-running state (Unavailable).
    let stop = Command::new("docker")
        .args(["compose", "-f", &compose_path.to_string_lossy(), "stop"])
        .output()
        .expect("run docker compose stop");
    assert!(stop.status.success());

    let stopped_containers = discover_service_containers(&docker, &project, "api")
        .await
        .unwrap();
    assert_eq!(stopped_containers.len(), 1);
    assert!(!stopped_containers[0].is_running());
}

#[tokio::test]
async fn docker_integration_missing_target_and_unstarted_service() {
    if std::env::var("STATEGAP_DOCKER_TESTS").as_deref() != Ok("1") {
        eprintln!("skipping Docker integration test (set STATEGAP_DOCKER_TESTS=1 to enable)");
        return;
    }

    let tmp = TempDir::new().expect("create temp dir");
    let project = format!("stategap_edge_{}", std::process::id());
    let compose_path = tmp.path().join("compose.yaml");

    // Start container with /etc/real.txt mounted
    let initial_compose = format!(
        "name: {project}\nservices:\n  api:\n    image: alpine:3.20\n    command: [\"sleep\", \"infinity\"]\n    configs:\n      - source: inline_cfg\n        target: /etc/real.txt\nconfigs:\n  inline_cfg:\n    content: \"hello\\n\"\n"
    );
    std::fs::write(&compose_path, initial_compose).unwrap();

    let _cleanup = ComposeCleanup {
        compose_file: &compose_path,
    };

    let up = Command::new("docker")
        .args(["compose", "-f", &compose_path.to_string_lossy(), "up", "-d"])
        .output()
        .expect("run docker compose up -d");
    assert!(
        up.status.success(),
        "docker compose up -d failed: {}",
        String::from_utf8_lossy(&up.stderr)
    );

    // Change target path in YAML to a path that does NOT exist inside the running container,
    // and add a second service ('worker') that was never started.
    let updated_compose = format!(
        "name: {project}\nservices:\n  api:\n    image: alpine:3.20\n    command: [\"sleep\", \"infinity\"]\n    configs:\n      - source: inline_cfg\n        target: /etc/missing_in_container.txt\n  worker:\n    image: alpine:3.20\n    configs:\n      - source: inline_cfg\n        target: /etc/worker.txt\nconfigs:\n  inline_cfg:\n    content: \"hello\\n\"\n"
    );
    std::fs::write(&compose_path, updated_compose).unwrap();

    let assert = AssertCommand::cargo_bin("stategap")
        .unwrap()
        .args(["inspect", "-f", compose_path.to_str().unwrap(), "--json"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains("missing"));

    let report: InspectionReport =
        serde_json::from_slice(&assert.get_output().stdout).expect("valid JSON report");
    assert_eq!(report.summary.missing, 1);
    assert_eq!(report.summary.unavailable, 1);
    assert_eq!(report.findings.len(), 2);
}
