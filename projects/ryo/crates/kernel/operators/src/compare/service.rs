// ignore: idiomatic.arch/file-length - compare::service owns CompareService, scalar evaluation, SymbolSet, and lock-free 2-bit AnswerPages as one cohesive scalar-evaluation module
//! Borrow the scalar expression shared by prepared comparisons.
use super::types::{AliasName, AliasSpelling, ExpressionTree, PlanExpression, SharedExpression};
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
        Self::from(ExpressionTree(std::sync::Arc::new(value)))
    }
}

/// Read the expression used by every clone of this logical operand.
#[must_use = "the expression supplies the shared operand to bind"]
pub fn expression(expression: &SharedExpression) -> &PlanExpression {
    &expression.as_ref().0
}

use super::collections::functions::{
    self,
    interface::{
        FunctionInput, FunctionKind, FunctionResult, FunctionsItem as _, PredicateInput,
        PredicateMode,
    },
};
use super::types::{BoundComparison, BoundPredicate};
use crate::compare::concepts::scalar_dispatch::interface::ScalarDispatchServicePort;
use crate::compare::concepts::scalar_selection::interface::ScalarSelectionServicePort;
use crate::compare::interface::CompareServicePort;
use crate::compare::types::Function;
use crate::compare::types::{LiteralText, PredicateOutcome};
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments;
use ryo_symbols::lookup::types::TextBytes;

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
    T: functions::interface::FunctionsItem,
{
    T::NAME
}

/// Only the glob item needs the pattern compiler. All items share the worker observer.
macro_rules! selected_item {
    (glob_any, $owner:expr) => {
        functions::glob_any::factory::new($owner, $owner.glob_compiler())
    };
    ($module:ident, $owner:expr) => {
        functions::$module::factory::new($owner)
    };
}

