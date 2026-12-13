//! Builds the syntax adapters, one function each. Every dependency arrives as a
//! parameter from the edge that composes. A factory builds nothing else, chooses nothing, and is called
//! only by an edge.

/// The `oxc_parser` syntax adapter: the parser library the language reads with.
#[must_use = "constructs the Oxc syntax adapter"]
pub(crate) fn oxc_parser<I, F, N, D, T, E>(
    instruments: I,
    fields: F,
    roles: N,
    decoded: D,
    trees: T,
    source: E,
) -> impl crate::outbound::syntax::interface::SyntaxPort<I>
where
    I: ryo_language::Instruments,
    F: crate::domain::fields::interface::Fields + Send + Sync,
    N: crate::domain::numbered_fields::interface::NumberedFields + Send + Sync,
    D: ryo_language::Decoded + Send + Sync,
    T: ryo_language::Trees + Send + Sync,
    E: ryo_language::Trees + Send + Sync,
{
    super::adapters::oxc_parser::adapter::SyntaxOxcParserAdapter::new(
        instruments,
        fields,
        roles,
        decoded,
        trees,
        source,
    )
}
