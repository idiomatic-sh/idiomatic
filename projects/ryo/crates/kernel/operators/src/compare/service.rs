//! Bind scalar predicates and evaluate prepared programs against worker cells.
use super::collections::functions;
use super::collections::functions::interface::{
    FunctionInput, FunctionKind, FunctionResult, FunctionsItem, PredicateInput, PredicateMode,
    ScalarFamily,
};
use super::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
#[cfg(test)]
use super::concepts::scalar_evaluation::interface::ScalarEvaluationServicePort;
#[cfg(test)]
use super::concepts::scalar_words::interface::ScalarWordsServicePort;
use super::schema::{DynamicPatternScope, ScalarCell};
#[cfg(test)]
use super::types::Membership;
use super::types::{
    AliasName, AliasSpelling, AnswerBank, AnswerPages, AnswerScope, AnswerSlot, BaseSymbolCount,
    BitMask, BlockIndex, BoundComparison, BoundFinite, BoundNumeric, BoundPredicate,
    BoundSuccessor, CachedDynamicPattern, DynamicPatternKey, ExpressionTree, LiteralWord, MadeText,
    NaturalKey, PageSlab, PlanExpression, Scalar, SharedExpression, SymbolSet, SymbolSetBlock,
};
use crate::compare::concepts::expression_binding::interface::ExpressionBindingServicePort;
use crate::compare::concepts::glob_compiler::interface::GlobCompilerServicePort as _;
use crate::compare::concepts::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::compare::concepts::scalar_dispatch::interface::ScalarDispatchServicePort;
use crate::compare::concepts::scalar_selection::interface::ScalarSelectionServicePort;
use crate::compare::interface::CompareServicePort;
use crate::compare::types::{Function, LiteralText, PredicateOutcome};
use crate::match_binding::interface::MatchBindingServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
#[cfg(test)]
use crate::operator_catalog::errors::InvalidPatternFault;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::interface::Resources;
use crate::run::types::OperatorsPoint;
use crate::scalar_match::interface::ScalarMatchServicePort;
use crate::steps::types::SourceOrdinal;
use instrumentation::Instruments;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{BodyMatch, TextBytes, TextCount, TextId};
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, CellWord, RowNumber};
#[cfg(test)]
use std::cmp::Ordering;
use std::sync::Arc;

impl From<String> for AliasName {
    fn from(value: String) -> Self {
        Self::from(AliasSpelling(value.into_boxed_str()))
    }
}
impl From<AliasName> for String {
    fn from(value: AliasName) -> Self {
        AliasSpelling::from(value).0.into_string()
    }
}
impl From<PlanExpression> for SharedExpression {
    fn from(value: PlanExpression) -> Self {
        Self::from(ExpressionTree(Arc::new(value)))
    }
}

/// The standard scalar selection preserves every authored function.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct FunctionItems;
impl FunctionItems {
    /// Select the complete standard vocabulary.
    #[must_use = "the selector must be supplied to the scalar worker"]
    pub const fn all() -> Self {
        Self
    }
}
impl ScalarSelectionServicePort for FunctionItems {
    fn select(&self, function: Function) -> Function {
        function
    }
}

/// Verify that the selected implementation agrees with the dispatch key.
fn item_name<T>(_: &T) -> Function
where
    T: FunctionsItem,
{
    T::NAME
}

