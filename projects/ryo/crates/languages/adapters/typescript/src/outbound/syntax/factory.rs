//! Only `syntax::composition::build_oxc_parser` and its test equivalents call this factory.
//! They supply every pass and select its lifetime and instruments.

use super::adapters::oxc_parser::adapter::SyntaxOxcParserAdapter;
use super::adapters::oxc_parser::arena::service::SyntaxArena;
use super::adapters::oxc_parser::flow::service::OxcGraphCollection;
use super::adapters::oxc_parser::patterns::service::PatternCollection;
use super::adapters::oxc_parser::projection::service::LeafProjection;
use super::adapters::oxc_parser::semantics::service::SemanticAnalysis;
use super::adapters::oxc_parser::types::ParserPasses;
use super::adapters::oxc_parser::writer::service::TreeProjection;

/// Assemble the specified Oxc passes.
#[must_use = "constructs the Oxc syntax adapter"]
pub(crate) fn oxc_parser<I, E, A, F, P, L, S, W>(
    instruments: I,
    source: E,
    passes: ParserPasses<A, F, P, L, S, W>,
) -> impl super::interface::SyntaxPort<I>
where
    I: ryo_language::Instruments,
    E: ryo_language::Trees + Send + Sync,
    A: SyntaxArena + Send + Sync,
    F: OxcGraphCollection + Send + Sync,
    P: PatternCollection + Send + Sync,
    L: LeafProjection + Send + Sync,
    S: std::ops::Deref<Target: SemanticAnalysis> + Send + Sync,
    W: TreeProjection + Send + Sync,
{
    SyntaxOxcParserAdapter::new(instruments, source, passes)
}
