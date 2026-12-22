//! Row cursors, lookup constraints and projection mappings used during selection.
use crate::compare::types::Scalar;
use crate::kernel_prepare::types::PreparedStep;
use crate::kernels::concepts::flat_eval::schema::EmptySymbols;
use crate::operator_catalog::collections::operators::select::types::Candidates;
use crate::operator_catalog::collections::operators::select::types::Selection;
use crate::operator_catalog::types::SelectArguments;
use crate::steps::types::SourceOrdinal;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::schema::ColumnNumber;

/// Whether a two-source indexed equijoin drives from source 0 or source 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PairDirection {
    /// Source 0 drives source 1.
    Forward,
    /// Source 1 drives source 0.
    Reversed,
}

/// Whether a hit short-circuits the inner partner loop.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProbeMode {
    /// Emit all matching partner rows.
    Exhaustive,
    /// Stop scanning the partner for the current driving row after the first hit.
    StopOnFirst,
}

/// Lifecycle state of the cartesian odometer scanner.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScanPhase {
    /// Before yielding the initial zero tuple.
    Initial,
    /// Advancing the odometer on subsequent steps.
    Advancing,
    /// All combinations have been yielded.
    Exhausted,
}

/// A direct column list joined to a closure origin with an optional destination equality.
/// Obtain the checked projection from a [`SeedJoin`] before opening a writer.
#[derive(Debug)]
pub struct SeedProjection<'selection> {
    /// Caller-side column supplying the closure root.
    pub(crate) key: ColumnNumber,
    /// Optional driving column compared with the reached destination.
    pub(crate) residual: Option<ColumnNumber>,
    /// Every term was verified to be a direct column when this projection was constructed.
    pub(crate) terms: &'selection [Scalar],
}

/// Bitmask of source ordinals referenced by a scalar expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SourceMask(pub u64);

/// Whether scalar execution can raise a lazy binding or pattern fault.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fallibility {
    /// Neither the operation nor its operands can raise a pattern or binding fault.
    Pure,
    /// The first reached fault must remain in authored order.
    Fallible,
}

/// Relative selectivity priority of a cell domain for equality and join keys (`File` is lowest).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct KeyPriority(pub u8);

/// Whether a conjunct yielded a finite literal symbol constraint for a target column.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ColumnWordsMatch {
    /// Conjunct constrained the column to literal symbol words appended to the buffer.
    Matched,
    /// Conjunct did not constrain the column to finite literal symbols.
    Unmatched,
}

/// Single-source candidate paired with its cell-domain selectivity priority.
pub(crate) struct ScoredCandidate {
    /// Selectivity priority of the constrained column's domain.
    pub priority: KeyPriority,
    /// Indexable candidate scan.
    pub candidate: Candidates,
}

/// The left-to-right prefix eligible for index lookup under the worker's scalar mapping.
#[derive(Debug)]
pub struct CandidateTerms<'a>(pub(crate) Vec<&'a Scalar>);

impl<'a> AsRef<[&'a Scalar]> for CandidateTerms<'a> {
    fn as_ref(&self) -> &[&'a Scalar] {
        &self.0
    }
}

/// Top-level conjunction leaves in evaluation order.
pub(crate) struct Conjuncts<'a>(pub Vec<&'a Scalar>);

/// How candidate selection checks whether a `CellKind::Symbol` literal is empty-spelled.
#[derive(Clone, Copy)]
pub(crate) enum EmptyFilter<'a> {
    /// Heuristic-only query that does not execute a postings scan.
    None,
    /// Active dictionary during `prepare` candidate planning.
    Dictionary(&'a Dictionary),
    /// Pre-resolved empty-spelling words during execution.
    Words(EmptySymbols),
}

/// A candidate expression, the source that must supply its index, and the empty-symbol filter.
pub(crate) struct SourcePredicate<'a>(pub &'a Scalar, pub SourceOrdinal, pub EmptyFilter<'a>);

/// A predicate scoped to one input column.
pub(crate) struct ColumnPredicate<'a>(pub &'a Scalar, pub SourceOrdinal, pub ColumnNumber);

/// A selection and its authored probe and count policy.
/// Conversion to an optional [`SeedProjection`] rejects non-select steps, probe and count
/// modes, computed projections and predicates without a closure origin equality.
#[derive(Debug)]
pub struct SeedJoin<'a, 'args>(pub &'a PreparedStep, pub &'args SelectArguments);

/// An output key whose input column must be recovered.
pub(crate) struct ProjectionKey<'a>(pub &'a Selection, pub ColumnNumber);