/// Match the typed vocabulary exhaustively for planning and execution.
macro_rules! scalar_items {
    ($( $name:ident => $module:ident, $kind:ident, $mode:ident; )+) => {
        macro_rules! dispatch {
            ($owner:expr, $selected:expr, $input:expr) => {
                match $selected {
                    $(Function::$name => {
                        let item = selected_item!($module, $owner);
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
    GlobAny => glob_any, Predicate, Patterns;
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
impl<I: Instruments, Fns: ScalarSelectionServicePort> ScalarDispatchServicePort
    for ScalarFunctions<I, Fns>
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
        let item = self.items.select(function);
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
        self.prepare(
            self.scalar_function(function)?,
            PredicateInput::Single(bytes),
        )
    }
    /// Only predicates admit a fixed right operand.
    fn prepare(
        &self,
        selected: Function,
        input: PredicateInput<'_>,
    ) -> Result<BoundComparison, OperatorFault> {
        match self.apply(selected, FunctionInput::Bind(input))? {
            FunctionResult::Bound(comparison) => Ok(comparison),
            FunctionResult::Written => Err(OperatorFault::WrongTest),
        }
    }
    /// Write into the caller's scratch storage.
    fn write(
        &self,
        selected: Function,
        values: &[TextBytes<'_>],
        scratch: &mut super::types::MadeText,
    ) -> Result<(), OperatorFault> {
        match self.apply(selected, FunctionInput::Write(values, scratch))? {
            FunctionResult::Written => Ok(()),
            FunctionResult::Bound(_) => Err(OperatorFault::WrongBinding),
        }
    }
}
/// Primitive scalar bindings and text writers selected for a worker or stop evaluation.
#[derive(Clone, Debug)]
pub struct ScalarFunctions<I, Fns = FunctionItems> {
    /// Closed scalar collection chosen with this worker.
    items: Fns,
    /// Observer chosen by the service constructing these scalar operations.
    instruments: I,
}

impl<I: Instruments, Fns>
    crate::operator_catalog::concepts::observation::interface::ObservationServicePort
    for ScalarFunctions<I, Fns>
{
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.instruments
    }
}
impl<I: Instruments, Fns>
    crate::operator_catalog::concepts::observation::interface::ObservationServicePort
    for &ScalarFunctions<I, Fns>
{
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.instruments
    }
}
impl<I: Instruments, Fns: ScalarSelectionServicePort> ScalarFunctions<I, Fns> {
    /// Install the composition root's scalar instrumentation.
    pub(crate) const fn new(items: Fns, instruments: I) -> Self {
        Self { items, instruments }
    }
    /// Borrow the recorder used by the enclosing service.
    pub(crate) const fn instruments(&self) -> &I {
        &self.instruments
    }
    /// Apply a text-producing scalar function after all operands have been evaluated.
    pub(crate) fn make_text(
        &self,
        selected: Function,
        values: &[ScalarCell],
        res: &mut impl ScalarWordsServicePort,
    ) -> Result<ScalarCell, OperatorFault>
    where
        I: Instruments,
    {
        let mut scratch = super::types::MadeText::default();
        if let [value] = values[..] {
            self.write(
                selected,
                &[spelling(value, res).0.as_ref().into()],
                &mut scratch,
            )?;
        } else {
            let pieces = values
                .iter()
                .map(|value| spelling(*value, res).0.into_owned())
                .collect::<Vec<_>>();
            let inputs = pieces
                .iter()
                .map(|piece| piece.as_slice().into())
                .collect::<Vec<_>>();
            self.write(selected, &inputs, &mut scratch)?;
        }
        Ok(ScalarCell(
            CellKind::Symbol,
            u64::from(u32::from(res.intern_word(scratch.0.as_slice().into()))).into(),
        ))
    }
    /// Evaluate one file-constant expression using `file` for every column and pure literal binding.
    fn evaluate_file(
        &self,
        term: &Scalar,
        file: CellWord,
        res: &mut impl ScalarWordsServicePort,
    ) -> Result<ScalarCell, OperatorFault>
    where
        I: Instruments,
    {
        Ok(match term {
            Scalar::Column(_, _, kind) => ScalarCell(*kind, file),
            Scalar::Value(kind, w) => ScalarCell(*kind, *w),
            Scalar::And(left, right) => ScalarCell::from(
                (verdict(self.evaluate_file(left, file, res)?) == PredicateOutcome::Holds)
                    && (verdict(self.evaluate_file(right, file, res)?) == PredicateOutcome::Holds),
            ),
            Scalar::Or(left, right) => ScalarCell::from(
                (verdict(self.evaluate_file(left, file, res)?) == PredicateOutcome::Holds)
                    || (verdict(self.evaluate_file(right, file, res)?) == PredicateOutcome::Holds),
            ),
            Scalar::Not(value) => ScalarCell::from(
                verdict(self.evaluate_file(value, file, res)?) == PredicateOutcome::Fails,
            ),
            Scalar::Compare(op, left, right) => {
                let left_value = self.evaluate_file(left, file, res)?;
                let right_value = self.evaluate_file(right, file, res)?;
                compare_cells(*op, left, right, left_value, right_value, res)
            }
            Scalar::Member(left, items, neg) => {
                let subject = self.evaluate_file(left, file, res)?;
                let mut hit = false;
                for entry in items {
                    let alternative = self.evaluate_file(entry, file, res)?;
                    if compare(subject, alternative, res) == Some(std::cmp::Ordering::Equal) {
                        hit = true;
                        break;
                    }
                }
                ScalarCell::from(hit == (*neg == super::types::Membership::Inside))
            }
            Scalar::MemberSet(left, kind, set, neg) => {
                let subject = self.evaluate_file(left, file, res)?;
                evaluate_member_set(subject, *kind, set, *neg, res)
            }
            Scalar::Test(test, left, scope) => {
                let value = self.evaluate_file(left, file, res)?;
                test_scalar(test, value, *scope, None, res)
            }
            Scalar::RejectedPattern(pattern, reason, arguments) => {
                for argument in arguments {
                    let _value = self.evaluate_file(argument, file, res)?;
                }
                return Err(OperatorFault::InvalidPattern(Box::new(
                    crate::operator_catalog::errors::InvalidPatternFault {
                        pattern: pattern.clone(),
                        reason: reason.as_ref().clone(),
                    },
                )));
            }
            Scalar::Call(function, arguments) => {
                let mut values = Vec::with_capacity(arguments.len());
                for argument in arguments {
                    values.push(self.evaluate_file(argument, file, res)?);
                }
                let item = self.scalar_function(*function)?;
                match FunctionKind::from(item) {
                    FunctionKind::MakeText => self.make_text(item, &values, res)?,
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
                            self.bind_literal(*function, spelling(right, res).0.as_ref().into())?;
                        ScalarCell::from(matched(left, &test, res))
                    }
                }
            }
        })
    }
    /// File-constant conjuncts use the file's path word in every file column position when the
    /// step's `file_domain` guarantees every `CellKind::File` cell equals `file` (`SingleFileClean`).
    /// Under `General`, only column-free constant conjuncts may reject without reading rows.
    pub(crate) fn file_rejection<'a>(
        &self,
        predicate: &'a Scalar,
        file: CellWord,
        file_domain: crate::operands::types::FileDomain,
        words: &mut impl ScalarWordsServicePort,
    ) -> Option<&'a Scalar>
    where
        I: Instruments,
    {
        match predicate {
            Scalar::And(left, right) => self
                .file_rejection(left, file, file_domain, words)
                .or_else(|| self.file_rejection(right, file, file_domain, words)),
            Scalar::Value(..) => None,
            term if row_column(term, file_domain).is_none() => {
                let value = self.evaluate_file(term, file, words);
                match value {
                    Ok(value) if verdict(value) == PredicateOutcome::Fails => Some(term),
                    _ => None,
                }
            }
            Scalar::Column(..)
            | Scalar::Compare(..)
            | Scalar::Or(..)
            | Scalar::Not(..)
            | Scalar::Member(..)
            | Scalar::MemberSet(..)
            | Scalar::Test(..)
            | Scalar::RejectedPattern(..)
            | Scalar::Call(..) => None,
        }
    }
    /// Evaluate one bound expression against row cursors using pure literal binding (for unit tests).
    #[cfg(test)]
    fn evaluate_row_pure<C>(
        &self,
        term: &Scalar,
        columns: &[Vec<C>],
        rows: &[RowNumber],
        res: &mut impl ScalarWordsServicePort,
    ) -> Result<ScalarCell, OperatorFault>
    where
        C: ColumnRead,
        I: Instruments,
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
                compare_cells(*op, left, right, left_value, right_value, res)
            }
            Scalar::Member(left, items, neg) => {
                let subject = self.evaluate_row_pure(left, columns, rows, res)?;
                let mut hit = false;
                for entry in items {
                    let alternative = self.evaluate_row_pure(entry, columns, rows, res)?;
                    if compare(subject, alternative, res) == Some(std::cmp::Ordering::Equal) {
                        hit = true;
                        break;
                    }
                }
                ScalarCell::from(hit == (*neg == super::types::Membership::Inside))
            }
            Scalar::MemberSet(left, kind, set, neg) => {
                let subject = self.evaluate_row_pure(left, columns, rows, res)?;
                evaluate_member_set(subject, *kind, set, *neg, res)
            }
            Scalar::Test(test, left, scope) => {
                let value = self.evaluate_row_pure(left, columns, rows, res)?;
                test_scalar(test, value, *scope, None, res)
            }
            Scalar::RejectedPattern(pattern, reason, arguments) => {
                for argument in arguments {
                    let _value = self.evaluate_row_pure(argument, columns, rows, res)?;
                }
                return Err(OperatorFault::InvalidPattern(Box::new(
                    crate::operator_catalog::errors::InvalidPatternFault {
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
                    FunctionKind::MakeText => self.make_text(item, &values, res)?,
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
                            self.bind_literal(*function, spelling(right, res).0.as_ref().into())?;
                        ScalarCell::from(matched(left, &test, res))
                    }
                }
            }
        })
    }
    /// Test a prepared predicate against source cursors in unit tests.
    #[cfg(test)]
    pub(crate) fn selected_pure<C>(
        &self,
        predicate: &Scalar,
        columns: &[Vec<C>],
        rows: &[RowNumber],
        resources: &mut impl ScalarWordsServicePort,
    ) -> Result<PredicateOutcome, OperatorFault>
    where
        C: ColumnRead,
        I: Instruments,
    {
        Ok(verdict(
            self.evaluate_row_pure(predicate, columns, rows, resources)?,
        ))
    }
    /// Evaluate one output expression into the worker's word domain in unit tests.
    #[cfg(test)]
    pub(crate) fn projected_pure<C>(
        &self,
        operand: &Scalar,
        columns: &[Vec<C>],
        rows: &[RowNumber],
        resources: &mut impl ScalarWordsServicePort,
    ) -> Result<CellWord, OperatorFault>
    where
        C: ColumnRead,
        I: Instruments,
    {
        Ok(self.evaluate_row_pure(operand, columns, rows, resources)?.1)
    }
}
/// Factory for comparisons with a compiled literal side.
#[derive(Clone, Debug)]
pub struct CompareService<I, Fns = FunctionItems> {
    /// Root-selected scalar bindings and instrumentation.
    functions: ScalarFunctions<I, Fns>,
}
impl<I, Fns> crate::compare::concepts::scalar_bindings::interface::ScalarBindingsServicePort
    for CompareService<I, Fns>
{
    fn selected_functions(&self) -> &Fns {
        &self.functions.items
    }
}
impl<I, Fns> functions::interface::ScalarFamily for CompareService<I, Fns> {
    type Selection = Fns;
}
impl<I: Instruments, Fns: ScalarSelectionServicePort> CompareService<I, Fns> {
    /// Use the selected instrumentation for binding. Row evaluation remains unobserved.
    pub const fn new(items: Fns, instruments: I) -> Self {
        Self {
            functions: ScalarFunctions::new(items, instruments),
        }
    }

