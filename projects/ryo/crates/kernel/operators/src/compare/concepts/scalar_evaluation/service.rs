//! Evaluate worker cells with a borrowed file dictionary and the selected scalar dispatch.
use super::interface::{RowConstructorServicePort, ScalarEvaluationServicePort};
use crate::compare::collections::functions::interface::{FunctionKind, PredicateMode};
use crate::compare::concepts::expression_binding::interface::ExpressionBindingServicePort;
use crate::compare::concepts::row_evaluation::interface::RowEvaluationServicePort;
use crate::compare::concepts::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::compare::concepts::scalar_dispatch::interface::ScalarDispatchServicePort;
use crate::compare::concepts::scalar_selection::interface::ScalarSelectionServicePort;
use crate::compare::concepts::scalar_values::interface::ScalarValuesServicePort;
use crate::compare::concepts::scalar_words::interface::ScalarWordsServicePort;
use crate::compare::constants::DYNAMIC_PATTERN_CACHE_CAP;
use crate::compare::constants::{FALSE, TRUE};
use crate::compare::constants::{
    SOFT_CAP_PAGE_EXCEPTIONS, SOFT_CAP_PAGE_SLOTS, SOFT_CAP_TESTED_PAGES,
};
use crate::compare::schema::FileDecision;
use crate::compare::schema::MembershipHit;
use crate::compare::schema::{CachedVerdict, SymbolAddress};
use crate::compare::schema::{
    DynamicPatternScope, DynamicPatternSlot, DynamicPatternState, ScalarCell, WordSpelling,
};
use crate::compare::types::CachedDynamicPattern;
use crate::compare::types::{
    AnswerBank, AnswerScope, BaseSymbolCount, BoundComparison, BoundPredicate, Comparator,
    DynamicPatternKey, FileVerdict, Function, Membership, PageBits, PageSlab, PageSlot,
    PredicateOutcome, Scalar, SymbolSet, TestedPage,
};
use crate::operands::types::FileDomain;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::{InvalidPatternFault, OperatorFault};
use crate::scalar_match::interface::ScalarMatchServicePort;
use crate::steps::types::SourceOrdinal;
use instrumentation::Instruments;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{BodyMatch, TextBytes, TextCount, TextId};
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, CellWord, RowNumber};
use std::borrow::Cow;
use std::cmp::Ordering;
use std::num::NonZeroU32;

/// A scan-scoped worker with no independently allocated state.
pub(super) struct ScalarEvaluationService<'a, I, F, B, W> {
    /// Same kit used by scalar dispatch in this worker.
    kit: &'a I,
    /// The caller's function choices.
    items: &'a F,
    /// Predicate binding strategy selected at the scan boundary.
    binder: &'a B,
    /// Active dictionary and file path.
    words: &'a mut W,
}
impl<I: Instruments, F, B, W> ObservationServicePort for ScalarEvaluationService<'_, I, F, B, W> {
    type Kit = I;
    fn operation_observer(&self) -> &I {
        self.kit
    }
}
impl<I, F, B, W> ScalarBindingsServicePort for ScalarEvaluationService<'_, I, F, B, W> {
    type Selection = F;
    fn selected_functions(&self) -> &F {
        self.items
    }
}
impl<
    'a,
    I: Instruments,
    F: ScalarSelectionServicePort,
    B: ExpressionBindingServicePort,
    W: ScalarWordsServicePort,
> ScalarEvaluationService<'a, I, F, B, W>
{
    /// Select each collaborator before the first row.
    pub(super) const fn new(kit: &'a I, items: &'a F, binder: &'a B, words: &'a mut W) -> Self {
        Self {
            kit,
            items,
            binder,
            words,
        }
    }
}

impl<
    I: Instruments,
    F: ScalarSelectionServicePort,
    B: ExpressionBindingServicePort,
    W: ScalarWordsServicePort,
