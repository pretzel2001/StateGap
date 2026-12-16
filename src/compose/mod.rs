pub mod parser;
pub mod resolver;

pub use parser::{
    merge_compose_documents, parse_compose_file, parse_compose_str, ComposeDocument, LongConfigRef,
    ServiceConfigRef, ServiceSpec, TopLevelConfig,
};
pub use resolver::{
    derive_project_name, discover_compose_file, discover_compose_files, load_expected_bytes,
    resolve_expectations, ExpectedSource, ResolvedConfigExpectation,
};