    /// Evaluate a dynamic `glob_any` or `matches` predicate with worker-local per-`TextId` caching.
    #[cfg(test)]
    pub(crate) fn evaluate_dynamic_pattern(
        &self,
        function: Function,
        left: ScalarCell,
        right: ScalarCell,
        answers: &mut super::types::AnswerBank,
        res: &mut impl ScalarWordsServicePort,
    ) -> Result<ScalarCell, OperatorFault> {
        let Some(slot) = lookup_dynamic_pattern_slot(function, right, answers, res) else {
            let test = self.bind(function, spelling(right, res).0.as_ref().into())?;
            return Ok(ScalarCell::from(matched(left, &test, res)));
        };
        if slot.state == DynamicPatternState::Missing {
            let compiled = self.bind(function, TextBytes::from(&res.symbols()[slot.key.symbol]))?;
            store_dynamic_pattern(answers, slot.key, slot.scope, compiled);
        }
        Ok(
            eval_cached_dynamic_pattern(answers, slot.key, slot.scope, left, res)
                .unwrap_or_else(|| ScalarCell::from(false)),
        )
    }
}
impl<I: Instruments, Fns: ScalarSelectionServicePort> CompareServicePort
    for CompareService<I, Fns>
{
    fn bind(
        &self,
        function: Function,
        right: TextBytes<'_>,
    ) -> Result<BoundComparison, OperatorFault> {
        let item = self.functions.scalar_function(function)?;
        let start = self
            .functions
            .instruments()
            .enter(crate::run::types::OperatorsPoint::Bind(item).into());
        let result = self.functions.prepare(item, PredicateInput::Single(right));
        self.functions.instruments().leave(start, &[]);
        result
    }
    fn bind_globs(&self, patterns: &[LiteralText]) -> Result<BoundComparison, OperatorFault> {
        let item = self.functions.scalar_function(Function::GlobAny)?;
        self.functions.instruments().measure(
            crate::run::types::OperatorsPoint::Bind(item).into(),
            || {
                self.functions
                    .prepare(item, PredicateInput::Alternatives(patterns))
            },
        )
    }
}