/// Match the typed vocabulary exhaustively for planning and execution.
macro_rules! scalar_items {
    ($( $name:ident => $module:ident $( ( $dependency:ident ) )?, $kind:ident, $mode:ident; )+) => {
        macro_rules! dispatch {
            ($owner:expr, $selected:expr, $input:expr) => {
                match $selected {
                    $(Function::$name => {
                        let owner = $owner;
                        let item = functions::$module::factory::new(owner $(, owner.$dependency())?);
                        if item_name(&item) != $selected {
                            return Err(OperatorFault::WrongBinding);
                        }
                        item.apply($input)
                    },)+
                }
            };
        }
        impl From<Function> for PredicateMode {
            fn from(function: Function) -> Self {
                match function { $(Function::$name => Self::$mode,)+ }
            }
        }
        impl From<Function> for FunctionKind {
            fn from(function: Function) -> Self {
                match function { $(Function::$name => Self::$kind,)+ }
            }
        }
    };
}
scalar_items! {
    Camel => camel, MakeText, Direct;
    Concat => concat, MakeText, Direct;
    EndsWith => ends_with, Predicate, Direct;
    FloatTextGreaterOrEqual => float_text_gte, Predicate, TextOnly;
    GlobAny => glob_any(glob_compiler), Predicate, Patterns;
    IntegerSuccessor => integer_successor, Predicate, Direct;
    Kebab => kebab, MakeText, Direct;
    Lower => lower, MakeText, Direct;
    Matches => matches, Predicate, Pattern;
    NaturalLess => natural_lt, Predicate, Direct;
    NumericGreaterOrEqual => numeric_gte, Predicate, Direct;
    Pascal => pascal, MakeText, Direct;
    Snake => snake, MakeText, Direct;
    StartsWith => starts_with, Predicate, Direct;
}
impl<Owner: ObservationServicePort> ObservationServicePort for &Owner {
    type Kit = Owner::Kit;
    fn operation_observer(&self) -> &Self::Kit {
        (*self).operation_observer()
    }
}

impl<Owner> ScalarDispatchServicePort for Owner
where
    Owner: ScalarBindingsServicePort + ObservationServicePort,
    Owner::Selection: ScalarSelectionServicePort,
{
    fn apply(
        &self,
        selected: Function,
        input: FunctionInput<'_>,
    ) -> Result<FunctionResult, OperatorFault> {
        dispatch!(self, selected, input)
    }
    /// Check the selected function against the authored calling convention.
    fn scalar_function(&self, function: Function) -> Result<Function, OperatorFault> {
        let item = self.selected_functions().select(function);
        // GlobAny accepts a list. Binding, stopping and row evaluation must agree
        // on that calling convention even when both functions yield predicates.
        if PredicateMode::from(function) == PredicateMode::Patterns
            && PredicateMode::from(item) != PredicateMode::Patterns
        {
            return Err(OperatorFault::WrongBinding);
        }
        if FunctionKind::from(function) != FunctionKind::from(item) {
            return Err(OperatorFault::WrongBinding);
        }
        Ok(item)
    }
    /// Compile a scalar comparison with a right operand already resolved to bytes.
    fn bind_literal(
        &self,
        function: Function,
        bytes: TextBytes<'_>,
    ) -> Result<BoundComparison, OperatorFault> {
        self.prepare_predicate(
            self.scalar_function(function)?,
            PredicateInput::Single(bytes),
        )
    }
    /// Only predicates admit a fixed right operand.
    fn prepare_predicate(
        &self,
        selected: Function,
        input: PredicateInput<'_>,
    ) -> Result<BoundComparison, OperatorFault> {
        match self.apply(selected, FunctionInput::Bind(input))? {
            FunctionResult::Bound(comparison) => Ok(comparison),
            FunctionResult::Written => Err(OperatorFault::WrongTest),
        }
    }
    /// Return the spelling produced by the selected text writer.
    fn write(
        &self,
        selected: Function,
        values: &[TextBytes<'_>],
    ) -> Result<MadeText, OperatorFault> {
        let mut text = MadeText::default();
        match self.apply(selected, FunctionInput::Write(values, &mut text))? {
            FunctionResult::Written => Ok(text),
            FunctionResult::Bound(_) => Err(OperatorFault::WrongBinding),
        }
    }
}
/// Bind comparisons with a compiled literal side.
#[derive(Clone, Debug)]
pub(super) struct CompareService<I, Fns> {
    /// Root-selected scalar bindings and instrumentation.
    instruments: I,
    /// Scalar selection supplied by the caller for this worker.
    items: Fns,
}
impl<I: Instruments, Fns> ObservationServicePort for CompareService<I, Fns> {
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.instruments
    }
}

