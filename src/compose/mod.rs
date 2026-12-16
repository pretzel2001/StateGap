pub mod parser;
pub mod resolver;

pub use parser::{
    parse_compose_file, parse_compose_str, ComposeDocument, LongConfigRef, ServiceConfigRef,
    ServiceSpec, TopLevelConfig,
};
pub use resolver::{
    derive_project_name, discover_compose_file, load_expected_bytes, resolve_expectations,
    ExpectedSource, ResolvedConfigExpectation,
};
