//! Builds the syntax adapters, one function each. Every dependency arrives as a
//! parameter from the edge that composes. A factory builds nothing else, chooses nothing, and is called
//! only by an edge.

/// The `oxc_parser` syntax adapter: the parser library the language reads with.
#[must_use = "constructs the Oxc syntax adapter"]
pub(crate) fn oxc_parser<I>(
    instruments: I,
    source: impl ryo_language::Trees + Send + Sync,
    flow_source: impl ryo_language::Trees + Send + Sync,
) -> impl crate::outbound::syntax::interface::SyntaxPort<I>
where
    I: ryo_language::Instruments,
{
    super::adapters::oxc_parser::adapter::SyntaxOxcParserAdapter::new(
        instruments,
        source,
        flow_source,
    )
}