impl<I, Fns> ScalarBindingsServicePort for CompareService<I, Fns> {
    fn selected_functions(&self) -> &Fns {
        &self.items
    }
}
impl<I, Fns> ScalarFamily for CompareService<I, Fns> {
    type Selection = Fns;
}
impl<I: Instruments, Fns: ScalarSelectionServicePort> CompareService<I, Fns> {
    /// Use the selected instrumentation for binding. Row evaluation remains unobserved.
    pub(super) const fn new(items: Fns, instruments: I) -> Self {
        Self { instruments, items }
    }
}
impl<I: Instruments, F: ScalarSelectionServicePort> MatchBindingServicePort
    for CompareService<I, F>
{
    fn matcher<'a>(&'a self, file: &'a mut impl Resources) -> impl ScalarMatchServicePort + 'a {
        EvaluationBindingServicePort::evaluation(self, file)
    }
}

/// Reference evaluator for the unit tests, using the configured scalar bindings.
#[cfg(test)]
pub(crate) trait PureComparison:
    ScalarDispatchServicePort + EvaluationBindingServicePort
{
    /// Evaluate one bound expression against row cursors using pure literal binding (for unit tests).
    fn evaluate_row_pure<C>(
        &self,
        term: &Scalar,
        columns: &[Vec<C>],
        rows: &[RowNumber],
        res: &mut impl ScalarEvaluationServicePort,
    ) -> Result<ScalarCell, OperatorFault>
    where
        C: ColumnRead,
    {
        Ok(match term {
            Scalar::Column(source, column, kind) => {
                ScalarCell(*kind, read_row_cell(columns, rows, *source, *column)?)
            }
            Scalar::Value(kind, w) => ScalarCell(*kind, *w),
            Scalar::And(left, right) => ScalarCell::from(
                (verdict(self.evaluate_row_pure(left, columns, rows, res)?)
                    == PredicateOutcome::Holds)
                    && (verdict(self.evaluate_row_pure(right, columns, rows, res)?)
                        == PredicateOutcome::Holds),
            ),
            Scalar::Or(left, right) => ScalarCell::from(
                (verdict(self.evaluate_row_pure(left, columns, rows, res)?)
                    == PredicateOutcome::Holds)
                    || (verdict(self.evaluate_row_pure(right, columns, rows, res)?)
                        == PredicateOutcome::Holds),
            ),
            Scalar::Not(value) => ScalarCell::from(
                verdict(self.evaluate_row_pure(value, columns, rows, res)?)
                    == PredicateOutcome::Fails,
            ),
            Scalar::Compare(op, left, right) => {
                let left_value = self.evaluate_row_pure(left, columns, rows, res)?;
                let right_value = self.evaluate_row_pure(right, columns, rows, res)?;
                res.compare_cells(*op, left, right, left_value, right_value)
            }
            Scalar::Member(left, items, neg) => {
                let subject = self.evaluate_row_pure(left, columns, rows, res)?;
                let mut hit = false;
                for entry in items {
                    let alternative = self.evaluate_row_pure(entry, columns, rows, res)?;
                    if res.order_cells(subject, alternative) == Some(Ordering::Equal) {
                        hit = true;
                        break;
                    }
                }
                ScalarCell::from(hit == (*neg == Membership::Inside))
            }
            Scalar::MemberSet(left, kind, set, neg) => {
                let subject = self.evaluate_row_pure(left, columns, rows, res)?;
                res.evaluate_member_set(subject, *kind, set, *neg)
            }
            Scalar::Test(test, left, scope) => {
                let value = self.evaluate_row_pure(left, columns, rows, res)?;
                res.test_scalar(test, value, *scope, None)
            }
            Scalar::RejectedPattern(pattern, reason, arguments) => {
                for argument in arguments {
                    let _value = self.evaluate_row_pure(argument, columns, rows, res)?;
                }
                return Err(OperatorFault::InvalidPattern(Box::new(
                    InvalidPatternFault {
                        pattern: pattern.clone(),
                        reason: reason.as_ref().clone(),
                    },
                )));
            }
            Scalar::Call(function, arguments) => {
                let mut values = Vec::with_capacity(arguments.len());
                for argument in arguments {
                    values.push(self.evaluate_row_pure(argument, columns, rows, res)?);
                }
                let item = self.scalar_function(*function)?;
                match FunctionKind::from(item) {
                    FunctionKind::MakeText => res.make_text(item, &values)?,
                    FunctionKind::Predicate => {
                        let [left, right] = values[..] else {
                            return Err(OperatorFault::WrongBinding);
                        };
                        if PredicateMode::from(item) == PredicateMode::TextOnly
                            && spelling_id(right).is_none()
                        {
                            return Ok(ScalarCell::from(false));
                        }
                        let test =
                            self.bind_literal(*function, res.spelling(right).0.as_ref().into())?;
                        ScalarCell::from(res.matched(left.0, left.1, &test))
                    }
                }
            }
        })
    }
    /// Test a prepared predicate against source cursors in unit tests.
    fn selected_pure<C>(
        &self,
        predicate: &Scalar,
        columns: &[Vec<C>],
        rows: &[RowNumber],
        resources: &mut impl ScalarWordsServicePort,
    ) -> Result<PredicateOutcome, OperatorFault>
    where
        C: ColumnRead,
    {
        Ok(verdict(self.evaluate_row_pure(
            predicate,
            columns,
            rows,
            &mut self.evaluation(resources),
        )?))
    }
    /// Evaluate one output expression into the worker's word domain in unit tests.
    fn projected_pure<C>(
        &self,
        operand: &Scalar,
        columns: &[Vec<C>],
        rows: &[RowNumber],
        resources: &mut impl ScalarWordsServicePort,
    ) -> Result<CellWord, OperatorFault>
    where
        C: ColumnRead,
    {
        Ok(self
            .evaluate_row_pure(operand, columns, rows, &mut self.evaluation(resources))?
            .1)
    }
    /// Evaluate a dynamic `glob_any` or `matches` predicate with worker-local per-`TextId` caching.
    fn evaluate_dynamic_pattern(
        &self,
        function: Function,
        left: ScalarCell,
        right: ScalarCell,
        answers: &mut AnswerBank,
        res: &mut impl ScalarWordsServicePort,
    ) -> Result<ScalarCell, OperatorFault> {
        self.evaluation(res)
            .evaluate_dynamic_pattern(function, left, right, answers)
    }
}
#[cfg(test)]
impl<C: ScalarDispatchServicePort + EvaluationBindingServicePort> PureComparison for C {}
impl<I: Instruments, Fns: ScalarSelectionServicePort> CompareServicePort
    for CompareService<I, Fns>
{
    fn bind(
        &self,
        function: Function,
        right: TextBytes<'_>,
    ) -> Result<BoundComparison, OperatorFault> {
        let item = self.scalar_function(function)?;
        let start = self
            .operation_observer()
            .enter(OperatorsPoint::Bind(item).into());
        let result = self.prepare_predicate(item, PredicateInput::Single(right));
        self.operation_observer().leave(start, &[]);
        result
    }
    fn bind_globs(&self, patterns: &[LiteralText]) -> Result<BoundComparison, OperatorFault> {
        let item = self.scalar_function(Function::GlobAny)?;
        self.operation_observer()
            .measure(OperatorsPoint::Bind(item).into(), || {
                self.prepare_predicate(item, PredicateInput::Alternatives(patterns))
            })
    }
}

