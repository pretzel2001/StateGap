use std::io::IsTerminal as _;

use anstyle::{AnsiColor, Color, Style};

use crate::compare::{FindingStatus, InspectionReport};

/// Renders an `InspectionReport` for human-readable terminal output.
/// Never prints raw configuration contents unless opt-in `--diff` populated `finding.diff`.
pub fn render_terminal(report: &InspectionReport, no_color: bool) -> String {
    let use_color = !no_color && std::io::stdout().is_terminal();
    render_terminal_with_color(report, use_color)
}

pub fn render_terminal_with_color(report: &InspectionReport, use_color: bool) -> String {
    let mut out = String::new();
    let bold = style_if(use_color, Style::new().bold());
    let dim = style_if(use_color, Style::new().dimmed());

    out.push_str(&format!(
        "{bold}StateGap Inspect{bold:#}  project={0}  file={1}\n",
        report.project, report.compose_file
    ));

    if report.findings.is_empty() {
        out.push_str("No Compose config references found to inspect.\n");
        return out;
    }

    out.push('\n');

    for finding in &report.findings {
        let badge_style = status_style(finding.status, use_color);
        let container_label = match (&finding.container_name, &finding.container_id) {
            (Some(name), Some(id)) => format!("{name} ({})", short_id(id)),
            (None, Some(id)) => short_id(id).to_string(),
            (Some(name), None) => name.clone(),
            (None, None) => "no container".to_string(),
        };

        out.push_str(&format!(
            "{badge_style}[{label}]{badge_style:#} {bold}{service}{bold:#} [{container_label}]  {source} -> {target}\n",
            label = finding.status.as_label(),
            service = finding.service,
            source = finding.source,
            target = finding.target,
        ));

        if let Some(exp) = &finding.expected_sha256 {
            let obs = finding
                .observed_sha256
                .as_deref()
                .map(short_hash)
                .unwrap_or("-");
            out.push_str(&format!(
                "  {dim}sha256 expected={exp_short} observed={obs}{dim:#}\n",
                exp_short = short_hash(exp),
            ));
        }

        out.push_str(&format!("  {}\n", finding.message));
        if let Some(diff) = &finding.diff {
            out.push_str(&format!("  {dim}diff:{dim:#}\n"));
            for line in diff.lines() {
                out.push_str(&format!("    {line}\n"));
            }
        }
        if let Some(guidance) = &finding.guidance {
            out.push_str(&format!("  {dim}next:{dim:#} {guidance}\n"));
        }
        out.push('\n');
    }

    let s = &report.summary;
    out.push_str(&format!(
        "{bold}Summary:{bold:#} total={} match={} drift={} missing={} unavailable={} unsupported={}\n",
        s.total, s.matches, s.drift, s.missing, s.unavailable, s.unsupported
    ));
    if let Some(cmd) = &report.remediation_command {
        out.push_str(&format!("{bold}Recreate:{bold:#} {cmd}\n"));
    }

    out
}

fn short_id(id: &str) -> &str {
    id.get(..12).unwrap_or(id)
}

fn short_hash(hash: &str) -> &str {
    hash.get(..16).unwrap_or(hash)
}

fn style_if(enabled: bool, style: Style) -> Style {
    if enabled {
        style
    } else {
        Style::new()
    }
}

fn status_style(status: FindingStatus, use_color: bool) -> Style {
    if !use_color {
        return Style::new();
    }
    let color = match status {
        FindingStatus::Match => AnsiColor::Green,
        FindingStatus::Drift => AnsiColor::Red,
        FindingStatus::Missing => AnsiColor::Yellow,
        FindingStatus::Unavailable => AnsiColor::Magenta,
        FindingStatus::Unsupported => AnsiColor::Cyan,
    };
    Style::new().bold().fg_color(Some(Color::Ansi(color)))
}