> ScalarEvaluationServicePort for ScalarEvaluationService<'_, I, F, B, W>
{
    fn row_evaluator<'a, C>(&'a mut self) -> impl RowConstructorServicePort<'a, C>
    where
        C: ColumnRead + 'a,
    {
        move |columns, answers| {
            let mut scan = RowEvaluationService::new(self.kit, self.binder, self, columns, answers);
            move |term: &Scalar, rows: &[RowNumber]| scan.evaluate_row(term, rows)
        }
    }
    /// Evaluate one file-constant expression using `file` for every column and pure literal binding.
    fn evaluate_file(
        &mut self,
        term: &Scalar,
        file: CellWord,
    ) -> Result<ScalarCell, OperatorFault> {
        Ok(match term {
            Scalar::Column(_, _, kind) => ScalarCell(*kind, file),
            Scalar::Value(kind, w) => ScalarCell(*kind, *w),
            Scalar::And(left, right) => ScalarCell::from(
                (PredicateOutcome::from(self.evaluate_file(left, file)?)
                    == PredicateOutcome::Holds)
                    && (PredicateOutcome::from(self.evaluate_file(right, file)?)
                        == PredicateOutcome::Holds),
            ),
            Scalar::Or(left, right) => ScalarCell::from(
                (PredicateOutcome::from(self.evaluate_file(left, file)?)
                    == PredicateOutcome::Holds)
                    || (PredicateOutcome::from(self.evaluate_file(right, file)?)
                        == PredicateOutcome::Holds),
            ),
            Scalar::Not(value) => ScalarCell::from(
                PredicateOutcome::from(self.evaluate_file(value, file)?) == PredicateOutcome::Fails,
            ),
            Scalar::Compare(op, left, right) => {
                let left_value = self.evaluate_file(left, file)?;
                let right_value = self.evaluate_file(right, file)?;
                self.compare_cells(*op, left, right, left_value, right_value)
            }
            Scalar::Member(left, items, neg) => {
                let subject = self.evaluate_file(left, file)?;
                let mut hit = false;
                for entry in items {
                    let alternative = self.evaluate_file(entry, file)?;
                    if self.order_cells(subject, alternative) == Some(Ordering::Equal) {
                        hit = true;
                        break;
                    }
                }
                ScalarCell::from(hit == (*neg == Membership::Inside))
            }
            Scalar::MemberSet(left, kind, set, neg) => {
                let subject = self.evaluate_file(left, file)?;
                self.evaluate_member_set(subject, *kind, set, *neg)
            }
            Scalar::Test(test, left, scope) => {
                let value = self.evaluate_file(left, file)?;
                self.test_scalar(test, value, *scope, None)
            }
            Scalar::RejectedPattern(pattern, reason, arguments) => {
                for argument in arguments {
                    let _value = self.evaluate_file(argument, file)?;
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
                    values.push(self.evaluate_file(argument, file)?);
                }
                let item = self.scalar_function(*function)?;
                match FunctionKind::from(item) {
                    FunctionKind::MakeText => self.make_text(item, &values)?,
                    FunctionKind::Predicate => {
                        let [left, right] = values[..] else {
                            return Err(OperatorFault::WrongBinding);
                        };
                        if PredicateMode::from(item) == PredicateMode::TextOnly
                            && Option::<TextId>::from(right).is_none()
                        {
                            return Ok(ScalarCell::from(false));
                        }
                        let test = self
                            .binder
                            .bind_expression(*function, self.spelling(right).0.as_ref().into())?;
                        ScalarCell::from(self.matched(left.0, left.1, &test))
                    }
                }
            }
        })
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
        match predicate {
            Scalar::And(left, right) => match self.file_rejection(left, file, file_domain) {
                FileDecision::Proceed => self.file_rejection(right, file, file_domain),
                rejected @ FileDecision::Rejected(_) => rejected,
            },
            Scalar::Value(..) => FileDecision::Proceed,
            term if row_column(term, file_domain).is_none() => {
                let value = self.evaluate_file(term, file);
                match value {
                    Ok(value) if PredicateOutcome::from(value) == PredicateOutcome::Fails => {
                        FileDecision::Rejected(term)
                    }
                    _ => FileDecision::Proceed,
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
            | Scalar::Call(..) => FileDecision::Proceed,
        }
    }
}
impl<
    I: Instruments,
    F: ScalarSelectionServicePort,
    B: ExpressionBindingServicePort,
    W: ScalarWordsServicePort,
> ScalarValuesServicePort for ScalarEvaluationService<'_, I, F, B, W>
{
    /// Evaluate a dynamic `glob_any` or `matches` predicate with worker-local per-`TextId` caching.
    fn evaluate_dynamic_pattern(
        &mut self,
        function: Function,
        left: ScalarCell,
        right: ScalarCell,
        answers: &mut AnswerBank,
    ) -> Result<ScalarCell, OperatorFault> {
        let Some(slot) = self.lookup_dynamic_pattern_slot(function, right, answers) else {
            let test = self
                .binder
                .bind_expression(function, self.spelling(right).0.as_ref().into())?;
            return Ok(ScalarCell::from(self.matched(left.0, left.1, &test)));
        };
        if slot.state == DynamicPatternState::Missing {
            let compiled = self
                .binder
                .bind_expression(function, self.symbol(slot.key.symbol))?;
            store_dynamic_pattern(answers, slot.key, slot.scope, compiled);
        }
        // Even on eviction the chosen map must retain the just-resolved key.
        self.eval_cached_dynamic_pattern(answers, slot.key, slot.scope, left)
            .ok_or(OperatorFault::UnboundKey)
    }

    fn symbol(&self, id: TextId) -> TextBytes<'_> {
        TextBytes::from(&self.words.symbols()[id])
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
            u64::from(u32::from(self.words.intern_word(text.0.as_slice().into()))).into(),
        ))
    }
    fn compare_cells(
        &mut self,
        op: Comparator,
        left_term: &Scalar,
        right_term: &Scalar,
        left_value: ScalarCell,
        right_value: ScalarCell,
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
                CellKind::Symbol
                    | CellKind::Number
                    | CellKind::Node
                    | CellKind::Span
                    | CellKind::Flag
            )
        {
            if u64::from(left_value.1) == u64::MAX || u64::from(right_value.1) == u64::MAX {
                false
            } else {
                (left_value.1 == right_value.1) == (op == Comparator::Equal)
            }
        } else {
            self.order_cells(left_value, right_value)
                .is_some_and(|order| match op {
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
            MembershipHit::from((set, subject.1)) == MembershipHit::Present
        } else {
            set.words.iter().any(|&word| {
                self.order_cells(subject, ScalarCell(set_kind, word.0.into()))
                    == Some(Ordering::Equal)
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
        answers: Option<&mut AnswerBank>,
    ) -> ScalarCell {
        if let (AnswerScope::Worker(slot), Some(bank)) = (scope, answers) {
            if let Some(id) = Option::<TextId>::from(value) {
                let dictionary = self.words.symbols();
                sync_base(bank, dictionary);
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
                    return ScalarCell::from(prev.outcome == PredicateOutcome::Holds);
                }
                let was_clean = pages.local.slots.is_empty() && pages.last_file.is_none();
                let outcome = self.binder.evaluate_bound(test, self.words.path(value.1));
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
                return ScalarCell::from(outcome == PredicateOutcome::Holds);
            }
        }
        ScalarCell::from(self.matched(value.0, value.1, test))
    }
    fn lookup_dynamic_pattern_slot(
        &mut self,
        function: Function,
        right: ScalarCell,
        answers: &mut AnswerBank,
    ) -> Option<DynamicPatternSlot> {
        let symbol = Option::<TextId>::from(right)?;
        sync_base(answers, self.words.symbols());
        let scope = if u32::from(symbol) < answers.base_count.0 {
            DynamicPatternScope::Base
        } else {
            DynamicPatternScope::Local
        };
        let key = DynamicPatternKey { function, symbol };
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
    fn eval_cached_dynamic_pattern(
        &mut self,
        answers: &mut AnswerBank,
        key: DynamicPatternKey,
        scope: DynamicPatternScope,
        left: ScalarCell,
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
            let outcome = self
                .binder
                .evaluate_bound(&cached.compiled, self.words.path(left.1));
            cached.last_file = Some(FileVerdict {
                file: left.1,
                outcome,
            });
            if scope == DynamicPatternScope::Base && was_clean {
                answers.dirty_dynamic_base.push(key);
            }
            return Some(ScalarCell::from(outcome == PredicateOutcome::Holds));
        }
        Some(ScalarCell::from(self.matched(
            left.0,
            left.1,
            &cached.compiled,
        )))
    }
    fn spelling(&self, value: ScalarCell) -> WordSpelling<'_> {
        WordSpelling(match value.0 {
            CellKind::Symbol => Option::<TextId>::from(value)
                .map_or(Cow::Borrowed(&[][..]), |id| {
                    Cow::Borrowed(TextBytes::from(&self.words.symbols()[id]).into())
                }),
            CellKind::Number => {
                Cow::Owned(u64::from(value.1).cast_signed().to_string().into_bytes())
            }
            CellKind::File => Cow::Borrowed(self.words.path(value.1).into()),
            CellKind::Flag => Cow::Borrowed(if u64::from(value.1) == 1 {
                TRUE.0.as_bytes()
            } else {
                FALSE.0.as_bytes()
            }),
            CellKind::Node | CellKind::Span => Cow::Borrowed(&[]),
        })
    }
    fn order_cells(&mut self, left: ScalarCell, right: ScalarCell) -> Option<Ordering> {
        if u64::from(left.1) == u64::MAX || u64::from(right.1) == u64::MAX {
            return None;
        }
        Some(match (left.0, right.0) {
            (CellKind::Number, CellKind::Number) => {
                (u64::from(left.1).cast_signed()).cmp(&(u64::from(right.1).cast_signed()))
            }
            (CellKind::Symbol, CellKind::Symbol) => {
                if left.1 == right.1 {
                    return Some(Ordering::Equal);
                }
                let dictionary = self.words.symbols();
                let left_text: &[u8] =
                    TextBytes::from(&dictionary[Option::<TextId>::from(left)?]).into();
                let right_text: &[u8] =
                    TextBytes::from(&dictionary[Option::<TextId>::from(right)?]).into();
                left_text.cmp(right_text)
            }
            (CellKind::Symbol, CellKind::File | CellKind::Number | CellKind::Flag)
            | (CellKind::File | CellKind::Number | CellKind::Flag, CellKind::Symbol)
            | (CellKind::File, CellKind::File) => self
                .spelling(left)
                .0
                .into_owned()
                .as_slice()
                .cmp(self.spelling(right).0.as_ref()),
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
    let slot = slab.slots.get(page).copied().unwrap_or_default().0;
    if slot == 0 {
        let mut seen = PageBits::default();
        if let Some(slot_word) = seen.0.get_mut(word) {
            slot_word.0 = bit;
        }
        slab.tested.push(TestedPage {
            seen,
            default: answer,
            exceptions: None,
        });
        if let Ok(encoded) = u32::try_from(slab.tested.len())
            && let Some(dest) = slab.slots.get_mut(page)
        {
            *dest = PageSlot(encoded);
        }
        return;
    }
    let slot_idx = usize::try_from(slot).unwrap_or(1).saturating_sub(1);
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

/// Return the first column that needs an actual row instead of the open file's path.
fn row_column(term: &Scalar, file_domain: FileDomain) -> Option<ColumnNumber> {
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

impl<
    I: Instruments,
    F: ScalarSelectionServicePort,
    B: ExpressionBindingServicePort,
    W: ScalarWordsServicePort,
> ScalarMatchServicePort for ScalarEvaluationService<'_, I, F, B, W>
{
    fn matched(&self, kind: CellKind, word: CellWord, test: &BoundComparison) -> PredicateOutcome {
        self.kit.measure_leaf(
            concat!(module_path!(), stringify!(::), stringify!(matched)).into(),
            || {
                let value = ScalarCell(kind, word);
                if matches!(test.as_ref(), BoundPredicate::Finite(_))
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

/// Retain the open readers and cache for all expressions on a scan.
struct RowEvaluationService<'a, B, S, C> {
    /// Use the same binder for row and file expressions.
    binder: &'a B,
    /// Worker holding the file dictionary and scalar choices.
    scan: &'a mut S,
    /// Source cursors in plan order.
    columns: &'a [Vec<C>],
    /// Shared predicate results for this worker.
    answers: &'a mut AnswerBank,
}
impl<'a, B, S, C> RowEvaluationService<'a, B, S, C> {
    /// Borrow the resources together before visiting a row.
    pub(super) fn new<I>(
        kit: &I,
        binder: &'a B,
        scan: &'a mut S,
        columns: &'a [Vec<C>],
        answers: &'a mut AnswerBank,
    ) -> Self
    where
        I: Instruments,
    {
        kit.measure_leaf(
            concat!(module_path!(), stringify!(::row_evaluator)).into(),
            || Self {
                binder,
                scan,
                columns,
                answers,
            },
        )
    }
}
impl<
    B: ExpressionBindingServicePort,
    S: ScalarValuesServicePort + ScalarDispatchServicePort,
    C: ColumnRead,
> RowEvaluationService<'_, B, S, C>
{
    /// Resolve the selected source and column before reading the supplied position.
    fn column(
        &self,
        source: SourceOrdinal,
        col: ColumnNumber,
        kind: CellKind,
        rows: &[RowNumber],
    ) -> Result<ScalarCell, OperatorFault> {
        let table = usize::from(source);
        let index =
            usize::try_from(u32::from(col)).map_err(|_overflow| OperatorFault::MissingInput)?;
        let cursor = self
            .columns
            .get(table)
            .and_then(|source_columns| source_columns.get(index))
            .ok_or(OperatorFault::MissingInput)?;
        let row = *rows.get(table).ok_or(OperatorFault::MissingInput)?;
        Ok(ScalarCell(kind, cursor.at(row)))
    }
}
impl<
    B: ExpressionBindingServicePort,
    S: ScalarValuesServicePort + ScalarDispatchServicePort,
    C: ColumnRead,
> RowEvaluationServicePort for RowEvaluationService<'_, B, S, C>
{
    /// Evaluate one bound expression, preserving left-to-right short circuiting.
    fn evaluate_row(
        &mut self,
        term: &Scalar,
        rows: &[RowNumber],
    ) -> Result<ScalarCell, OperatorFault> {
        Ok(match term {
            Scalar::Column(source, col, kind) => self.column(*source, *col, *kind, rows)?,
            Scalar::Value(kind, word) => ScalarCell(*kind, *word),
            Scalar::And(left, right) => ScalarCell::from(
                PredicateOutcome::from(self.evaluate_row(left, rows)?) == PredicateOutcome::Holds
                    && PredicateOutcome::from(self.evaluate_row(right, rows)?)
                        == PredicateOutcome::Holds,
            ),
            Scalar::Or(left, right) => ScalarCell::from(
                PredicateOutcome::from(self.evaluate_row(left, rows)?) == PredicateOutcome::Holds
                    || PredicateOutcome::from(self.evaluate_row(right, rows)?)
                        == PredicateOutcome::Holds,
            ),
            Scalar::Not(value) => ScalarCell::from(
                PredicateOutcome::from(self.evaluate_row(value, rows)?) == PredicateOutcome::Fails,
            ),
            Scalar::Compare(op, left, right) => {
                let lv = self.evaluate_row(left, rows)?;
                let rv = self.evaluate_row(right, rows)?;
                self.scan.compare_cells(*op, left, right, lv, rv)
            }
            Scalar::Member(left, items, neg) => {
                let subject = self.evaluate_row(left, rows)?;
                let mut hit = false;
                for entry in items {
                    let alt = self.evaluate_row(entry, rows)?;
                    if self.scan.order_cells(subject, alt) == Some(Ordering::Equal) {
                        hit = true;
                        break;
                    }
                }
                ScalarCell::from(hit == (*neg == Membership::Inside))
            }
            Scalar::MemberSet(left, kind, set, neg) => {
                let subject = self.evaluate_row(left, rows)?;
                self.scan.evaluate_member_set(subject, *kind, set, *neg)
            }
            Scalar::Test(test, left, scope) => {
                let value = self.evaluate_row(left, rows)?;
                self.scan
                    .test_scalar(test, value, *scope, Some(self.answers))
            }
            Scalar::RejectedPattern(pattern, reason, arguments) => {
                for argument in arguments {
                    let _value = self.evaluate_row(argument, rows)?;
                }
                return Err(OperatorFault::InvalidPattern(Box::new(
                    InvalidPatternFault {
                        pattern: pattern.clone(),
                        reason: reason.as_ref().clone(),
                    },
                )));
            }
            Scalar::Call(function, arguments) => {
                let item = self.scan.scalar_function(*function)?;
                match FunctionKind::from(item) {
                    FunctionKind::MakeText => {
                        let mut values = Vec::with_capacity(arguments.len());
                        for argument in arguments {
                            values.push(self.evaluate_row(argument, rows)?);
                        }
                        self.scan.make_text(item, &values)?
                    }
                    FunctionKind::Predicate => {
                        let [left_arg, right_arg] = arguments.as_slice() else {
                            return Err(OperatorFault::WrongBinding);
                        };
                        let left = self.evaluate_row(left_arg, rows)?;
                        let right = self.evaluate_row(right_arg, rows)?;
                        let mode = PredicateMode::from(item);
                        if mode == PredicateMode::TextOnly
                            && Option::<TextId>::from(right).is_none()
                        {
                            return Ok(ScalarCell::from(false));
                        }
                        // The selected capability determines cache eligibility. Key and bind
                        // by the requested name so the binder applies the mapping only once.
                        if matches!(mode, PredicateMode::Pattern | PredicateMode::Patterns) {
                            return self.scan.evaluate_dynamic_pattern(
                                *function,
                                left,
                                right,
                                self.answers,
                            );
                        }
                        let test = self.binder.bind_expression(
                            *function,
                            self.scan.spelling(right).0.as_ref().into(),
                        )?;
                        ScalarCell::from(self.scan.matched(left.0, left.1, &test))
                    }
                }
            }
        })
    }
}

/// Store a freshly compiled dynamic pattern into `answers` under its bounded base/local map.
fn store_dynamic_pattern(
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

/// Ensure the worker's cached base verdicts belong to `dictionary`'s immutable frozen base.
fn sync_base(bank: &mut AnswerBank, dictionary: &Dictionary) {
    let current = dictionary.as_ref();
    if bank
        .base
        .as_ref()
        .is_some_and(|prev| BodyMatch::from((prev, current)) == BodyMatch::Shared)
    {
        return;
    }
    for pages in &mut bank.matchers {
        for slab in [&mut pages.base, &mut pages.local] {
            slab.slots.clear();
            slab.tested.clear();
            slab.exceptions.clear();
            slab.slots.shrink_to(SOFT_CAP_PAGE_SLOTS);
            slab.tested.shrink_to(SOFT_CAP_TESTED_PAGES);
            slab.exceptions.shrink_to(SOFT_CAP_PAGE_EXCEPTIONS);
        }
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