/// Compare one subject to the pre-bound literal without recompiling a pattern.
#[must_use = "the verdict determines whether the row is retained"]
pub fn holds(comparison: &BoundComparison, text: TextBytes<'_>) -> PredicateOutcome {
    let bytes = <&[u8]>::from(text);
    let answer = match comparison.as_ref() {
        BoundPredicate::Prefix(right) => bytes.starts_with(&right.0),
        BoundPredicate::Suffix(right) => bytes.ends_with(&right.0),
        BoundPredicate::Regex(regex) => regex.is_match(bytes),
        BoundPredicate::Globs(program) => {
            return program.holds(text);
        }
        BoundPredicate::Natural(right) => {
            NaturalKey(&String::from_utf8_lossy(bytes)) < NaturalKey(right.as_ref())
        }
        BoundPredicate::Numeric(right) => {
            matches!((BoundNumeric::from(text).0, right.0), (Some(left), Some(right)) if left >= right)
        }
        BoundPredicate::Finite(right) => {
            matches!((BoundFinite::from(text).0, right.0), (Some(left), Some(right)) if left >= right)
        }
        BoundPredicate::Successor(right) => {
            matches!((BoundSuccessor::from(text).0.and_then(|number| number.0.checked_add(1)), right.0), (Some(left), Some(next)) if left == next.0)
        }
    };
    if answer {
        PredicateOutcome::Holds
    } else {
        PredicateOutcome::Fails
    }
}

