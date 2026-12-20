//! Evaluate worker cells with a borrowed file dictionary and the selected scalar dispatch.
use super::interface::{RegisterMachineServicePort, ScalarVmServicePort};
use super::schema::{EqualCells, EvaluationScope, OrderedComparison, SymbolSetMatch};
use crate::compare::collections::functions::interface::{FunctionKind, PredicateMode};
use crate::compare::concepts::expression_binding::interface::ExpressionBindingServicePort;
use crate::compare::concepts::scalar_dispatch::interface::ScalarDispatchServicePort as _;
use crate::compare::concepts::scalar_values::interface::ScalarValuesServicePort;
use crate::compare::concepts::scalar_vm::schema::OrderedScalar;
use crate::compare::concepts::scalar_words::interface::ScalarWordsServicePort;
use crate::compare::concepts::scalar_worker::interface::ScalarWorkerServicePort;
use crate::compare::constants::{FALSE, TRUE};
use crate::compare::schema::{
    AnswerCache, CachedPatternEvaluation, CachedVerdict, CellOrder, DynamicPatternScope,
    DynamicPatternSlot, DynamicPatternState, FileDecision, PatternSlotLookup, ScalarCell,
    SymbolAddress, WordSpelling,
};
use crate::compare::types::{
    AnswerBank, AnswerScope, BoundComparison, BoundPredicate, Comparator, DynamicPatternKey,
    FileVerdict, Function, Membership, PageBits, PageSlab, PageSlot, PredicateOutcome, Scalar,
    SymbolSet, TestedPage,
};
use crate::kernels::concepts::flat_eval::schema::{ComparisonInputs, FlatCol, Op, ScalarProgram};
use crate::observation::interface::ObservationServicePort;
use crate::operands::types::FileDomain;
use crate::operator_catalog::concepts::select_execution::schema::{Conjuncts, Fallibility};
use crate::operator_catalog::errors::{InvalidPatternFault, OperatorFault};
use crate::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::scalar_match::interface::ScalarMatchServicePort;
use crate::scalar_selection::interface::ScalarSelectionServicePort;
use instrumentation::Instruments;
use ryo_symbols::lookup::types::{TextBytes, TextId};
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::table::types::{CellKind, CellWord, RowNumber};
use std::borrow::Cow;
use std::cmp::Ordering;
use std::num::NonZeroU32;

mod cache;

/// Reused across every program in one scan.
pub(super) struct RegisterMachineService<'a, S> {
    /// Bound dictionary, dispatch policy and instrument kit.
    session: &'a mut S,
    /// Scope of reusable match answers.
    cache: AnswerCache<'a>,
    /// Typed register storage, grown to the largest executed operand.
    cells: Vec<ScalarCell>,
    /// Nested function selections awaiting their operands.
    calls: Vec<Function>,
}

impl<'a, S> RegisterMachineService<'a, S> {
    /// Record the opening of each row scan. File-only programs have no row scan.
    pub(super) fn new<I>(kit: &I, session: &'a mut S, cache: AnswerCache<'a>) -> Self
    where
        I: Instruments,
    {
        let rows = matches!(cache, AnswerCache::Enabled(_));
        let open = || Self {
            session,
            cache,
            cells: Vec::new(),
            calls: Vec::new(),
        };
        if rows {
            kit.measure_leaf(
                concat!(module_path!(), stringify!(::), stringify!(row_machine)).into(),
                open,
            )
        } else {
            open()
        }
    }
}

