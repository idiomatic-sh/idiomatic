//! Shared worker fixture for comparator unit tests.
use crate::compare::collections::functions::interface::{FunctionKind, PredicateMode};
use crate::compare::concepts::expression_binding::interface::ExpressionBindingServicePort;
use crate::compare::concepts::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::compare::concepts::scalar_selection::interface::ScalarSelectionServicePort;
use crate::compare::concepts::scalar_values::interface::ScalarValuesServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;

use crate::compare::concepts::glob_compiler::interface::GlobCompilerServicePort;
use crate::compare::concepts::scalar_dispatch::interface::ScalarDispatchServicePort as _;
use crate::compare::concepts::scalar_words::interface::ScalarWordsServicePort;
use crate::compare::schema::ScalarCell;
use crate::compare::types::Membership;
use crate::compare::types::{AnswerBank, Function, PredicateOutcome, Scalar};
use crate::file_resources::interface::FileResourcesServicePort;
use crate::file_resources::types::CapturePath;
use crate::file_resources::types::OpenFileBytes;
use crate::operator_catalog::errors::InvalidPatternFault;
use crate::operator_catalog::errors::OperatorFault;
use crate::render_rows::interface::RenderRowsServicePort;
use crate::render_rows::types::RenderOutcome;
use crate::render_rows::types::RenderRequest;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextId, TextLookup};
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::table::types::{CellWord, DirectSlice, RowNumber};
use std::cmp::Ordering;

/// Literal expressions never request a table cursor or a rendered document.
#[derive(Clone, Copy)]
pub(super) enum Unread {}
impl ColumnRead for Unread {
    fn at(&self, _row: RowNumber) -> CellWord {
        match *self {}
    }
    fn direct_slice(&self) -> DirectSlice<'_> {
        DirectSlice::Translated
    }
}
impl RenderRowsServicePort for Unread {
    fn render<'a>(
        &mut self,
        _requests: impl Iterator<Item = RenderRequest<'a>>,
        _each: impl FnMut(RenderOutcome) -> Result<(), OperatorFault>,
    ) -> Result<(), OperatorFault> {
        match *self {}
    }
}
/// A worker that supplies the real symbol spelling for every interned word.
pub(super) struct Worker<Words>(Dictionary, Words);
impl<Words: InternServicePort> Worker<Words> {
    /// Start with the standard reserved IDs and no ordinary words.
    pub(super) fn empty(dictionaries: Words) -> Self {
        Self(
            dictionaries.layer(&FrozenDictionary::default()),
            dictionaries,
        )
    }
}
impl<Words: InternServicePort> FileResourcesServicePort for Worker<Words> {
    fn find_word(&self, text: TextBytes<'_>) -> TextLookup {
        self.1.find(&self.0, text)
    }
    fn intern_word(&mut self, text: TextBytes<'_>) -> TextId {
        self.1.intern(&mut self.0, text)
    }
    fn words(&self) -> &Dictionary {
        &self.0
    }

    type Render<'a> = Unread;
    fn path(&self, _file: CellWord) -> TextBytes<'_> {
        panic!("no path operand")
    }
    fn capture_path(&self, _file: CellWord) -> Result<CapturePath, OperatorFault> {
        panic!("no captures")
    }
    fn absent_word(&self) -> TextId {
        panic!("no absent-word lookup")
    }
    fn renderer(&mut self) -> Self::Render<'_> {
        panic!("scalar comparison cannot render")
    }
    fn source(&self) -> OpenFileBytes<'_> {
        panic!("scalar comparison cannot read the source file")
    }
    fn symbols(&mut self) -> &mut Dictionary {
        &mut self.0
    }
}

