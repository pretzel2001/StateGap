use crate::compare::InspectionReport;

/// Renders an `InspectionReport` as pretty-printed JSON.
pub fn render_json(report: &InspectionReport) -> Result<String, serde_json::Error> {
    serde_json::to_string_pretty(report)
}