/// Retain owned policy choices between scans and borrow each for the active evaluator.
#[derive(Clone)]
pub(super) struct ScalarVmService<I, F, B = (), W = ()> {
    /// Same kit used by scalar dispatch in this worker.
    kit: I,
    /// The caller's function choices.
    items: F,
    /// Predicate binding strategy selected at the scan boundary.
    binder: B,
    /// File dictionary during file evaluation or its borrowed row scan.
    state: W,
}
impl<I: Instruments, F: ScalarSelectionServicePort> ScalarVmService<I, F> {
    /// Bind the policy and recording implementation before opening the first file.
    pub(super) const fn new(kit: I, items: F) -> Self {
        Self {
            kit,
            items,
            binder: (),
            state: (),
        }
    }
}
impl<I: Instruments, F> ObservationServicePort for ScalarVmService<I, F> {
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.kit
    }
}
impl<I, F: ScalarSelectionServicePort> ScalarBindingsServicePort for ScalarVmService<I, F> {
    type Selection = F;
    fn selected_functions(&self) -> &F {
        &self.items
    }
}
impl<I: Instruments, F: ScalarSelectionServicePort> ScalarWorkerServicePort
    for ScalarVmService<I, F>
{
    type Session<'a, B, W>
        = ScalarVmService<&'a I, &'a F, &'a B, &'a mut W>
    where
        Self: 'a,
        B: ExpressionBindingServicePort + 'a,
        W: ScalarWordsServicePort + 'a;
    type Policy<'a>
        = (&'a I, &'a F)
    where
        Self: 'a;
    fn scalar_policy(&self) -> Self::Policy<'_> {
        (&self.kit, &self.items)
    }
}
impl<I: Instruments, F, B, W> ObservationServicePort for ScalarVmService<&I, &F, &B, &mut W> {
    type Kit = I;
    fn operation_observer(&self) -> &I {
        self.kit
    }
}
impl<I, F: ScalarSelectionServicePort, B, W> ScalarBindingsServicePort
    for ScalarVmService<&I, &F, &B, &mut W>
{
    type Selection = F;
    fn selected_functions(&self) -> &F {
        self.items
    }
}
impl<'a, I, F, B, W> From<((&'a I, &'a F), &'a mut W, &'a B)>
    for ScalarVmService<&'a I, &'a F, &'a B, &'a mut W>
{
    fn from(((kit, items), words, binder): ((&'a I, &'a F), &'a mut W, &'a B)) -> Self {
        Self {
            kit,
            items,
            binder,
            state: words,
        }
    }
}

impl<
    I: Instruments,
    F: ScalarSelectionServicePort,
    B: ExpressionBindingServicePort,
    W: ScalarWordsServicePort,
> ScalarVmServicePort for ScalarVmService<&I, &F, &B, &mut W>
{
    type Machine<'a>
        = RegisterMachineService<'a, Self>
    where
        Self: 'a;

    fn row_machine<'a>(&'a mut self, answers: &'a mut AnswerBank) -> Self::Machine<'a> {
        Self::Machine::new(self.kit, self, AnswerCache::Enabled(answers))
    }
    fn run_file(&mut self, term: &Scalar, file: CellWord) -> Result<ScalarCell, OperatorFault> {
        let program = ScalarProgram::from((term, file));
        Self::Machine::new(self.kit, self, AnswerCache::Disabled).execute_program(&program, &[])
    }
    /// File-constant conjuncts use the file's path word in every file column position when the
    /// step's `file_domain` guarantees every `CellKind::File` cell equals `file` (`SingleFileClean`).
    /// Under `General`, only column-free constant conjuncts may reject without reading rows.
    fn file_rejection<'a>(
        &mut self,
        predicate: &'a Scalar,
        file: CellWord,
        file_domain: FileDomain,
    ) -> FileDecision<'a> {
        for term in Conjuncts::from(predicate).0 {
            if matches!(term, Scalar::Value(..)) {
                continue;
            }
            if EvaluationScope::from((term, file_domain)) == EvaluationScope::Row {
                // A later rejection cannot suppress an earlier row-dependent fault.
                if Fallibility::from(term) == Fallibility::Fallible {
                    break;
                }
                continue;
            }
            match self.run_file(term, file) {
                Ok(cell) if PredicateOutcome::from(cell) == PredicateOutcome::Fails => {
                    return FileDecision::Rejected(term);
                }
                Ok(_) => {}
                Err(_) => break,
            }
        }
        FileDecision::Proceed
    }
}
impl<
    I: Instruments,
    F: ScalarSelectionServicePort,
    B: ExpressionBindingServicePort,
    W: ScalarWordsServicePort,
