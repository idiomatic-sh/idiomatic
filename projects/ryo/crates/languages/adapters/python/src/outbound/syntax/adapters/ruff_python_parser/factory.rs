//! Bind the selected inputs to the `ruff_python_parser` syntax adapter.
use super::adapter::SyntaxRuffPythonParserAdapter;
use crate::domain::model_view::interface::ParsedModuleServicePort;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node_fields::interface::NodeFieldsServicePort;
use crate::domain::string_annotations::interface::StringAnnotationsServicePort;
use crate::settings::Settings;
use ryo_language::Instruments;

/// Build the parser behind the syntax port.
#[must_use = "returns a value that should be used by the caller"]
pub(crate) fn new<I>(
    settings: Settings,
    instruments: I,
    node_fields: impl NodeFieldsServicePort + Send + Sync + 'static,
    nodes: impl NodeServicePort + Send + Sync + 'static,
    annotations: impl StringAnnotationsServicePort + Send + Sync + 'static,
) -> impl ParsedModuleServicePort<I>
where
    I: Instruments,
{
    SyntaxRuffPythonParserAdapter::new(settings, instruments, node_fields, nodes, annotations)
}
