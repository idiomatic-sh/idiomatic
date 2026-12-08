//! Typed operator calls and their spelling in a query.
pub use super::collections::operators::antijoin::item::AntijoinArguments;
pub use super::collections::operators::as_of::item::AsOfArguments;
pub use super::collections::operators::axis::item::AxisArguments;
pub use super::collections::operators::capture::item::CaptureArguments;
pub use super::collections::operators::closure::item::EdgeArguments;
pub use super::collections::operators::cycles::item::CyclesArguments;
pub use super::collections::operators::difference::item::SetArguments;
pub use super::collections::operators::extend::item::ExtendArguments;
pub use super::collections::operators::fits_rendered::item::FitsRenderedArguments;
pub use super::collections::operators::group_count::item::GroupCountArguments;
pub use super::collections::operators::group_digest::item::GroupDigestArguments;
pub use super::collections::operators::group_min::item::GroupOrderArguments;
pub use super::collections::operators::group_ordinal::item::GroupOrdinalArguments;
pub use super::collections::operators::order::item::OrderArguments;
pub use super::collections::operators::ordered_dfs::item::OrderedDfsArguments;
pub use super::collections::operators::ordered_match::item::OrderedMatchArguments;
pub use super::collections::operators::prefixes::item::PrefixesArguments;
pub use super::collections::operators::project::item::ProjectArguments;
pub use super::collections::operators::rank::item::RankArguments;
pub use super::collections::operators::render_syntax::item::RenderSyntaxArguments;
pub use super::collections::operators::replace::item::ReplaceArguments;
pub use super::collections::operators::rows::item::{RowsArguments, SharedRows};
pub use super::collections::operators::select::types::SelectArguments;
pub use super::collections::operators::source_matches::item::SourceMatchesArguments;
pub use super::collections::operators::span_between::item::SpanBetweenArguments;
pub use super::collections::operators::span_bounds::item::SpanBoundsArguments;
pub use super::collections::operators::subtree_class::item::SubtreeClassArguments;
pub use super::collections::operators::union::item::UnionArguments;
pub use super::collections::operators::words::item::WordsArguments;
pub use super::collections::operators::worklist::item::WorklistArguments;
pub use super::errors::{OperatorFault, RenderRefusal};
pub use crate::operator_catalog::concepts::arguments::types::{
    AsOfBound, CaptureSeparator, CapturedText, ConstantRow, CountMark, CountedRows, Direction,
    EdgeKeys, ExistsMark, ExtendedValue, OptionalColumn, OrderComparison, OrderKind, OutputColumn,
    ParameterName, ProbeMark, RowCondition, SelectItem, SelectSource, SelectedColumns, SharedItems,
    Side, SortDirection, StepInputs,
};
pub use crate::operator_catalog::concepts::name::types::OperatorName;
pub use crate::operator_catalog::concepts::tokens::types::{RegexReason, SourceOrdinal};
use crate::prepare::concepts::steps::types::RelationInput;

/// Result of looking up a query word.
#[derive(Clone, Copy, Debug)]
pub enum OperatorLookup {
    /// The recognized operator.
    Named(OperatorName),
    /// The catalog does not recognize the spelling.
    Unknown,
}

collection!(call_types);

/// Borrowed query word for catalog lookup.
#[derive(Debug)]
pub struct OperatorWord<'a>(&'a str);
impl<'a> From<&'a str> for OperatorWord<'a> {
    fn from(word: &'a str) -> Self {
        Self(word)
    }
}
impl<'a> From<OperatorWord<'a>> for &'a str {
    fn from(word: OperatorWord<'a>) -> Self {
        word.0
    }
}