> ScalarValuesServicePort for ScalarVmService<&I, &F, &B, &mut W>
{
    fn invoke(
        &mut self,
        function: Function,
        selected: Function,
        values: &[ScalarCell],
    ) -> Result<ScalarCell, OperatorFault> {
        if FunctionKind::from(selected) == FunctionKind::MakeText {
            return self.make_text(selected, values);
        }
        let [left, right] = *values else {
            return Err(OperatorFault::WrongBinding);
        };
        if PredicateMode::from(selected) == PredicateMode::TextOnly
            && Option::<TextId>::from(right).is_none()
        {
            return Ok(ScalarCell::from(false));
        }
        let test = self
            .binder
            .bind_expression(function, self.spelling(right).0.as_ref().into())?;
        Ok(ScalarCell::from(self.matched(left.0, left.1, &test)))
    }

    /// Evaluate a dynamic `glob_any` or `matches` predicate with worker-local per-`TextId` caching.
    fn evaluate_dynamic_pattern(
        &mut self,
        function: Function,
        left: ScalarCell,
        right: ScalarCell,
        answers: &mut AnswerBank,
    ) -> Result<ScalarCell, OperatorFault> {
        let PatternSlotLookup::Resolved(slot) =
            self.lookup_dynamic_pattern_slot(function, right, answers)
        else {
            let test = self
                .binder
                .bind_expression(function, self.spelling(right).0.as_ref().into())?;
            return Ok(ScalarCell::from(self.matched(left.0, left.1, &test)));
        };
        if slot.state == DynamicPatternState::Missing {
            let compiled = self
                .binder
                .bind_expression(function, self.symbol(slot.key.symbol))?;
            cache::store_dynamic_pattern(answers, slot.key, slot.scope, compiled);
        }
        // Even on eviction the chosen map must retain the just-resolved key.
        match self.eval_cached_dynamic_pattern(answers, slot.key, slot.scope, left) {
            CachedPatternEvaluation::Evaluated(cell) => Ok(cell),
            CachedPatternEvaluation::Miss => Err(OperatorFault::UnboundKey),
        }
    }

    fn symbol(&self, id: TextId) -> TextBytes<'_> {
        TextBytes::from(&self.state.symbols()[id])
    }
    /// Apply a text-producing scalar function after all operands have been evaluated.
    fn make_text(
        &mut self,
        selected: Function,
        values: &[ScalarCell],
    ) -> Result<ScalarCell, OperatorFault> {
        let text = if let [value] = values[..] {
            self.write(selected, &[self.spelling(value).0.as_ref().into()])?
        } else {
            let pieces = values
                .iter()
                .map(|value| self.spelling(*value).0.into_owned())
                .collect::<Vec<_>>();
            let inputs = pieces
                .iter()
                .map(|piece| piece.as_slice().into())
                .collect::<Vec<_>>();
            self.write(selected, &inputs)?
        };
        Ok(ScalarCell(
            CellKind::Symbol,
            u64::from(u32::from(self.state.intern_word(text.0.as_slice().into()))).into(),
        ))
    }
    fn compare_cells(
        &mut self,
        op: Comparator,
        inputs: ComparisonInputs,
        left_value: ScalarCell,
        right_value: ScalarCell,
    ) -> ScalarCell {
        if left_value.0 == right_value.0 && matches!(op, Comparator::Equal | Comparator::NotEqual) {
            let present =
                u64::from(left_value.1) != u64::MAX && u64::from(right_value.1) != u64::MAX;
            let equal =
                present && EqualCells::from((self.state.symbols(), left_value, right_value)).0;
            // Column inequality inverts the complete equality test, including absence.
            if inputs == ComparisonInputs::Columns {
                return ScalarCell::from(equal == (op == Comparator::Equal));
            }
            if left_value.0 != CellKind::File {
                return ScalarCell::from(present && (equal == (op == Comparator::Equal)));
            }
        }
        let order = self.order_cells(left_value, right_value);
        OrderedScalar::from(OrderedComparison(op, order)).0
    }
    fn evaluate_member_set(
        &mut self,
        subject: ScalarCell,
        set_kind: CellKind,
        set: &SymbolSet,
        membership: Membership,
    ) -> ScalarCell {
        if u64::from(subject.1) == u64::MAX {
            return ScalarCell::from(membership == Membership::Outside);
        }
        let hit = if subject.0 == set_kind {
            SymbolSetMatch::from((self.state.symbols(), subject, set)).0
        } else {
            set.words.iter().any(|&word| {
                self.order_cells(subject, ScalarCell(set_kind, word.0.into()))
                    == CellOrder::Ordered(Ordering::Equal)
            })
        };
        ScalarCell::from(match membership {
            Membership::Inside => hit,
            Membership::Outside | Membership::OutsidePresent => !hit,
        })
    }
    fn test_scalar(
        &mut self,
        test: &BoundComparison,
        value: ScalarCell,
        scope: AnswerScope,
        bank: &mut AnswerBank,
    ) -> ScalarCell {
        if let AnswerScope::Worker(slot) = scope {
            if let Some(id) = Option::<TextId>::from(value) {
                let dictionary = self.state.symbols();
                cache::sync_base(bank, dictionary);
                let raw_id = u32::from(id);
                let base_count = bank.base_count.0;
                let Some(pages) = bank.matchers.get_mut(slot.0) else {
                    return ScalarCell::from(self.matched(value.0, value.1, test));
                };
                let (slab, address) = if raw_id < base_count {
                    (&mut pages.base, SymbolAddress::from(raw_id))
                } else {
                    if pages.local.slots.is_empty() && pages.last_file.is_none() {
                        bank.dirty_local.push(slot);
                    }
                    (&mut pages.local, SymbolAddress::from(raw_id - base_count))
                };
                if let CachedVerdict::Known(outcome) = CachedVerdict::from((&*slab, address)) {
                    return ScalarCell::from(outcome);
                }
                let outcome = self
                    .binder
                    .evaluate_bound(test, TextBytes::from(&dictionary[id]));
                store_verdict(slab, address, outcome);
                #[cfg(test)]
                {
                    pages.evaluations.0 += 1;
                }
                return ScalarCell::from(outcome);
            }
            if value.0 == CellKind::File
                && let Some(pages) = bank.matchers.get_mut(slot.0)
            {
                if let Some(prev) = pages.last_file
                    && prev.file == value.1
                {
                    return ScalarCell::from(prev.outcome);
                }
                let was_clean = pages.local.slots.is_empty() && pages.last_file.is_none();
                let outcome = self.binder.evaluate_bound(test, self.state.path(value.1));
                pages.last_file = Some(FileVerdict {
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
                return ScalarCell::from(outcome);
            }
        }
        ScalarCell::from(self.matched(value.0, value.1, test))
    }
    fn lookup_dynamic_pattern_slot(
        &mut self,
        function: Function,
        right: ScalarCell,
        answers: &mut AnswerBank,
    ) -> PatternSlotLookup {
        let Some(symbol) = Option::<TextId>::from(right) else {
            return PatternSlotLookup::Uncacheable;
        };
        cache::sync_base(answers, self.state.symbols());
        let key = DynamicPatternKey { function, symbol };
        PatternSlotLookup::Resolved(DynamicPatternSlot::from((&*answers, key)))
    }
    fn eval_cached_dynamic_pattern(
        &mut self,
        answers: &mut AnswerBank,
        key: DynamicPatternKey,
        scope: DynamicPatternScope,
        left: ScalarCell,
    ) -> CachedPatternEvaluation {
        let cached = match scope {
            DynamicPatternScope::Base => answers.dynamic_base.get_mut(&key),
            DynamicPatternScope::Local => answers.dynamic_local.get_mut(&key),
        };
        let Some(cached) = cached else {
            return CachedPatternEvaluation::Miss;
        };
        if left.0 == CellKind::File {
            if let Some(prev) = cached.last_file
                && prev.file == left.1
            {
                return CachedPatternEvaluation::Evaluated(ScalarCell::from(prev.outcome));
            }
            let was_clean = cached.last_file.is_none();
            let outcome = self
                .binder
                .evaluate_bound(&cached.compiled, self.state.path(left.1));
            cached.last_file = Some(FileVerdict {
                file: left.1,
                outcome,
            });
            if scope == DynamicPatternScope::Base && was_clean {
                answers.dirty_dynamic_base.push(key);
            }
            return CachedPatternEvaluation::Evaluated(ScalarCell::from(outcome));
        }
        CachedPatternEvaluation::Evaluated(ScalarCell::from(self.matched(
            left.0,
            left.1,
            &cached.compiled,
        )))
    }
    fn spelling(&self, value: ScalarCell) -> WordSpelling<'_> {
        WordSpelling(match value.0 {
            CellKind::Symbol => Option::<TextId>::from(value)
                .map_or(Cow::Borrowed(&[][..]), |id| {
                    Cow::Borrowed(TextBytes::from(&self.state.symbols()[id]).into())
                }),
            CellKind::Number => {
                Cow::Owned(u64::from(value.1).cast_signed().to_string().into_bytes())
            }
            CellKind::File => Cow::Borrowed(self.state.path(value.1).into()),
            CellKind::Flag => Cow::Borrowed(if u64::from(value.1) == 1 {
                TRUE.0.as_bytes()
            } else {
                FALSE.0.as_bytes()
            }),
            CellKind::Node | CellKind::Span => Cow::Borrowed(&[]),
        })
    }
    fn order_cells(&mut self, left: ScalarCell, right: ScalarCell) -> CellOrder {
        if u64::from(left.1) == u64::MAX || u64::from(right.1) == u64::MAX {
            return CellOrder::Incomparable;
        }
        CellOrder::Ordered(match (left.0, right.0) {
            (CellKind::Number, CellKind::Number) => {
                (u64::from(left.1).cast_signed()).cmp(&(u64::from(right.1).cast_signed()))
            }
            (CellKind::Symbol, CellKind::Symbol) => {
                if left.1 == right.1 {
                    return CellOrder::Ordered(Ordering::Equal);
                }
                let dictionary = self.state.symbols();
                let (Some(left_id), Some(right_id)) =
                    (Option::<TextId>::from(left), Option::<TextId>::from(right))
                else {
                    return CellOrder::Incomparable;
                };
                let left_text: &[u8] = TextBytes::from(&dictionary[left_id]).into();
                let right_text: &[u8] = TextBytes::from(&dictionary[right_id]).into();
                left_text.cmp(right_text)
            }
            (CellKind::Symbol, CellKind::File | CellKind::Number | CellKind::Flag)
            | (CellKind::File | CellKind::Number | CellKind::Flag, CellKind::Symbol)
            | (CellKind::File, CellKind::File) => {
                self.spelling(left).0.cmp(&self.spelling(right).0)
            }
            _ => left.1.cmp(&right.1),
        })
    }
}