/// Clear a page slab, shrinking outlier allocations so peak file sizes do not pin RSS.
fn clear_slab(slab: &mut PageSlab) {
    slab.slots.clear();
    slab.tested.clear();
    slab.exceptions.clear();
    if slab.slots.capacity() > 32 {
        slab.slots.shrink_to(32);
    }
    if slab.tested.capacity() > 16 {
        slab.tested.shrink_to(16);
    }
    if slab.exceptions.capacity() > 8 {
        slab.exceptions.shrink_to(8);
    }
}

/// Maximum number of dynamically compiled patterns cached per tier (`base` / `local`) in one worker.
pub(super) const DYNAMIC_PATTERN_CACHE_CAP: usize = 4096;

/// Truncate file-local IDs (`>= base_count`) and per-file path answers at file end.
pub(crate) fn clear_local(bank: &mut AnswerBank) {
    for slot in bank.dirty_local.drain(..) {
        if let Some(pages) = bank.matchers.get_mut(slot.0) {
            clear_slab(&mut pages.local);
            pages.last_file = None;
        }
    }
    for key in bank.dirty_dynamic_base.drain(..) {
        if let Some(entry) = bank.dynamic_base.get_mut(&key) {
            entry.last_file = None;
        }
    }
    if !bank.dynamic_local.is_empty() {
        bank.dynamic_local.clear();
        if bank.dynamic_local.capacity() > 64 {
            bank.dynamic_local.shrink_to(64);
        }
    }
}

/// Ensure `bank`'s cached base verdicts belong to `dictionary`'s immutable frozen base.
pub(crate) fn sync_base(bank: &mut AnswerBank, dictionary: &Dictionary) {
    let current = dictionary.as_ref();
    if bank
        .base
        .as_ref()
        .is_some_and(|prev| BodyMatch::from((prev, current)) == BodyMatch::Shared)
    {
        return;
    }
    for pages in &mut bank.matchers {
        clear_slab(&mut pages.base);
        clear_slab(&mut pages.local);
        pages.last_file = None;
    }
    bank.dirty_local.clear();
    bank.dynamic_base.clear();
    bank.dynamic_local.clear();
    bank.dirty_dynamic_base.clear();
    bank.base_count =
        BaseSymbolCount(u32::try_from(u64::from(TextCount::from(current))).unwrap_or(u32::MAX));
    bank.base = Some(current.clone());
}

/// Allocate lock-free answer page slots for the regex/glob predicates in one worker’s private expression.
pub(crate) fn retain(expr: &mut Scalar, bank: &mut AnswerBank) {
    match expr {
        Scalar::Test(test, subject, scope) => {
            if matches!(
                test.as_ref(),
                BoundPredicate::Regex(_) | BoundPredicate::Globs(_)
            ) {
                let slot = AnswerSlot(bank.matchers.len());
                bank.matchers.push(AnswerPages::default());
                *scope = AnswerScope::Worker(slot);
            }
            retain(subject, bank);
        }
        Scalar::Compare(_, left, right) | Scalar::And(left, right) | Scalar::Or(left, right) => {
            retain(left, bank);
            retain(right, bank);
        }
        Scalar::Member(left, items, _) => {
            retain(left, bank);
            for item in items {
                retain(item, bank);
            }
        }
        Scalar::MemberSet(left, ..) | Scalar::Not(left) => retain(left, bank),
        Scalar::Call(_, operands) | Scalar::RejectedPattern(_, _, operands) => {
            for item in operands {
                retain(item, bank);
            }
        }
        Scalar::Column(..) | Scalar::Value(..) => {}
    }
}

