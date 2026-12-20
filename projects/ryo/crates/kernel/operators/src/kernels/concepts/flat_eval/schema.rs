//! Pre-bound zero-recursion inner-loop check and projection instructions.
use crate::compare::schema::ScalarCell;
use crate::compare::types::{
    AnswerScope, BoundComparison, Comparator, Function, LiteralText, Membership, PredicateOutcome,
    RegexReason, Scalar, SymbolSet,
};
use crate::operator_catalog::collections::operators::select::types::{Candidates, Selection};
use crate::steps::types::SourceOrdinal;
use core::ops::{Deref, DerefMut};
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, CellWord, Count, RowNumber};

/// Inline capacity for stack-resident compiled checks and projections before spilling to `Vec`.
pub const INLINE_FLAT: usize = 16;

/// Empty-spelling symbol IDs in the active dictionary (`""` and optional reserved absent word).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EmptySymbols {
    /// No empty-spelling symbol IDs are present in the active dictionary.
    #[default]
    None,
    /// Exactly one empty-spelling symbol ID is present (no distinct pair exists).
    Single(CellWord),
    /// Both `""` and the reserved absent word are present with distinct IDs.
    Pair {
        /// Interned `""` symbol word.
        ordinary: CellWord,
        /// Reserved empty absent-word sentinel.
        absent: CellWord,
    },
}

/// Direct data or the address of a column in the active scan.
#[derive(Clone, Copy, Debug)]
pub(crate) enum FlatCol<'a> {
    /// Borrowed once at compile time, indexed directly in the row loop.
    Slice(&'a [CellWord]),
    /// Packed or translated data read by the scan's bound column service.
    Translated(usize),
}

/// Cell register index. Operands occupy consecutive slots starting at the destination.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Register(pub(crate) usize);

/// A translated read reached by the interpreter.
pub(crate) struct ColumnRequest {
    /// Input table in scan order.
    pub(crate) source: SourceOrdinal,
    /// Column within that table.
    pub(crate) column: usize,
    /// Selected row in the input table.
    pub(crate) row: RowNumber,
    /// Result register.
    pub(crate) dst: Register,
    /// Declared type of the result.
    pub(crate) kind: CellKind,
}

/// Absolute instruction offset, including the one-past-end return address.
#[derive(Clone, Copy, Debug)]
pub(crate) struct BranchTarget(pub(crate) usize);

/// Column inequality inverts equality even when one of the columns is absent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ComparisonInputs {
    /// Both operands are direct column reads.
    Columns,
    /// At least one operand is computed or literal.
    Values,
}

/// The program borrows immutable literals and contiguous slices, never expression nodes.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Op<'a> {
    /// Store a typed constant.
    Load(ScalarCell),
    /// Read the current source row from the specified column.
    Read(SourceOrdinal, FlatCol<'a>, CellKind),
    /// Fault only if execution reaches an unresolved column.
    Missing,
    /// Compare adjacent registers in their original domains.
    Compare(Comparator, ComparisonInputs),
    /// Normalize or negate the flag at the destination.
    Truth(PredicateOutcome),
    /// Normalize the flag and jump on the specified outcome.
    Branch(PredicateOutcome, BranchTarget),
    /// Return false if the preceding conjunct failed.
    Require,
    /// On equality store the membership result and skip later alternatives.
    Match(Membership, BranchTarget),
    /// Probe a prepared set using its null policy.
    Set(CellKind, &'a SymbolSet, Membership),
    /// Apply a bound predicate in the specified answer scope.
    Test(&'a BoundComparison, AnswerScope),
    /// Resolve and check a function before invocation.
    Prepare(Function, Count),
    /// Dispatch the selected function over consecutive registers.
    Call(Function, Count),
    /// Raise the original diagnostic after running its operands.
    Reject(&'a LiteralText, &'a RegexReason),
}

/// One bound scalar instruction.
#[derive(Clone, Copy, Debug)]
pub struct Instruction<'a> {
    /// First operand and result slot.
    pub(crate) dst: Register,
    /// Operation on the current register window.
    pub(crate) op: Op<'a>,
}

/// Output programs in authored order.
#[derive(Debug)]
pub struct ProjectionPrograms<'a>(pub(super) Vec<ScalarProgram<'a>>);