/// Record a miss, allocating the exception bitmap only when a page has both outcomes.
fn store_verdict(
    slab: &mut PageSlab,
    SymbolAddress { page, word, bit }: SymbolAddress,
    answer: PredicateOutcome,
) {
    if slab.slots.len() <= page {
        slab.slots.resize(page + 1, PageSlot(0));
    }
    let Some(slot) = slab.slots.get_mut(page) else {
        return;
    };
    if slot.0 == 0 {
        let Ok(encoded) = u32::try_from(slab.tested.len() + 1) else {
            return;
        };
        slab.tested.push(TestedPage {
            seen: PageBits::default(),
            default: answer,
            exceptions: None,
        });
        *slot = PageSlot(encoded);
    }
    let slot_idx = usize::try_from(slot.0).unwrap_or(1).saturating_sub(1);
    let Some(entry) = slab.tested.get_mut(slot_idx) else {
        return;
    };
    if answer != entry.default {
        let exc_idx = if let Some(index) = entry.exceptions {
            usize::try_from(index.get()).unwrap_or(1).saturating_sub(1)
        } else {
            let next_idx = slab.exceptions.len();
            slab.exceptions.push(PageBits::default());
            if let Ok(encoded) = u32::try_from(next_idx + 1) {
                entry.exceptions = NonZeroU32::new(encoded);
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
    if let Some(slot_word) = entry.seen.0.get_mut(word) {
        slot_word.0 |= bit;
    }
}

impl<
    I: Instruments,
    F: ScalarSelectionServicePort,
    B: ExpressionBindingServicePort,
    W: ScalarWordsServicePort,
> ScalarMatchServicePort for ScalarVmService<&I, &F, &B, &mut W>
{
    fn matched(&self, kind: CellKind, word: CellWord, test: &BoundComparison) -> PredicateOutcome {
        self.kit.measure_leaf(
            concat!(module_path!(), stringify!(::), stringify!(matched)).into(),
            || {
                let value = ScalarCell(kind, word);
                if matches!(test.0, BoundPredicate::Finite(_))
                    && Option::<TextId>::from(value).is_none()
                {
                    return PredicateOutcome::Fails;
                }
                self.binder
                    .evaluate_bound(test, self.spelling(value).0.as_ref().into())
            },
        )
    }
}

impl<
    I: Instruments,
    F: ScalarSelectionServicePort,
    B: ExpressionBindingServicePort,
    W: ScalarWordsServicePort,
> RegisterMachineServicePort for RegisterMachineService<'_, ScalarVmService<&I, &F, &B, &mut W>>
{
    fn execute_program<C>(
        &mut self,
        code: &ScalarProgram<'_, C>,
        rows: &[RowNumber],
    ) -> Result<ScalarCell, OperatorFault>
    where
        C: ColumnRead,
    {
        // A fault may have interrupted a call between Prepare and Call.
        self.calls.clear();
        let mut pc = 0;
        let cells = &mut self.cells;
        let session = &mut *self.session;
        while let Some(instr) = code.get(pc) {
            pc += 1;
            let dst = instr.dst.0;
            if cells.len() <= dst {
                cells.resize(dst + 1, ScalarCell::from(false));
            }
            let window = cells.get(dst..).ok_or(OperatorFault::WrongBinding)?;
            let value = *window.first().ok_or(OperatorFault::WrongBinding)?;
            let right = || window.get(1).copied().ok_or(OperatorFault::WrongBinding);
            let result = match instr.op {
                Op::Load(cell) => cell,
                Op::Read(source, column, kind) => {
                    let row = *rows
                        .get(usize::from(source))
                        .ok_or(OperatorFault::MissingInput)?;
                    let word = match column {
                        FlatCol::Cursor(reader) => reader.at(row),
                        FlatCol::Slice(words) => words
                            .get(usize::try_from(u32::from(row)).unwrap_or(usize::MAX))
                            .copied()
                            .unwrap_or_else(|| u64::MAX.into()),
                    };
                    ScalarCell(kind, word)
                }
                Op::Missing => return Err(OperatorFault::MissingInput),
                Op::Compare(op, inputs) => session.compare_cells(op, inputs, value, right()?),
                Op::Truth(expected) => ScalarCell::from(PredicateOutcome::from(value) == expected),
                Op::Branch(outcome, target) => {
                    if PredicateOutcome::from(value) == outcome {
                        pc = target.0;
                    }
                    ScalarCell::from(PredicateOutcome::from(value))
                }
                Op::Require => {
                    if PredicateOutcome::from(value) == PredicateOutcome::Fails {
                        return Ok(ScalarCell::from(false));
                    }
                    continue;
                }
                Op::Match(mode, target) => {
                    if session.order_cells(value, right()?) != CellOrder::Ordered(Ordering::Equal) {
                        continue;
                    }
                    pc = target.0;
                    ScalarCell::from(mode == Membership::Inside)
                }
                Op::Set(kind, set, mode) => session.evaluate_member_set(value, kind, set, mode),
                Op::Test(test, scope) => match &mut self.cache {
                    AnswerCache::Disabled => {
                        ScalarCell::from(session.matched(value.0, value.1, test))
                    }
                    AnswerCache::Enabled(bank) => session.test_scalar(test, value, scope, bank),
                },
                Op::Reject(pattern, reason) => {
                    return Err(OperatorFault::InvalidPattern(Box::new(
                        InvalidPatternFault {
                            pattern: pattern.clone(),
                            reason: reason.clone(),
                        },
                    )));
                }
                Op::Prepare(function, count) => {
                    let selected = session.scalar_function(function)?;
                    if FunctionKind::from(selected) == FunctionKind::Predicate
                        && usize::from(count) != 2
                    {
                        return Err(OperatorFault::WrongBinding);
                    }
                    self.calls.push(selected);
                    continue;
                }
                Op::Call(function, count) => {
                    let selected = self.calls.pop().ok_or(OperatorFault::WrongBinding)?;
                    let values = window
                        .get(..usize::from(count))
                        .ok_or(OperatorFault::WrongBinding)?;
                    match (PredicateMode::from(selected), &mut self.cache, values) {
                        (
                            PredicateMode::Pattern | PredicateMode::Patterns,
                            AnswerCache::Enabled(bank),
                            [subject, pattern],
                        ) => {
                            session.evaluate_dynamic_pattern(function, *subject, *pattern, bank)?
                        }
                        _ => session.invoke(function, selected, values)?,
                    }
                }
            };
            *cells.get_mut(dst).ok_or(OperatorFault::WrongBinding)? = result;
        }
        Ok(if code.is_empty() {
            ScalarCell::from(true)
        } else {
            *cells.first().ok_or(OperatorFault::WrongBinding)?
        })
    }
}