/// Reference evaluator for the unit tests, using the configured scalar bindings.
pub(crate) struct PureComparison<B>(pub(crate) B);
impl<B> PureComparison<B>
where
    B: ScalarBindingsServicePort
        + ObservationServicePort
        + ExpressionBindingServicePort
        + GlobCompilerServicePort,
    B::Selection: ScalarSelectionServicePort,
{
    fn values<'a>(
        &'a self,
        words: &'a mut impl ScalarWordsServicePort,
    ) -> impl ScalarValuesServicePort + 'a {
        crate::compare::concepts::scalar_evaluation::factory::values(
            self.0.operation_observer(),
            self.0.selected_functions(),
            &self.0,
            words,
        )
    }

    /// Evaluate one bound expression against row cursors using pure literal binding (for unit tests).
    fn evaluate_row_pure<C>(
        &self,
        term: &Scalar,
        columns: &[Vec<C>],
        rows: &[RowNumber],
        res: &mut impl ScalarValuesServicePort,
    ) -> Result<ScalarCell, OperatorFault>
    where
        C: ColumnRead,
    {
        Ok(match term {
            Scalar::Column(source, column, kind) => {
                let table = usize::from(*source);
                let row = rows.get(table).ok_or(OperatorFault::MissingInput)?;
                let index = usize::try_from(u32::from(*column))
                    .map_err(|_overflow| OperatorFault::MissingInput)?;
                let cursor = columns
                    .get(table)
                    .and_then(|input| input.get(index))
                    .ok_or(OperatorFault::MissingInput)?;
                ScalarCell(*kind, cursor.at(*row))
            }
            Scalar::Value(kind, w) => ScalarCell(*kind, *w),
            Scalar::And(left, right) => ScalarCell::from(
                (PredicateOutcome::from(self.evaluate_row_pure(left, columns, rows, res)?)
                    == PredicateOutcome::Holds)
                    && (PredicateOutcome::from(self.evaluate_row_pure(right, columns, rows, res)?)
                        == PredicateOutcome::Holds),
            ),
            Scalar::Or(left, right) => ScalarCell::from(
                (PredicateOutcome::from(self.evaluate_row_pure(left, columns, rows, res)?)
                    == PredicateOutcome::Holds)
                    || (PredicateOutcome::from(self.evaluate_row_pure(right, columns, rows, res)?)
                        == PredicateOutcome::Holds),
            ),
            Scalar::Not(value) => ScalarCell::from(
                PredicateOutcome::from(self.evaluate_row_pure(value, columns, rows, res)?)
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
                let item = self.0.scalar_function(*function)?;
                match FunctionKind::from(item) {
                    FunctionKind::MakeText => res.make_text(item, &values)?,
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
                            .0
                            .bind_literal(*function, res.spelling(right).0.as_ref().into())?;
                        ScalarCell::from(res.matched(left.0, left.1, &test))
                    }
                }
            }
        })
    }
    /// Test a prepared predicate against source cursors in unit tests.
    pub(crate) fn selected_pure<C>(
        &self,
        predicate: &Scalar,
        columns: &[Vec<C>],
        rows: &[RowNumber],
        resources: &mut impl ScalarWordsServicePort,
    ) -> Result<PredicateOutcome, OperatorFault>
    where
        C: ColumnRead,
    {
        Ok(PredicateOutcome::from(self.evaluate_row_pure(
            predicate,
            columns,
            rows,
            &mut self.values(resources),
        )?))
    }
    /// Evaluate one output expression into the worker's word domain in unit tests.
    pub(crate) fn projected_pure<C>(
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
            .evaluate_row_pure(operand, columns, rows, &mut self.values(resources))?
            .1)
    }
    /// Evaluate a dynamic `glob_any` or `matches` predicate with worker-local per-`TextId` caching.
    pub(crate) fn evaluate_dynamic_pattern(
        &self,
        function: Function,
        left: ScalarCell,
        right: ScalarCell,
        answers: &mut AnswerBank,
        res: &mut impl ScalarWordsServicePort,
    ) -> Result<ScalarCell, OperatorFault> {
        self.values(res)
            .evaluate_dynamic_pattern(function, left, right, answers)
    }
}