/// Compare one subject to the pre-bound literal without recompiling a pattern.
#[must_use = "the verdict determines whether the row is retained"]
pub fn holds(comparison: &BoundComparison, text: TextBytes<'_>) -> PredicateOutcome {
    use super::types::{BoundFinite, BoundNumeric, BoundSuccessor, NaturalKey};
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

/// Invert a cached predicate outcome when a page exception bit is set.
fn flip_outcome(outcome: PredicateOutcome) -> PredicateOutcome {
    match outcome {
        PredicateOutcome::Holds => PredicateOutcome::Fails,
        PredicateOutcome::Fails => PredicateOutcome::Holds,
    }
}

/// Symbol offset indexed inside a [`super::types::PageSlab`].
#[derive(Clone, Copy)]
struct SymbolOffset(usize);

/// Whether a [`super::types::PageSlab`] lookup served a cached verdict or evaluated the matcher.
#[derive(Clone, Copy, PartialEq, Eq)]
enum CacheFill {
    /// Verdict was already stored in the 2-bit page slab.
    Hit,
    /// Matcher ran for an unseen symbol and populated the 2-bit slot.
    Evaluated,
}

/// Outcome and cache status returned by [`lookup_slab`].
#[derive(Clone, Copy)]
struct LookupVerdict {
    /// Predicate verdict for the queried symbol.
    outcome: PredicateOutcome,
    /// Whether the underlying matcher ran on this lookup.
    fill: CacheFill,
}

/// Look up or populate one 2-bit verdict in a sparse 512-symbol `PageSlab`.
fn lookup_slab(
    slab: &mut super::types::PageSlab,
    id: SymbolOffset,
    test: impl FnOnce() -> PredicateOutcome,
) -> LookupVerdict {
    let page = id.0 / 512;
    let word = (id.0 % 512) / 64;
    let bit = 1_u64 << (id.0 % 64);
    if slab.slots.len() <= page {
        slab.slots.resize(page + 1, super::types::PageSlot(0));
    }
    let slot = slab.slots.get(page).copied().unwrap_or_default().0;
    if slot == 0 {
        let answer = test();
        let mut seen = super::types::PageBits::default();
        if let Some(slot_word) = seen.0.get_mut(word) {
            slot_word.0 = bit;
        }
        slab.tested.push(super::types::TestedPage {
            seen,
            default: answer,
            exceptions: None,
        });
        if let Ok(encoded) = u32::try_from(slab.tested.len())
            && let Some(dest) = slab.slots.get_mut(page)
        {
            *dest = super::types::PageSlot(encoded);
        }
        return LookupVerdict {
            outcome: answer,
            fill: CacheFill::Evaluated,
        };
    }
    let slot_idx = usize::try_from(slot).unwrap_or(1).saturating_sub(1);
    let Some(entry) = slab.tested.get(slot_idx) else {
        return LookupVerdict {
            outcome: test(),
            fill: CacheFill::Evaluated,
        };
    };
    if entry.seen.0.get(word).is_some_and(|bits| bits.0 & bit != 0) {
        let opposite = entry.exceptions.is_some_and(|index| {
            let exc_idx = usize::try_from(index.get()).unwrap_or(1).saturating_sub(1);
            slab.exceptions
                .get(exc_idx)
                .and_then(|bits| bits.0.get(word))
                .is_some_and(|bits| bits.0 & bit != 0)
        });
        let outcome = if opposite {
            flip_outcome(entry.default)
        } else {
            entry.default
        };
        return LookupVerdict {
            outcome,
            fill: CacheFill::Hit,
        };
    }
    let default = entry.default;
    let exceptions = entry.exceptions;
    let answer = test();
    if answer != default {
        let exc_idx = if let Some(index) = exceptions {
            usize::try_from(index.get()).unwrap_or(1).saturating_sub(1)
        } else {
            let next_idx = slab.exceptions.len();
            slab.exceptions.push(super::types::PageBits::default());
            if let Ok(encoded) = u32::try_from(next_idx + 1)
                && let Some(page_entry) = slab.tested.get_mut(slot_idx)
            {
                page_entry.exceptions = std::num::NonZeroU32::new(encoded);
            }
            next_idx
        };
        if let Some(bits) = slab
            .exceptions
            .get_mut(exc_idx)
            .and_then(|arr| arr.0.get_mut(word))
        {
            bits.0 |= bit;
        }
    }
    if let Some(slot_word) = slab
        .tested
        .get_mut(slot_idx)
        .and_then(|page_entry| page_entry.seen.0.get_mut(word))
    {
        slot_word.0 |= bit;
    }
    LookupVerdict {
        outcome: answer,
        fill: CacheFill::Evaluated,
    }
}

/// Clear a page slab, shrinking outlier allocations so peak file sizes do not pin RSS.
fn clear_slab(slab: &mut super::types::PageSlab) {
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
const DYNAMIC_PATTERN_CACHE_CAP: usize = 4096;

/// Truncate file-local IDs (`>= base_count`) and per-file path answers at file end.
pub(crate) fn clear_local(bank: &mut super::types::AnswerBank) {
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
fn sync_base(
    bank: &mut super::types::AnswerBank,
    dictionary: &ryo_symbols::intern::types::Dictionary,
) {
    let current = dictionary.as_ref();
    if bank.base.as_ref().is_some_and(|prev| {
        ryo_symbols::lookup::types::BodyMatch::from((prev, current))
            == ryo_symbols::lookup::types::BodyMatch::Shared
    }) {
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
    bank.base_count = super::types::BaseSymbolCount(
        u32::try_from(u64::from(ryo_symbols::lookup::types::TextCount::from(
            current,
        )))
        .unwrap_or(u32::MAX),
    );
    bank.base = Some(current.clone());
}

/// Allocate lock-free answer page slots for the regex/glob predicates in one worker’s private expression.
pub(crate) fn retain(expr: &mut Scalar, bank: &mut super::types::AnswerBank) {
    match expr {
        Scalar::Test(test, subject, scope) => {
            if matches!(
                test.as_ref(),
                BoundPredicate::Regex(_) | BoundPredicate::Globs(_)
            ) {
                let slot = super::types::AnswerSlot(bank.matchers.len());
                bank.matchers.push(super::types::AnswerPages::default());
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

use super::concepts::scalar_words::interface::ScalarWordsServicePort;
use super::constants::{FALSE, TRUE};
use super::schema::{ScalarCell, WordSpelling};
use super::types::{AnswerScope, Comparator, Scalar};
use crate::steps::types::SourceOrdinal;

use ryo_table::{
    column_read::interface::ColumnReadServicePort as ColumnRead,
    table::{
        schema::ColumnNumber,
        types::{CellKind, CellWord, RowNumber},
    },
};
use std::borrow::Cow;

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

/// Compare two evaluated cells according to the authored comparator and source kinds.
pub(crate) fn compare_cells(
    op: Comparator,
    left_term: &Scalar,
    right_term: &Scalar,
    left_value: ScalarCell,
    right_value: ScalarCell,
    res: &mut impl ScalarWordsServicePort,
) -> ScalarCell {
    let result = if matches!(
        (left_term, right_term),
        (Scalar::Column(..), Scalar::Column(..))
    ) && left_value.0 == right_value.0
        && matches!(op, Comparator::Equal | Comparator::NotEqual)
    {
        (left_value.1 == right_value.1 && u64::from(left_value.1) != u64::MAX)
            == (op == Comparator::Equal)
    } else if left_value.0 == right_value.0
        && matches!(op, Comparator::Equal | Comparator::NotEqual)
        && matches!(
            left_value.0,
            CellKind::Symbol | CellKind::Number | CellKind::Node | CellKind::Span | CellKind::Flag
        )
    {
        if u64::from(left_value.1) == u64::MAX || u64::from(right_value.1) == u64::MAX {
            false
        } else {
            (left_value.1 == right_value.1) == (op == Comparator::Equal)
        }
    } else {
        compare(left_value, right_value, res).is_some_and(|order| match op {
            Comparator::Equal => order.is_eq(),
            Comparator::NotEqual => order.is_ne(),
            Comparator::Less => order.is_lt(),
            Comparator::LessOrEqual => order.is_le(),
            Comparator::Greater => order.is_gt(),
            Comparator::GreaterOrEqual => order.is_ge(),
        })
    };
    ScalarCell::from(result)
}

/// Whether a queried word was found in a [`super::types::SymbolSet`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MembershipHit {
    /// Word belongs to the set.
    Present,
    /// Word is absent from the set.
    Absent,
}

/// Build a sparse 64-bit word bitmask set from a slice of [`super::types::LiteralWord`]s.
pub(crate) fn build_symbol_set_literals(
    words: &[super::types::LiteralWord],
) -> super::types::SymbolSet {
    let mut sorted = words
        .iter()
        .map(|word| word.0)
        .filter(|&word| word != u64::MAX)
        .collect::<Vec<_>>();
    sorted.sort_unstable();
    sorted.dedup();
    let mut blocks = Vec::new();
    for group in sorted.chunk_by(|left, right| left / 64 == right / 64) {
        if let Some(&first) = group.first() {
            let block = super::types::BlockIndex(first / 64);
            let bits = super::types::BitMask(
                group
                    .iter()
                    .fold(0_u64, |acc, &word| acc | (1_u64 << (word % 64))),
            );
            blocks.push(super::types::WordBlock { block, bits });
        }
    }
    let dedup_words = sorted
        .into_iter()
        .map(super::types::LiteralWord)
        .collect::<Vec<_>>();
    super::types::SymbolSet {
        blocks: blocks.into(),
        words: dedup_words.into(),
    }
}

/// Build a sparse 64-bit word bitmask set from a list of homogeneous constant words.
pub(crate) fn build_symbol_set(words: &[CellWord]) -> super::types::SymbolSet {
    let mut sorted = words
        .iter()
        .map(|word| u64::from(*word))
        .filter(|&word| word != u64::MAX)
        .collect::<Vec<_>>();
    sorted.sort_unstable();
    sorted.dedup();
    let mut blocks = Vec::new();
    for group in sorted.chunk_by(|left, right| left / 64 == right / 64) {
        if let Some(&first) = group.first() {
            let block = super::types::BlockIndex(first / 64);
            let bits = super::types::BitMask(
                group
                    .iter()
                    .fold(0_u64, |acc, &word| acc | (1_u64 << (word % 64))),
            );
            blocks.push(super::types::WordBlock { block, bits });
        }
    }
    let dedup_words = sorted
        .into_iter()
        .map(super::types::LiteralWord)
        .collect::<Vec<_>>();
    super::types::SymbolSet {
        blocks: blocks.into(),
        words: dedup_words.into(),
    }
}

/// Test whether `word` is present in a sparse `SymbolSet` bitmask.
#[inline]
pub(crate) fn symbol_set_contains(set: &super::types::SymbolSet, word: CellWord) -> MembershipHit {
    let raw = u64::from(word);
    let block = super::types::BlockIndex(raw / 64);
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

/// Evaluate `Scalar::MemberSet` using the O(1)/O(log B) bitset on matching kinds and exact fallback otherwise.
pub(crate) fn evaluate_member_set(
    subject: ScalarCell,
    set_kind: CellKind,
    set: &super::types::SymbolSet,
    membership: super::types::Membership,
    res: &mut impl ScalarWordsServicePort,
) -> ScalarCell {
    if u64::from(subject.1) == u64::MAX {
        return ScalarCell::from(membership == super::types::Membership::Outside);
    }
    let hit = if subject.0 == set_kind {
        symbol_set_contains(set, subject.1) == MembershipHit::Present
    } else {
        set.words.iter().any(|&word| {
            compare(subject, ScalarCell(set_kind, word.0.into()), res)
                == Some(std::cmp::Ordering::Equal)
        })
    };
    ScalarCell::from(match membership {
        super::types::Membership::Inside => hit,
        super::types::Membership::Outside | super::types::Membership::OutsidePresent => !hit,
    })
}

/// Evaluate a pre-bound predicate test against an already evaluated cell.
pub(crate) fn test_scalar(
    test: &BoundComparison,
    value: ScalarCell,
    scope: AnswerScope,
    answers: Option<&mut super::types::AnswerBank>,
    res: &mut impl ScalarWordsServicePort,
) -> ScalarCell {
    if let (AnswerScope::Worker(slot), Some(bank)) = (scope, answers) {
        if let Some(id) = spelling_id(value) {
            sync_base(bank, res.symbols());
            let raw_id = u32::from(id);
            let base_count = bank.base_count.0;
            let Some(pages) = bank.matchers.get_mut(slot.0) else {
                return ScalarCell::from(matched(value, test, res));
            };
            let lookup = if raw_id < base_count {
                let offset = SymbolOffset(usize::try_from(raw_id).unwrap_or(usize::MAX));
                lookup_slab(&mut pages.base, offset, || {
                    holds(test, TextBytes::from(&res.symbols()[id]))
                })
            } else {
                let was_clean = pages.local.slots.is_empty() && pages.last_file.is_none();
                let offset =
                    SymbolOffset(usize::try_from(raw_id - base_count).unwrap_or(usize::MAX));
                let result = lookup_slab(&mut pages.local, offset, || {
                    holds(test, TextBytes::from(&res.symbols()[id]))
                });
                if was_clean {
                    bank.dirty_local.push(slot);
                }
                result
            };
            if lookup.fill == CacheFill::Evaluated {
                #[cfg(test)]
                {
                    pages.evaluations.0 += 1;
                }
            }
            return ScalarCell::from(lookup.outcome == PredicateOutcome::Holds);
        }
        if value.0 == CellKind::File
            && let Some(pages) = bank.matchers.get_mut(slot.0)
        {
            if let Some(prev) = pages.last_file
                && prev.file == value.1
            {
                return ScalarCell::from(prev.outcome == PredicateOutcome::Holds);
            }
            let was_clean = pages.local.slots.is_empty() && pages.last_file.is_none();
            let outcome = holds(test, res.path(value.1));
            pages.last_file = Some(super::types::FileVerdict {
                file: value.1,
                outcome,
            });
            if was_clean {
                bank.dirty_local.push(slot);
            }
            #[cfg(test)]
            {
                pages.evaluations.0 += 1;
            }
            return ScalarCell::from(outcome == PredicateOutcome::Holds);
        }
    }
    ScalarCell::from(matched(value, test, res))
}

/// Lifetime scope of a dynamically compiled pattern inside [`super::types::AnswerBank`].
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DynamicPatternScope {
    /// Pattern `TextId` belongs to the frozen base dictionary and survives across files.
    Base,
    /// Pattern `TextId` belongs to the per-file local dictionary and clears at file end.
    Local,
}

/// Cache occupancy status for a dynamic pattern lookup.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DynamicPatternState {
    /// Compiled pattern is already cached in [`super::types::AnswerBank`].
    Cached,
    /// Caller must compile the pattern via its injected [`CompareServicePort`] collaborator and store it.
    Missing,
}

/// Resolved dynamic-pattern cache slot returned by [`lookup_dynamic_pattern_slot`].
#[derive(Clone, Copy)]
pub(crate) struct DynamicPatternSlot {
    /// Cache key pairing scalar function and pattern `TextId`.
    pub key: super::types::DynamicPatternKey,
    /// Whether the key lives in the base or per-file dynamic cache.
    pub scope: DynamicPatternScope,
    /// Whether the compiled matcher is already present in `answers`.
    pub state: DynamicPatternState,
}

/// Resolve the dynamic-pattern cache slot for `right` when it carries a `TextId`, syncing `answers`.
pub(crate) fn lookup_dynamic_pattern_slot(
    function: Function,
    right: ScalarCell,
    answers: &mut super::types::AnswerBank,
    res: &mut impl ScalarWordsServicePort,
) -> Option<DynamicPatternSlot> {
    let symbol = spelling_id(right)?;
    sync_base(answers, res.symbols());
    let scope = if u32::from(symbol) < answers.base_count.0 {
        DynamicPatternScope::Base
    } else {
        DynamicPatternScope::Local
    };
    let key = super::types::DynamicPatternKey { function, symbol };
    let present = match scope {
        DynamicPatternScope::Base => answers.dynamic_base.contains_key(&key),
        DynamicPatternScope::Local => answers.dynamic_local.contains_key(&key),
    };
    let state = if present {
        DynamicPatternState::Cached
    } else {
        DynamicPatternState::Missing
    };
    Some(DynamicPatternSlot { key, scope, state })
}

/// Store a freshly compiled dynamic pattern into `answers` under its bounded base/local map.
pub(crate) fn store_dynamic_pattern(
    answers: &mut super::types::AnswerBank,
    key: super::types::DynamicPatternKey,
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
                super::types::CachedDynamicPattern {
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
                super::types::CachedDynamicPattern {
                    compiled,
                    last_file: None,
                },
            );
        }
    }
}

/// Evaluate `left` against a dynamic pattern already stored in `answers`, updating the last-file memo.
pub(crate) fn eval_cached_dynamic_pattern(
    answers: &mut super::types::AnswerBank,
    key: super::types::DynamicPatternKey,
    scope: DynamicPatternScope,
    left: ScalarCell,
    res: &mut impl ScalarWordsServicePort,
) -> Option<ScalarCell> {
    let cached = match scope {
        DynamicPatternScope::Base => answers.dynamic_base.get_mut(&key)?,
        DynamicPatternScope::Local => answers.dynamic_local.get_mut(&key)?,
    };
    if left.0 == CellKind::File {
        if let Some(prev) = cached.last_file
            && prev.file == left.1
        {
            return Some(ScalarCell::from(prev.outcome == PredicateOutcome::Holds));
        }
        let was_clean = cached.last_file.is_none();
        let outcome = holds(&cached.compiled, res.path(left.1));
        cached.last_file = Some(super::types::FileVerdict {
            file: left.1,
            outcome,
        });
        if scope == DynamicPatternScope::Base && was_clean {
            answers.dirty_dynamic_base.push(key);
        }
        return Some(ScalarCell::from(outcome == PredicateOutcome::Holds));
    }
    Some(ScalarCell::from(matched(left, &cached.compiled, res)))
}

/// Return the first column that needs an actual row instead of the open file's path.
fn row_column(
    term: &Scalar,
    file_domain: crate::operands::types::FileDomain,
) -> Option<ColumnNumber> {
    use crate::operands::types::FileDomain;
    match term {
        Scalar::Column(_, column, kind) => (file_domain != FileDomain::SingleFileClean
            || *kind != CellKind::File)
            .then_some(*column),
        Scalar::Value(..) => None,
        Scalar::Compare(_, left, right) | Scalar::And(left, right) | Scalar::Or(left, right) => {
            row_column(left, file_domain).or_else(|| row_column(right, file_domain))
        }
        Scalar::Not(inner) | Scalar::Test(_, inner, _) | Scalar::MemberSet(inner, ..) => {
            row_column(inner, file_domain)
        }
        Scalar::Member(inner, items, _) => row_column(inner, file_domain)
            .or_else(|| items.iter().find_map(|item| row_column(item, file_domain))),
        Scalar::Call(_, items) | Scalar::RejectedPattern(_, _, items) => {
            items.iter().find_map(|item| row_column(item, file_domain))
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
            std::sync::Arc::clone(reason),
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
pub(crate) fn spelling_id(value: ScalarCell) -> Option<ryo_symbols::lookup::types::TextId> {
    let Ok(id) = u32::try_from(u64::from(value.1)) else {
        return None;
    };
    (value.0 == CellKind::Symbol).then_some(id.into())
}

/// Apply a fixed predicate after retaining the actual row's cell domain.
pub(crate) fn matched(
    value: ScalarCell,
    test: &BoundComparison,
    words: &mut impl ScalarWordsServicePort,
) -> PredicateOutcome {
    if matches!(test.as_ref(), BoundPredicate::Finite(_)) && spelling_id(value).is_none() {
        return PredicateOutcome::Fails;
    }
    holds(test, spelling(value, words).0.as_ref().into())
}

/// Render the signed cell domain exactly as the native executor does.
pub(crate) fn spelling(
    value: ScalarCell,
    words: &mut impl ScalarWordsServicePort,
) -> WordSpelling<'_> {
    WordSpelling(match value.0 {
        CellKind::Symbol => spelling_id(value).map_or(Cow::Borrowed(&[][..]), |id| {
            Cow::Borrowed(TextBytes::from(&words.symbols()[id]).into())
        }),
        CellKind::Number => Cow::Owned(u64::from(value.1).cast_signed().to_string().into_bytes()),
        CellKind::File => Cow::Borrowed(words.path(value.1).into()),
        CellKind::Flag => Cow::Borrowed(if u64::from(value.1) == 1 {
            TRUE.0.as_bytes()
        } else {
            FALSE.0.as_bytes()
        }),
        CellKind::Node | CellKind::Span => Cow::Borrowed(&[]),
    })
}

/// Compare two present words using their signed, textual or positional domains.
pub(crate) fn compare(
    left: ScalarCell,
    right: ScalarCell,
    res: &mut impl ScalarWordsServicePort,
) -> Option<std::cmp::Ordering> {
    if u64::from(left.1) == u64::MAX || u64::from(right.1) == u64::MAX {
        return None;
    }
    Some(match (left.0, right.0) {
        (CellKind::Number, CellKind::Number) => {
            (u64::from(left.1).cast_signed()).cmp(&(u64::from(right.1).cast_signed()))
        }
        (CellKind::Symbol, CellKind::Symbol) => {
            if left.1 == right.1 {
                return Some(std::cmp::Ordering::Equal);
            }
            let dictionary = res.symbols();
            let left_text: &[u8] = TextBytes::from(&dictionary[spelling_id(left)?]).into();
            let right_text: &[u8] = TextBytes::from(&dictionary[spelling_id(right)?]).into();
            left_text.cmp(right_text)
        }
        (CellKind::Symbol, CellKind::File | CellKind::Number | CellKind::Flag)
        | (CellKind::File | CellKind::Number | CellKind::Flag, CellKind::Symbol)
        | (CellKind::File, CellKind::File) => spelling(left, res)
            .0
            .into_owned()
            .as_slice()
            .cmp(spelling(right, res).0.as_ref()),
        _ => left.1.cmp(&right.1),
    })
}