impl<'a> Deref for ProjectionPrograms<'a> {
    type Target = [ScalarProgram<'a>];

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for ProjectionPrograms<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

/// Stack-inline list of compiled `Instruction`s avoiding heap allocation for `<= INLINE_FLAT` checks.
#[derive(Debug)]
pub struct ScalarProgram<'a> {
    /// Fixed-capacity inline check slots (active when `wide` is empty).
    pub(super) slots: [Instruction<'a>; INLINE_FLAT],
    /// Number of populated leading entries in `slots` (`0..=INLINE_FLAT`).
    pub(super) len: Count,
    /// Heap spill buffer used only when more than `INLINE_FLAT` checks are present.
    pub(super) wide: Vec<Instruction<'a>>,
}

impl Default for ScalarProgram<'_> {
    #[inline]
    fn default() -> Self {
        Self {
            slots: [const {
                Instruction {
                    dst: Register(0),
                    op: Op::Missing,
                }
            }; INLINE_FLAT],
            len: Count(0_usize),
            wide: Vec::new(),
        }
    }
}

impl<'a> Deref for ScalarProgram<'a> {
    type Target = [Instruction<'a>];

    #[inline]
    fn deref(&self) -> &Self::Target {
        if self.wide.is_empty() {
            self.slots.get(..usize::from(self.len)).unwrap_or(&[])
        } else {
            self.wide.as_slice()
        }
    }
}

/// Constraint enforced before the first source is scanned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanExtent {
    /// No column has been prefiltered.
    Full,
    /// The bucket has already constrained this column.
    Bucket(ColumnNumber),
}

/// Predicate and source facts available to the scan planner.
#[derive(Debug, Clone, Copy)]
pub struct ScanFilter<'a> {
    /// Authored candidate index.
    pub authored: &'a Candidates,
    /// Complete predicate, including constraints handled by the index.
    pub condition: &'a Scalar,
    /// Number of input tables.
    pub input_count: Count,
    /// Constraints already applied to the first table.
    pub extent: ScanExtent,
    /// Empty-spelling symbol IDs in the active dictionary.
    pub empty: EmptySymbols,
}

/// Crate-internal wrapper for a [`ScanFilter`] built from [`Selection`].
pub(crate) struct SelectionFilter<'a>(pub(crate) ScanFilter<'a>);

impl<'a> From<(&'a Selection, Count, Option<ColumnNumber>, EmptySymbols)> for SelectionFilter<'a> {
    fn from(
        (selection, input_count, bucket, empty): (
            &'a Selection,
            Count,
            Option<ColumnNumber>,
            EmptySymbols,
        ),
    ) -> Self {
        Self(ScanFilter {
            authored: &selection.candidates,
            condition: &selection.condition,
            input_count,
            extent: bucket.map_or(ScanExtent::Full, ScanExtent::Bucket),
            empty,
        })
    }
}

/// File terms substitute the open file word and prepare calls after their arguments.
#[derive(Clone, Copy)]
pub(super) enum ColumnBindingScope {
    /// Read columns at the current row.
    Rows,
    /// Replace columns with this file word.
    File(CellWord),
}

/// Prepared candidate scan choice and residual compiled checks for a non-band select.
#[derive(Debug)]
pub struct SelectScanPlan<'a> {
    /// Effective candidate scan (falls back to `Candidates::All` when already bucketed).
    pub candidates: &'a Candidates,
    /// Compiled residual predicate checks (stack-inline up to `INLINE_FLAT`).
    pub checks: ScalarProgram<'a>,
}
