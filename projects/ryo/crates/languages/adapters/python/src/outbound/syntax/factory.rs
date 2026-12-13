//! Builds the syntax adapters, one function each. Every dependency arrives as a
//! parameter from the edge that composes. A factory builds nothing else, chooses nothing, and is called
//! only by an edge.

/// The `ruff_python_parser` syntax adapter: the parser ruff and ty run, reading under the settings the edge injects.
#[must_use = "returns a value that should be used by the caller"]
pub(crate) fn ruff_python_parser<I>(
    settings: crate::settings::parser_settings::value::PythonParserSettings,
    instruments: I,
    node_fields: impl crate::domain::node_fields::interface::NodeFields + Send + Sync,
    nodes: impl crate::domain::node_projection::interface::NodeTraversal
    + crate::domain::node_projection::interface::NodeIdentity
    + Send
    + Sync,
) -> impl crate::outbound::syntax::interface::SyntaxOutboundPort<I>
where
    I: ryo_language::Instruments,
{
    super::adapters::ruff_python_parser::composition::parser(
        settings,
        instruments,
        node_fields,
        nodes,
    )
}
