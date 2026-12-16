use std::process::Command;

use stategap::compare::{evaluate_runtime_result, FindingStatus};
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

    // 2. Edit inline config content without recreating the container and verify Drift.
    let drifted_compose = format!(
        "name: {project}\nservices:\n  api:\n    image: alpine:3.20\n    command: [\"sleep\", \"infinity\"]\n    configs:\n      - source: app_cfg\n        target: /etc/app/config.json\n      - inline_cfg\nconfigs:\n  app_cfg:\n    file: ./app.json\n  inline_cfg:\n    content: \"v2-drifted\\n\"\n"
    );
    std::fs::write(&compose_path, drifted_compose).unwrap();

    let drifted_doc = parse_compose_file(&compose_path).unwrap();
    let drifted_expectations = resolve_expectations(&drifted_doc, tmp.path());
    let inline_exp = drifted_expectations
        .iter()
        .find(|e| e.config_name == "inline_cfg")
        .unwrap();
    let inline_bytes = load_expected_bytes(&inline_exp.source).unwrap().unwrap();
    let outcome = read_container_file(&docker, &container.id, &inline_exp.target_path).await;
    let drift_finding = evaluate_runtime_result(
        &project,
        &inline_exp.service,
        &container.id,
        &container.name,
        "inline:inline_cfg",
        &inline_exp.target_path,
        &inline_bytes,
        outcome,
    );
    assert_eq!(drift_finding.status, FindingStatus::Drift);

    // 3. Stop container and verify discovery reports non-running state.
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
