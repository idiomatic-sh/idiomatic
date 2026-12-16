//! Bind scalar predicates and evaluate prepared programs against worker cells.
use super::collections::functions;
use super::collections::functions::interface::{
    FunctionInput, FunctionKind, FunctionResult, FunctionsItem, PredicateInput, PredicateMode,
};
use super::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use super::concepts::glob_pattern::types::TextGlobProgram;
use super::concepts::scalar_evaluation::interface::ScalarEvaluationServicePort;
use super::concepts::scalar_words::interface::ScalarWordsServicePort;
use super::types::FunctionItems;
use crate::compare::schema::WorkerFork;

use super::types::{
    AliasName, AliasSpelling, AnswerBank, AnswerScope, BaseSymbolCount, BitMask, BlockIndex,
    BoundFinite, BoundNumeric, BoundPredicate, BoundSuccessor, ExpressionTree, LiteralWord,
    MadeText, NaturalKey, PageSlab, PlanExpression, Scalar, SharedExpression, SymbolSet,
    SymbolSetBlock,
};
use crate::compare::concepts::expression_binding::interface::ExpressionBindingServicePort;
use crate::compare::concepts::glob_compiler::interface::GlobCompilerServicePort;
use crate::compare::concepts::glob_matching::interface::GlobMatchingServicePort;
use crate::compare::concepts::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::compare::concepts::scalar_dispatch::interface::ScalarDispatchServicePort;
use crate::compare::concepts::scalar_selection::interface::ScalarSelectionServicePort;
use crate::compare::interface::CompareServicePort;
use crate::compare::types::{BoundComparison, Function, LiteralText, PredicateOutcome};
use crate::match_binding::interface::MatchBindingServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;

use crate::file_resources::interface::FileResourcesServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::types::OperatorsPoint;
use crate::scalar_match::interface::ScalarMatchServicePort;
use instrumentation::Instruments;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{BodyMatch, TextBytes, TextCount};

use std::sync::Arc;

impl From<TextGlobProgram> for BoundComparison {
    fn from(program: TextGlobProgram) -> Self {
        Self::from(BoundPredicate::Globs(program))
    }
}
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

/// Row writers have no predicate compiler. Reject glob writes before borrowing one.
macro_rules! apply_item {
    (write, $owner:expr, $selected:expr, $input:expr, $module:ident, glob_compiler) => {
        Err(OperatorFault::WrongBinding)
    };
    ($mode:ident, $owner:expr, $selected:expr, $input:expr, $module:ident $(, $dependency:ident)?) => {{
        let owner = $owner;
        let item = functions::$module::factory::new(owner $(, owner.$dependency())?);
        if item_name(&item) != $selected {
            return Err(OperatorFault::WrongBinding);
        }
        item.apply($input)
    }};
}

