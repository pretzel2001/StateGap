use std::path::PathBuf;

use stategap::compose::{
    derive_project_name, discover_compose_file, load_expected_bytes, parse_compose_file,
    resolve_expectations, ExpectedSource,
};
use tempfile::TempDir;

fn fixture_path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("compose")
        .join(rel)
}

#[test]
fn parses_and_resolves_supported_configs() {
    let compose_path = fixture_path("basic-compose.yaml");
    let compose_dir = compose_path.parent().unwrap();
    let doc = parse_compose_file(&compose_path).expect("fixture should parse");

    assert_eq!(doc.name.as_deref(), Some("stategap-fixture"));

    let expectations = resolve_expectations(&doc, compose_dir);
    assert_eq!(expectations.len(), 2);

    let first = &expectations[0];
    assert_eq!(first.service, "api");
    assert_eq!(first.config_name, "app_config");
    assert_eq!(first.target_path, "/etc/app/config.json");
    match &first.source {
        ExpectedSource::File { display_source, .. } => {
            assert_eq!(display_source, "file:./app.json");
        }
        other => panic!("expected file source, got {other:?}"),
    }
    let bytes = load_expected_bytes(&first.source)
        .expect("file should load")
        .expect("should have bytes");
    assert!(String::from_utf8_lossy(&bytes).contains("max_retries"));

    let second = &expectations[1];
    assert_eq!(second.service, "api");
    assert_eq!(second.config_name, "inline_banner");
    assert_eq!(second.target_path, "/inline_banner");
    match &second.source {
        ExpectedSource::Inline {
            display_source,
            content,
        } => {
            assert_eq!(display_source, "inline:inline_banner");
            assert_eq!(content, b"hello from inline config\n");
        }
        other => panic!("expected inline source, got {other:?}"),
    }
}

#[test]
fn classifies_unsupported_config_forms() {
    let compose_path = fixture_path("unsupported-compose.yaml");
    let compose_dir = compose_path.parent().unwrap();
    let doc = parse_compose_file(&compose_path).expect("fixture should parse");

    let expectations = resolve_expectations(&doc, compose_dir);
    assert_eq!(expectations.len(), 3);

    for exp in expectations {
        assert!(
            matches!(exp.source, ExpectedSource::Unsupported { .. }),
            "expected unsupported for {}, got {:?}",
            exp.config_name,
            exp.source
        );
    }
}

#[test]
fn discovers_default_compose_filenames() {
    let dir = TempDir::new().unwrap();
    let compose_file = dir.path().join("compose.yml");
    std::fs::write(&compose_file, "services: {}\n").unwrap();

    let discovered = discover_compose_file(None, dir.path()).expect("should discover compose.yml");
    assert_eq!(discovered, compose_file);
}

#[test]
fn derives_project_name_with_expected_precedence() {
    let dir = PathBuf::from("/tmp/My_App");
    assert_eq!(
        derive_project_name(Some("Custom-Proj"), Some("doc-name"), &dir),
        "custom-proj"
    );
    assert_eq!(
        derive_project_name(None, Some("Doc_Name"), &dir),
        "doc_name"
    );
    assert_eq!(derive_project_name(None, None, &dir), "my_app");
}