/// Read a single cell from the opened source column cursors.
pub(crate) fn read_row_cell<C>(
    columns: &[Vec<C>],
    rows: &[RowNumber],
    source: SourceOrdinal,
    column: ColumnNumber,
) -> Result<CellWord, OperatorFault>
where
    C: ColumnRead,
{
    let index =
        usize::try_from(u32::from(column)).map_err(|_overflow| OperatorFault::MissingInput)?;
    let Some(cursor) = columns
        .get(usize::from(source))
        .and_then(|table| table.get(index))
    else {
        return Err(OperatorFault::MissingInput);
    };
    let Some(&row) = rows.get(usize::from(source)) else {
        return Err(OperatorFault::MissingInput);
    };
    Ok(cursor.at(row))
}

/// Whether a queried word was found in a [`super::types::SymbolSet`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MembershipHit {
    /// Word belongs to the set.
    Present,
    /// Word is absent from the set.
    Absent,
}

/// Expressions and snapshots share a single construction path for the sparse set.
/// Null is absent. Sort and deduplicate by raw word before indexing each block.
impl FromIterator<LiteralWord> for SymbolSet {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = LiteralWord>,
    {
        let mut sorted = iter
            .into_iter()
            .map(|word| word.0)
            .filter(|&word| word != u64::MAX)
            .collect::<Vec<_>>();
        sorted.sort_unstable();
        sorted.dedup();
        let mut blocks = Vec::new();
        for group in sorted.chunk_by(|left, right| left / 64 == right / 64) {
            if let Some(&first) = group.first() {
                let block = BlockIndex(first / 64);
                let bits = BitMask(
                    group
                        .iter()
                        .fold(0_u64, |acc, &word| acc | (1_u64 << (word % 64))),
                );
                blocks.push(SymbolSetBlock { block, bits });
            }
        }
        let dedup_words = sorted.into_iter().map(LiteralWord).collect::<Vec<_>>();
        SymbolSet {
            blocks: blocks.into(),
            words: dedup_words.into(),
        }
    }
}
/// Test whether `word` is present in a sparse `SymbolSet` bitmask.
#[inline]
pub(crate) fn symbol_set_contains(set: &SymbolSet, word: CellWord) -> MembershipHit {
    let raw = u64::from(word);
    let block = BlockIndex(raw / 64);
    let bit = 1_u64 << (raw % 64);
    let found = match set.blocks.as_ref() {
        [] => false,
        [only] => only.block == block && (only.bits.0 & bit) != 0,
        blocks => blocks
            .binary_search_by_key(&block, |entry| entry.block)
            .is_ok_and(|idx| {
                blocks
                    .get(idx)
                    .is_some_and(|entry| (entry.bits.0 & bit) != 0)
            }),
    };
    if found {
        MembershipHit::Present
    } else {
        MembershipHit::Absent
    }
}

/// Store a freshly compiled dynamic pattern into `answers` under its bounded base/local map.
pub(crate) fn store_dynamic_pattern(
    answers: &mut AnswerBank,
    key: DynamicPatternKey,
    scope: DynamicPatternScope,
    compiled: BoundComparison,
) {
    #[cfg(test)]
    {
        answers.dynamic_compilations.0 += 1;
    }
    match scope {
        DynamicPatternScope::Base => {
            if answers.dynamic_base.len() >= DYNAMIC_PATTERN_CACHE_CAP {
                answers.dynamic_base.clear();
                answers.dirty_dynamic_base.clear();
            }
            let _prev = answers.dynamic_base.insert(
                key,
                CachedDynamicPattern {
                    compiled,
                    last_file: None,
                },
            );
        }
        DynamicPatternScope::Local => {
            if answers.dynamic_local.len() >= DYNAMIC_PATTERN_CACHE_CAP {
                answers.dynamic_local.clear();
            }
            let _prev = answers.dynamic_local.insert(
                key,
                CachedDynamicPattern {
                    compiled,
                    last_file: None,
                },
            );
        }
    }
}