/// Match the typed vocabulary exhaustively for planning and execution.
macro_rules! scalar_items {
    ($( $name:ident => $module:ident $( ( $dependency:ident ) )?, $kind:ident, $mode:ident; )+) => {
        macro_rules! dispatch {
            ($action:ident, $owner:expr, $selected:expr, $input:expr) => {
                match $selected {
                    $(Function::$name => apply_item!($action, $owner, $selected, $input, $module $(, $dependency)?),)+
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
    ) -> Result<FunctionResult, OperatorFault>
    where
        Self: GlobCompilerServicePort,
    {
        dispatch!(bind, self, selected, input)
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
    ) -> Result<BoundComparison, OperatorFault>
    where
        Self: GlobCompilerServicePort,
    {
        let item = self.scalar_function(function)?;
        let start = self
            .operation_observer()
            .enter(OperatorsPoint::Bind(item).into());
        let result = self.prepare_predicate(item, PredicateInput::Single(bytes));
        self.operation_observer().leave(start, &[]);
        result
    }
    /// Only predicates admit a fixed right operand.
    fn prepare_predicate(
        &self,
        selected: Function,
        input: PredicateInput<'_>,
    ) -> Result<BoundComparison, OperatorFault>
    where
        Self: GlobCompilerServicePort,
    {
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
        match dispatch!(
            write,
            self,
            selected,
            FunctionInput::Write(values, &mut text)
        )? {
            FunctionResult::Written => Ok(text),
            FunctionResult::Bound(_) => Err(OperatorFault::WrongBinding),
        }
    }
}
/// Bind comparisons with a compiled literal side.
#[derive(Clone, Debug)]
pub(super) struct CompareService<I, E> {
    /// Recorder for comparison operations.
    instruments: I,
    /// Evaluator selected at the caller's boundary.
    evaluation: E,
}
impl<I: Instruments, E> ObservationServicePort for CompareService<I, E> {
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.instruments
    }
}
impl<I, E: GlobCompilerServicePort> GlobCompilerServicePort for CompareService<I, E> {
    fn glob_compiler(&self) -> &impl GlobMatchingServicePort {
        self.evaluation.glob_compiler()
    }
}
impl<I, E: ScalarBindingsServicePort> ScalarBindingsServicePort for CompareService<I, E> {
    type Selection = E::Selection;
    fn selected_functions(&self) -> &Self::Selection {
        self.evaluation.selected_functions()
    }
}
impl<I: Instruments, E: EvaluationBindingServicePort> CompareService<I, E> {
    /// Retain the installed evaluator for this worker.
    pub(super) const fn new(evaluation: E, instruments: I) -> Self {
        Self {
            instruments,
            evaluation,
        }
    }
}
impl<I, E: EvaluationBindingServicePort> EvaluationBindingServicePort for CompareService<I, E> {
    fn evaluation<'a>(
        &'a self,
        words: &'a mut impl ScalarWordsServicePort,
    ) -> impl ScalarEvaluationServicePort + 'a {
        self.evaluation.evaluation(words)
    }
}
impl<I, E: EvaluationBindingServicePort> MatchBindingServicePort for CompareService<I, E> {
    fn matcher<'a>(
        &'a self,
        file: &'a mut impl FileResourcesServicePort,
    ) -> impl ScalarMatchServicePort + 'a {
        self.evaluation.evaluation(file)
    }
}
impl<I: Instruments, E> CompareServicePort for CompareService<I, E>
where
    E: EvaluationBindingServicePort + GlobCompilerServicePort + ScalarBindingsServicePort,
    E::Selection: ScalarSelectionServicePort,
{
    fn bind(
        &self,
        function: Function,
        right: TextBytes<'_>,
    ) -> Result<BoundComparison, OperatorFault> {
        self.bind_literal(function, right)
    }
    fn bind_globs(&self, patterns: &[LiteralText]) -> Result<BoundComparison, OperatorFault> {
        let item = self.scalar_function(Function::GlobAny)?;
        self.operation_observer()
            .measure(OperatorsPoint::Bind(item).into(), || {
                self.prepare_predicate(item, PredicateInput::Alternatives(patterns))
            })
    }
    fn holds(&self, comparison: &BoundComparison, text: TextBytes<'_>) -> PredicateOutcome {
        PredicateOutcome::from((comparison, text))
    }
}

/// Compare one subject to the pre-bound literal without recompiling a pattern.
impl From<(&BoundComparison, TextBytes<'_>)> for PredicateOutcome {
    fn from((comparison, text): (&BoundComparison, TextBytes<'_>)) -> Self {
        let bytes = <&[u8]>::from(text);
        let answer = match comparison.as_ref() {
            BoundPredicate::Prefix(right) => bytes.starts_with(&right.0),
            BoundPredicate::Suffix(right) => bytes.ends_with(&right.0),
            BoundPredicate::Regex(regex) => regex.is_match(bytes),
            BoundPredicate::Globs(program) => {
                return PredicateOutcome::from((program, text));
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
/// Regex engines share compiled instructions across clones and keep their mutable search caches per worker.
impl<'a> From<&'a Scalar> for Option<&'a BoundComparison> {
    fn from(term: &'a Scalar) -> Self {
        match term {
            Scalar::Test(test, subject, _) => {
                if matches!(
                    test.as_ref(),
                    BoundPredicate::Regex(_) | BoundPredicate::Globs(_)
                ) {
                    Some(test)
                } else {
                    Self::from(subject.as_ref())
                }
            }
            Scalar::Compare(_, left, right)
            | Scalar::And(left, right)
            | Scalar::Or(left, right) => {
                Self::from(left.as_ref()).or_else(|| Self::from(right.as_ref()))
            }
            Scalar::Not(value) | Scalar::MemberSet(value, ..) => Self::from(value.as_ref()),
            Scalar::Member(value, list, _) => {
                Self::from(value.as_ref()).or_else(|| list.iter().find_map(Self::from))
            }
            Scalar::Call(_, list) | Scalar::RejectedPattern(_, _, list) => {
                list.iter().find_map(Self::from)
            }
            Scalar::Column(..) | Scalar::Value(..) => None,
        }
    }
}
/// Copy a prepared expression into a worker with private matcher caches.
impl From<WorkerFork<'_, Scalar>> for Scalar {
    fn from(WorkerFork(term): WorkerFork<'_, Scalar>) -> Self {
        let fork = |inner: &Scalar| Self::from(WorkerFork(inner));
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
}
impl<C: CompareServicePort> ExpressionBindingServicePort for C {
    fn bind_expression(
        &self,
        function: Function,
        right: TextBytes<'_>,
    ) -> Result<BoundComparison, OperatorFault> {
        self.bind(function, right)
    }
    fn evaluate_bound(
        &self,
        comparison: &BoundComparison,
        text: TextBytes<'_>,
    ) -> PredicateOutcome {
        self.holds(comparison, text)
    }
}
