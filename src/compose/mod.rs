pub mod parser;
pub mod resolver;

pub use parser::{
    merge_compose_documents, parse_compose_file, parse_compose_str, volume_parts, ComposeDocument,
    LongConfigRef, ServiceConfigRef, ServiceSpec, TopLevelConfig,
};
pub use resolver::{
    derive_project_name, discover_compose_file, discover_compose_files, interpolate_vars,
    load_dotenv_file, load_expected_bytes, resolve_expectations, resolve_expectations_with_env,
    ExpectedSource, ResolvedConfigExpectation,
};