/// Regex engines share compiled instructions across clones and keep their mutable search caches per worker.
pub(crate) fn matcher(term: &Scalar) -> Option<&BoundComparison> {
    match term {
        Scalar::Test(test, subject, _) => {
            if matches!(
                test.as_ref(),
                BoundPredicate::Regex(_) | BoundPredicate::Globs(_)
            ) {
                Some(test)
            } else {
                matcher(subject)
            }
        }
        Scalar::Compare(_, left, right) | Scalar::And(left, right) | Scalar::Or(left, right) => {
            matcher(left).or_else(|| matcher(right))
        }
        Scalar::Not(value) | Scalar::MemberSet(value, ..) => matcher(value),
        Scalar::Member(value, list, _) => matcher(value).or_else(|| list.iter().find_map(matcher)),
        Scalar::Call(_, list) | Scalar::RejectedPattern(_, _, list) => {
            list.iter().find_map(matcher)
        }
        Scalar::Column(..) | Scalar::Value(..) => None,
    }
}

/// Copy a prepared expression into a worker with private matcher caches.
pub(crate) fn fork(term: &Scalar) -> Scalar {
    let boxed = |inner: &Scalar| Box::new(fork(inner));
    match term {
        Scalar::Column(source, column, kind) => Scalar::Column(*source, *column, *kind),
        Scalar::Value(kind, value) => Scalar::Value(*kind, *value),
        Scalar::Test(test, subject, _) => Scalar::Test(
            BoundComparison::from(test.as_ref().clone()),
            boxed(subject),
            AnswerScope::Shared,
        ),
        Scalar::Compare(op, left, right) => Scalar::Compare(*op, boxed(left), boxed(right)),
        Scalar::And(left, right) => Scalar::And(boxed(left), boxed(right)),
        Scalar::Or(left, right) => Scalar::Or(boxed(left), boxed(right)),
        Scalar::Not(inner) => Scalar::Not(boxed(inner)),
        Scalar::Member(inner, list, negated) => {
            Scalar::Member(boxed(inner), list.iter().map(fork).collect(), *negated)
        }
        Scalar::MemberSet(inner, kind, set, negated) => {
            Scalar::MemberSet(boxed(inner), *kind, set.clone(), *negated)
        }
        Scalar::RejectedPattern(pattern, reason, arguments) => Scalar::RejectedPattern(
            pattern.clone(),
            Arc::clone(reason),
            arguments.iter().map(fork).collect(),
        ),
        Scalar::Call(name, list) => Scalar::Call(*name, list.iter().map(fork).collect()),
    }
}

/// Only the true flag admits a row.
pub(crate) fn verdict(value: ScalarCell) -> PredicateOutcome {
    if value.0 == CellKind::Flag && u64::from(value.1) == 1 {
        PredicateOutcome::Holds
    } else {
        PredicateOutcome::Fails
    }
}

/// Only an addressable symbol has a dictionary spelling.
pub(crate) fn spelling_id(value: ScalarCell) -> Option<TextId> {
    let Ok(id) = u32::try_from(u64::from(value.1)) else {
        return None;
    };
    (value.0 == CellKind::Symbol).then_some(id.into())
}

impl<C: CompareServicePort> ExpressionBindingServicePort for C {
    fn bind_expression(
        &self,
        function: Function,
        right: TextBytes<'_>,
    ) -> Result<BoundComparison, OperatorFault> {
        self.bind(function, right)
    }
}
