use std::path::PathBuf;

use stategap::compose::{
    derive_project_name, discover_compose_file, load_expected_bytes, parse_compose_file,
    parse_compose_str, resolve_expectations, ExpectedSource,
};
use stategap::error::StateGapError;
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

#[test]
fn errors_on_missing_compose_file_and_empty_dir() {
    let dir = TempDir::new().unwrap();
    let explicit = dir.path().join("does-not-exist.yaml");

    let err = discover_compose_file(Some(&explicit), dir.path()).unwrap_err();
    assert!(matches!(err, StateGapError::ComposeFileNotFound(_)));
    assert_eq!(err.exit_code(), 2);

    let err2 = discover_compose_file(None, dir.path()).unwrap_err();
    assert!(matches!(err2, StateGapError::NoComposeFileDiscovered(_)));
    assert_eq!(err2.exit_code(), 2);
}

#[test]
fn errors_on_malformed_yaml() {
    let bad_yaml = "services:\n  api:\n    configs: [unclosed\n";
    let err = parse_compose_str(bad_yaml, PathBuf::from("bad.yaml").as_path()).unwrap_err();
    assert!(matches!(err, StateGapError::ComposeParseError { .. }));
    assert_eq!(err.exit_code(), 2);
}

#[test]
fn classifies_ambiguous_or_invalid_target_and_source_as_unsupported() {
    let yaml = r#"
services:
  api:
    configs:
      - source: both_cfg
        target: /etc/both.txt
      - source: empty_cfg
        target: /etc/empty.txt
      - source: valid_cfg
        target: relative/no-leading-slash.txt
configs:
  both_cfg:
    file: ./a.txt
    content: "hello"
  empty_cfg: {}
  valid_cfg:
    content: "ok"
"#;
    let doc = parse_compose_str(yaml, PathBuf::from("compose.yaml").as_path()).unwrap();
    let expectations = resolve_expectations(&doc, PathBuf::from(".").as_path());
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
fn errors_when_declared_source_file_is_missing_on_disk() {
    let dir = TempDir::new().unwrap();
    let yaml = r#"
services:
  api:
    configs:
      - source: missing_file_cfg
        target: /etc/app.json
configs:
  missing_file_cfg:
    file: ./missing.json
"#;
    let doc = parse_compose_str(yaml, dir.path().join("compose.yaml").as_path()).unwrap();
    let expectations = resolve_expectations(&doc, dir.path());
    let err = load_expected_bytes(&expectations[0].source).unwrap_err();
    assert!(matches!(err, StateGapError::SourceReadError { .. }));
    assert_eq!(err.exit_code(), 2);
}

#[test]
fn later_compose_files_override_earlier_ones() {
    let parse =
        |y| stategap::compose::parse_compose_str(y, std::path::Path::new("c.yaml")).unwrap();
    let merged = stategap::compose::merge_compose_documents(vec![
        parse("services: {api: {configs: [{source: a, target: /x}, b]}}\nconfigs: {a: {content: one}}"),
        parse("services: {api: {configs: [{source: c, target: /x}]}}\nconfigs: {a: {content: two}}"),
    ]);
    assert_eq!(merged.services["api"].configs.len(), 2);
    assert_eq!(merged.configs["a"].content.as_deref(), Some("two"));
}
