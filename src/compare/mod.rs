pub mod evaluator;

pub use evaluator::{
    compute_line_diff, evaluate_runtime_result, evaluate_runtime_result_with_diff, sha256_hex,
    unavailable_container_finding, unsupported_finding, Finding, FindingStatus, InspectionReport,
    InspectionSummary,
};
