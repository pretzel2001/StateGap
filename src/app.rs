use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use crate::cli::{Commands, InspectArgs};
use crate::compare::{
    build_remediation_command, evaluate_runtime_result_with_diff, sha256_hex,
    unavailable_container_finding, unsupported_finding, Finding, InspectionReport,
};
use crate::compose::{
    derive_project_name, discover_compose_files, interpolate_vars, load_dotenv_file,
    load_expected_bytes, merge_compose_documents, parse_compose_file,
    resolve_expectations_with_env, ExpectedSource,
};
use crate::docker::{connect_local_docker, discover_service_containers, read_container_file};
use crate::error::StateGapError;
use crate::output::{render_json, render_terminal};

/// Runs the requested CLI command and returns the process exit code.
pub async fn run(command: Commands) -> Result<i32, StateGapError> {
    match command {
        Commands::Inspect(args) => {
            let code = run_inspect(&args).await?;
            let Some(secs) = args.watch else {
                return Ok(code);
            };
            // Runs until interrupted; a half-saved Compose file must not end the watch.
            loop {
                tokio::time::sleep(Duration::from_secs(secs)).await;
                if let Err(err) = run_inspect(&args).await {
                    eprintln!("error: {err}");
                }
            }
        }
    }
}

async fn run_inspect(args: &InspectArgs) -> Result<i32, StateGapError> {
    let cwd = std::env::current_dir().map_err(|err| StateGapError::ComposeReadError {
        path: Path::new(".").to_path_buf(),
        source: err,
    })?;

    let compose_paths = discover_compose_files(&args.file, &cwd)?;
    let primary_path = &compose_paths[0];
    let compose_dir = primary_path.parent().unwrap_or_else(|| Path::new("."));

    let mut docs = Vec::with_capacity(compose_paths.len());
    for path in &compose_paths {
        docs.push(parse_compose_file(path)?);
    }
    let doc = merge_compose_documents(docs);

    let dotenv_vars = load_dotenv_file(compose_dir);
    let doc_name = doc
        .name
        .as_deref()
        .and_then(|name| interpolate_vars(name, &dotenv_vars).ok());
    let project = derive_project_name(args.project.as_deref(), doc_name.as_deref(), compose_dir);
    let expectations = resolve_expectations_with_env(&doc, compose_dir, &dotenv_vars);

    let docker = connect_local_docker().await?;

    let mut container_cache = HashMap::new();
    let mut findings: Vec<Finding> = Vec::new();

    for exp in &expectations {
        if !container_cache.contains_key(&exp.service) {
            let containers = discover_service_containers(&docker, &project, &exp.service).await?;
            container_cache.insert(exp.service.clone(), containers);
        }

        let containers = &container_cache[&exp.service];
        let display_source = match &exp.source {
            ExpectedSource::File { display_source, .. }
            | ExpectedSource::Inline { display_source, .. }
            | ExpectedSource::Unsupported { display_source, .. } => display_source.as_str(),
        };

        if let ExpectedSource::Unsupported { reason, .. } = &exp.source {
            if containers.is_empty() {
                findings.push(unsupported_finding(
                    &project,
                    &exp.service,
                    None,
                    None,
                    display_source,
                    &exp.target_path,
                    reason,
                ));
            } else {
                for container in containers {
                    findings.push(unsupported_finding(
                        &project,
                        &exp.service,
                        Some(&container.id),
                        Some(&container.name),
                        display_source,
                        &exp.target_path,
                        reason,
                    ));
                }
            }
            continue;
        }

        let expected_bytes =
            load_expected_bytes(&exp.source)?.expect("supported source must yield expected bytes");
        let expected_hash = sha256_hex(&expected_bytes);

        if containers.is_empty() {
            findings.push(unavailable_container_finding(
                &project,
                &exp.service,
                None,
                None,
                display_source,
                &exp.target_path,
                Some(expected_hash),
                format!(
                    "No containers found for service '{}' in Compose project '{}'.",
                    exp.service, project
                ),
                Some(format!(
                    "Start the service (`docker compose up -d {}`) and re-run `stategap inspect`.",
                    exp.service
                )),
            ));
            continue;
        }

        for container in containers {
            if !container.is_running() {
                findings.push(unavailable_container_finding(
                    &project,
                    &exp.service,
                    Some(&container.id),
                    Some(&container.name),
                    display_source,
                    &exp.target_path,
                    Some(expected_hash.clone()),
                    format!(
                        "Container '{}' is in state '{}' (not running); runtime target cannot be inspected.",
                        container.name, container.state
                    ),
                    Some(format!(
                        "Start the service (`docker compose up -d {}`) to inspect its runtime files.",
                        exp.service
                    )),
                ));
                continue;
            }

            let outcome = read_container_file(&docker, &container.id, &exp.target_path).await;
            findings.push(evaluate_runtime_result_with_diff(
                &project,
                &exp.service,
                &container.id,
                &container.name,
                display_source,
                &exp.target_path,
                &expected_bytes,
                outcome,
                args.diff,
            ));
        }
    }

    let compose_display = compose_paths
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join(", ");

    let remediation = build_remediation_command(&args.file, args.project.as_deref(), &findings);
    let mut report = InspectionReport::new(project, compose_display, findings);
    report.remediation_command = remediation;

    if args.json {
        let json = render_json(&report).map_err(|err| {
            StateGapError::DockerApiError(format!("JSON serialization failed: {err}"))
        })?;
        println!("{json}");
    } else {
        let text = render_terminal(&report, args.no_color);
        print!("{text}");
    }

    Ok(report.exit_code_with_policy(args.fail_on))
}
