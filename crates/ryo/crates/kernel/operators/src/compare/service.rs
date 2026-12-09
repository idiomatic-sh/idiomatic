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
impl std::borrow::Borrow<[u8]> for super::types::ComparedSpelling {
    fn borrow(&self) -> &[u8] {
        &self.0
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
    interface::{FunctionOperation, FunctionsItem},
};
use super::collections::functions::{
    ends_with, float_text_gte, glob_any, integer_successor, natural_lt, numeric_gte, starts_with,
};
use super::types::{BoundComparison, BoundPredicate};
use crate::compare::interface::Compare;
use crate::compare::types::Function;
use crate::compare::types::{LiteralText, PredicateOutcome};
use crate::operator_catalog::errors::OperatorFault;
use crate::run::types::OperatorsPoint;
use instrumentation::Instruments;
use ryo_symbols::TextBytes;

/// Factory for comparisons with a compiled literal side.
#[derive(Clone, Debug)]
pub struct CompareService<I> {
    /// Receives the point and counts when a literal is bound.
    instruments: I,
}
impl<I: Instruments> CompareService<I> {
    /// Use the selected instrumentation for binding. Row evaluation remains unobserved.
    pub fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
/// One entry in the closed scalar vocabulary.
pub(crate) struct ScalarFunction {
    /// Function identifier passed to an injected binder.
    pub name: Function,
    /// The capability supplied by the function's owner.
    pub operation: FunctionOperation,
    /// Identifies this function in binding observations.
    pub point: OperatorsPoint,
}
/// Build a dispatch entry from the owning function implementation.
const fn scalar<T>() -> ScalarFunction
where
    T: FunctionsItem,
{
    ScalarFunction {
        name: T::NAME,
        operation: T::OPERATION,
        point: T::POINT,
    }
}
/// Select the scalar owner once for this typed expression.
pub(crate) fn scalar_function(function: Function) -> ScalarFunction {
    match function {
        Function::Camel => scalar::<functions::camel::item::CamelItem>(),
        Function::Concat => scalar::<functions::concat::item::ConcatItem>(),
        Function::EndsWith => scalar::<ends_with::item::EndsWithItem>(),
        Function::FloatTextGreaterOrEqual => {
            scalar::<float_text_gte::item::FloatTextGreaterOrEqualItem>()
        }
        Function::GlobAny => scalar::<glob_any::item::GlobAnyItem>(),
        Function::IntegerSuccessor => scalar::<integer_successor::item::IntegerSuccessorItem>(),
        Function::Kebab => scalar::<functions::kebab::item::KebabItem>(),
        Function::Lower => scalar::<functions::lower::item::LowerItem>(),
        Function::Matches => scalar::<functions::matches::item::MatchesItem>(),
        Function::NaturalLess => scalar::<natural_lt::item::NaturalLessItem>(),
        Function::NumericGreaterOrEqual => scalar::<numeric_gte::item::NumericGreaterOrEqualItem>(),
        Function::Pascal => scalar::<functions::pascal::item::PascalItem>(),
        Function::Snake => scalar::<functions::snake::item::SnakeItem>(),
        Function::StartsWith => scalar::<starts_with::item::StartsWithItem>(),
    }
}
impl<I: Instruments> Compare for CompareService<I> {
    fn bind(
        &self,
        function: Function,
        right: TextBytes<'_>,
    ) -> Result<BoundComparison, OperatorFault> {
        let item = scalar_function(function);
        let start = self.instruments.enter(item.point.into());
        let result = prepare(item.operation, right);
        self.instruments.leave(start, &[]);
        result
    }
    fn bind_globs(&self, patterns: &[LiteralText]) -> Result<BoundComparison, OperatorFault> {
        let start = self
            .instruments
            .enter(glob_any::item::GlobAnyItem::POINT.into());
        let program = crate::compare::concepts::glob_matching::service::bind(patterns.iter().map(
            |pattern| crate::compare::concepts::glob_pattern::types::GlobText(pattern.as_ref()),
        ));
        self.instruments.leave(start, &[]);
        Ok(BoundComparison::from(BoundPredicate::Globs(program)))
    }
}
/// Compile a scalar comparison with a right operand already resolved to bytes.
pub(crate) fn bind_literal(
    function: Function,
    bytes: TextBytes<'_>,
) -> Result<BoundComparison, OperatorFault> {
    prepare(scalar_function(function).operation, bytes)
}
/// Only predicates admit a fixed right operand.
fn prepare(
    operation: FunctionOperation,
    bytes: TextBytes<'_>,
) -> Result<BoundComparison, OperatorFault> {
    match operation {
        FunctionOperation::Predicate(bind) => bind(bytes),
        FunctionOperation::MakeText(_) => Err(OperatorFault::WrongTest),
    }
}
/// Compare one subject to the pre-bound literal without recompiling a pattern.
#[must_use = "the verdict determines whether the row is retained"]
pub fn holds(comparison: &BoundComparison, text: TextBytes<'_>) -> PredicateOutcome {
    let bytes = <&[u8]>::from(text);
    let answer = match comparison.as_ref() {
        BoundPredicate::Prefix(right) => return starts_with::item::holds(text, right),
        BoundPredicate::Suffix(right) => return ends_with::item::holds(text, right),
        BoundPredicate::Regex(regex) => regex.is_match(bytes),
        BoundPredicate::Globs(program) => {
            return crate::compare::concepts::glob_matching::service::holds(program, text);
        }
        BoundPredicate::Natural(right) => natural_lt::item::order(
            super::types::ScalarText(&String::from_utf8_lossy(bytes)),
            super::types::ScalarText(right.as_ref()),
        )
        .is_lt(),
        BoundPredicate::Numeric(right) => {
            matches!((numeric_gte::item::number(text),right),(Some(left),Some(right)) if left>=*right)
        }
        BoundPredicate::Finite(right) => {
            matches!((float_text_gte::item::number(text),right),(Some(left),Some(right)) if left>=*right)
        }
        BoundPredicate::Successor(right) => return integer_successor::item::holds(text, *right),
    };
    if answer {
        PredicateOutcome::Holds
    } else {
        PredicateOutcome::Fails
    }
}

/// Index by the file's current symbol ID; reuse a previously encountered spelling across renumbering.
pub(super) fn symbol(
    results: &std::sync::Mutex<super::types::SymbolAnswers>,
    id: ryo_symbols::TextId,
    word: TextBytes<'_>,
    test: impl FnOnce() -> PredicateOutcome,
) -> PredicateOutcome {
    let spelling = <&[u8]>::from(word);
    let mut answers = results
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(known) = answers.ids.get(&id)
        && known.spelling.0.as_ref() == spelling
    {
        return known.verdict;
    }
    let (known, answer) = if let Some((known, answer)) = answers.spellings.get_key_value(spelling) {
        (known.clone(), *answer)
    } else {
        let answer = test();
        #[cfg(test)]
        {
            answers.evaluations.0 += 1;
        }
        let known = super::types::ComparedSpelling(std::sync::Arc::from(spelling));
        let previous = answers.spellings.insert(known.clone(), answer);
        debug_assert!(
            previous.is_none(),
            "spelling was absent in this locked table"
        );
        (known, answer)
    };
    drop(answers.ids.insert(
        id,
        super::types::SymbolAnswer {
            spelling: known,
            verdict: answer,
        },
    ));
    answer
}

/// Allocate result tables for the regex/glob predicates in one worker’s private expression.
pub(crate) fn retain(expr: &mut Scalar) {
    match expr {
        Scalar::Test(test, subject, scope) => {
            if matches!(
                test.as_ref(),
                BoundPredicate::Regex(_) | BoundPredicate::Globs(_)
            ) {
                *scope = AnswerScope::Worker(Box::default());
            }
            retain(subject);
        }
        Scalar::Compare(_, left, right) | Scalar::And(left, right) | Scalar::Or(left, right) => {
            retain(left);
            retain(right);
        }
        Scalar::Member(left, items, _) => {
            retain(left);
            items.iter_mut().for_each(retain);
        }
        Scalar::Not(operand) => retain(operand),
        Scalar::Call(_, operands) | Scalar::RejectedPattern(_, _, operands) => {
            operands.iter_mut().for_each(retain);
        }
        Scalar::Column(..) | Scalar::Value(..) => {}
    }
}

use super::concepts::binding::interface::{ScalarCompare, ScalarWords};
use super::constants::{FALSE, TRUE};
use super::schema::{ScalarCell, WordSpelling};
use super::types::{AnswerScope, Comparator, Scalar, SourceAlias};
use crate::operator_catalog::concepts::tokens::types::SourceOrdinal;
use ryo_symbols::{Intern, Lookup as _};
use ryo_table::{CellKind, CellWord, ColumnNumber, ColumnRead, RowNumber, Shape};
use std::borrow::Cow;

impl<T: Compare> ScalarCompare for T {
    fn bind_comparison(
        &self,
        function: Function,
        right: TextBytes<'_>,
    ) -> Result<BoundComparison, OperatorFault> {
        self.bind(function, right)
    }

    fn bind_glob_list(&self, patterns: &[LiteralText]) -> Result<BoundComparison, OperatorFault> {
        self.bind_globs(patterns)
    }

    fn bind_expression<'a>(
        &self,
        expr: &PlanExpression,
        shapes: &[&Shape],
        aliases: impl Iterator<Item = &'a SourceAlias> + Clone,
        symbols: &mut impl Intern,
        admission: &mut Option<Box<OperatorFault>>,
    ) -> Result<Scalar, OperatorFault> {
        super::concepts::binding::service::bind(expr, shapes, aliases, self, symbols, admission)
    }

    fn selected<C>(
        &self,
        predicate: &Scalar,
        columns: &[Vec<C>],
        rows: &[RowNumber],
        resources: &mut impl ScalarWords,
    ) -> Result<PredicateOutcome, OperatorFault>
    where
        C: ColumnRead,
    {
        selected(predicate, columns, rows, resources, self)
    }

    fn projected<C>(
        &self,
        operand: &Scalar,
        columns: &[Vec<C>],
        rows: &[RowNumber],
        resources: &mut impl ScalarWords,
    ) -> Result<CellWord, OperatorFault>
    where
        C: ColumnRead,
    {
        projected(operand, columns, rows, resources, self)
    }
}

/// Evaluate one bound expression against the supplied row reader.
fn evaluate(
    term: &Scalar,
    read: &impl Fn(SourceOrdinal, ColumnNumber) -> Result<CellWord, OperatorFault>,
    res: &mut impl ScalarWords,
    bind: &impl Fn(Function, TextBytes<'_>) -> Result<BoundComparison, OperatorFault>,
) -> Result<ScalarCell, OperatorFault> {
    let mut eval = |operand: &Scalar| evaluate(operand, read, res, bind);
    Ok(match term {
        Scalar::Column(source, column, kind) => ScalarCell(*kind, read(*source, *column)?),
        Scalar::Value(kind, w) => ScalarCell(*kind, *w),
        Scalar::And(left, right) => ScalarCell::from(
            (verdict(eval(left)?) == PredicateOutcome::Holds)
                && (verdict(eval(right)?) == PredicateOutcome::Holds),
        ),
        Scalar::Or(left, right) => ScalarCell::from(
            (verdict(eval(left)?) == PredicateOutcome::Holds)
                || (verdict(eval(right)?) == PredicateOutcome::Holds),
        ),
        Scalar::Not(value) => ScalarCell::from(verdict(eval(value)?) == PredicateOutcome::Fails),
        Scalar::Compare(op, left, right) => {
            let left_value = eval(left)?;
            let right_value = eval(right)?;
            let result = if matches!(
                (left.as_ref(), right.as_ref()),
                (Scalar::Column(..), Scalar::Column(..))
            ) && left_value.0 == right_value.0
                && matches!(op, Comparator::Equal | Comparator::NotEqual)
            {
                (left_value.1 == right_value.1 && u64::from(left_value.1) != u64::MAX)
                    == (*op == Comparator::Equal)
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
        Scalar::Member(left, items, neg) => {
            let subject = eval(left)?;
            let mut hit = false;
            for entry in items {
                let alternative = evaluate(entry, read, res, bind)?;
                if compare(subject, alternative, res) == Some(std::cmp::Ordering::Equal) {
                    hit = true;
                    break;
                }
            }
            ScalarCell::from(hit == (*neg == super::types::Membership::Inside))
        }
        Scalar::Test(test, left, scope) => {
            let value = eval(left)?;
            if let AnswerScope::Worker(results) = scope
                && let Some(id) = spelling_id(value)
            {
                let spelling = res.symbols().text(id);
                ScalarCell::from(
                    symbol(results, id, spelling, || holds(test, spelling))
                        == PredicateOutcome::Holds,
                )
            } else {
                ScalarCell::from(matched(value, test, res))
            }
        }
        Scalar::RejectedPattern(pattern, reason, arguments) => {
            for argument in arguments {
                let _value = eval(argument)?;
            }
            return Err(OperatorFault::InvalidPattern {
                pattern: pattern.clone(),
                reason: reason.as_ref().clone(),
            });
        }
        Scalar::Call(function, arguments) => {
            let values = arguments.iter().map(eval).collect::<Result<Vec<_>, _>>()?;
            apply(*function, &values, res, bind)?
        }
    })
}

/// Apply a dynamic call after all its operands have been evaluated in source order.
fn apply(
    function: Function,
    values: &[ScalarCell],
    res: &mut impl ScalarWords,
    bind: &impl Fn(Function, TextBytes<'_>) -> Result<BoundComparison, OperatorFault>,
) -> Result<ScalarCell, OperatorFault> {
    let item = scalar_function(function);
    let FunctionOperation::MakeText(write) = item.operation else {
        let [left, right] = values[..] else {
            return Err(OperatorFault::WrongBinding);
        };
        if item.name == Function::FloatTextGreaterOrEqual && spelling_id(right).is_none() {
            return Ok(ScalarCell::from(false));
        }
        let test = bind(item.name, spelling(right, res).0.as_ref().into())?;
        return Ok(ScalarCell::from(matched(left, &test, res)));
    };
    let mut scratch = super::types::MadeText::default();
    if let [value] = values[..] {
        write(&[spelling(value, res).0.as_ref().into()], &mut scratch)?;
    } else {
        let pieces = values
            .iter()
            .map(|value| spelling(*value, res).0.into_owned())
            .collect::<Vec<_>>();
        let inputs = pieces
            .iter()
            .map(|piece| piece.as_slice().into())
            .collect::<Vec<_>>();
        write(&inputs, &mut scratch)?;
    }
    Ok(ScalarCell(
        CellKind::Symbol,
        u64::from(u32::from(res.symbols().intern(scratch.0.as_slice().into()))).into(),
    ))
}

/// File-constant conjuncts use the file's path word in every file column position.
/// The ordinary scalar evaluator preserves the same comparison and text semantics as a row.
pub(crate) fn file_rejection<'a>(
    predicate: &'a Scalar,
    file: CellWord,
    words: &mut impl ScalarWords,
) -> Option<&'a Scalar> {
    match predicate {
        Scalar::And(left, right) => {
            file_rejection(left, file, words).or_else(|| file_rejection(right, file, words))
        }
        Scalar::Value(..) => None,
        term if row_column(term).is_none() => {
            let value = evaluate(term, &|_, _| Ok(file), words, &bind_literal);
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
        | Scalar::Test(..)
        | Scalar::RejectedPattern(..)
        | Scalar::Call(..) => None,
    }
}

/// Return the first column that needs an actual row instead of the open file's path.
fn row_column(term: &Scalar) -> Option<ColumnNumber> {
    match term {
        Scalar::Column(_, column, kind) => (*kind != CellKind::File).then_some(*column),
        Scalar::Value(..) => None,
        Scalar::Compare(_, left, right) | Scalar::And(left, right) | Scalar::Or(left, right) => {
            row_column(left).or_else(|| row_column(right))
        }
        Scalar::Not(inner) | Scalar::Test(_, inner, _) => row_column(inner),
        Scalar::Member(inner, items, _) => {
            row_column(inner).or_else(|| items.iter().find_map(row_column))
        }
        Scalar::Call(_, items) | Scalar::RejectedPattern(_, _, items) => {
            items.iter().find_map(row_column)
        }
    }
}

/// Read the source cursors required for this expression.
fn row_value<C>(
    expression: &Scalar,
    columns: &[Vec<C>],
    rows: &[RowNumber],
    resources: &mut impl ScalarWords,
    compare: &impl ScalarCompare,
) -> Result<ScalarCell, OperatorFault>
where
    C: ColumnRead,
{
    evaluate(
        expression,
        &|source, column| {
            let index = usize::try_from(u32::from(column))
                .map_err(|_overflow| OperatorFault::MissingInput)?;
            let cursor = columns
                .get(usize::from(source))
                .and_then(|table| table.get(index))
                .ok_or(OperatorFault::MissingInput)?;
            Ok(cursor.at(*rows
                .get(usize::from(source))
                .ok_or(OperatorFault::MissingInput)?))
        },
        resources,
        &|function, right| compare.bind_comparison(function, right),
    )
}

/// Test a prepared predicate against the source cursors.
pub(crate) fn selected<C>(
    predicate: &Scalar,
    columns: &[Vec<C>],
    rows: &[RowNumber],
    resources: &mut impl ScalarWords,
    compare: &impl ScalarCompare,
) -> Result<PredicateOutcome, OperatorFault>
where
    C: ColumnRead,
{
    Ok(verdict(row_value(
        predicate, columns, rows, resources, compare,
    )?))
}

/// Evaluate one output expression into the worker's word domain.
pub(crate) fn projected<C>(
    operand: &Scalar,
    columns: &[Vec<C>],
    rows: &[RowNumber],
    resources: &mut impl ScalarWords,
    compare: &impl ScalarCompare,
) -> Result<CellWord, OperatorFault>
where
    C: ColumnRead,
{
    Ok(row_value(operand, columns, rows, resources, compare)?.1)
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
        Scalar::Not(value) => matcher(value),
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
        Scalar::RejectedPattern(pattern, reason, arguments) => Scalar::RejectedPattern(
            pattern.clone(),
            std::sync::Arc::clone(reason),
            arguments.iter().map(fork).collect(),
        ),
        Scalar::Call(name, list) => Scalar::Call(*name, list.iter().map(fork).collect()),
    }
}

/// Only the true flag admits a row.
fn verdict(value: ScalarCell) -> PredicateOutcome {
    if value.0 == CellKind::Flag && u64::from(value.1) == 1 {
        PredicateOutcome::Holds
    } else {
        PredicateOutcome::Fails
    }
}

/// Only an addressable symbol has a dictionary spelling.
fn spelling_id(value: ScalarCell) -> Option<ryo_symbols::TextId> {
    let Ok(id) = u32::try_from(u64::from(value.1)) else {
        return None;
    };
    (value.0 == CellKind::Symbol).then_some(id.into())
}

/// Apply a fixed predicate after retaining the actual row's cell domain.
fn matched(
    value: ScalarCell,
    test: &BoundComparison,
    words: &mut impl ScalarWords,
) -> PredicateOutcome {
    if matches!(test.as_ref(), BoundPredicate::Finite(_)) && spelling_id(value).is_none() {
        return PredicateOutcome::Fails;
    }
    holds(test, spelling(value, words).0.as_ref().into())
}

/// Render the signed cell domain exactly as the native executor does.
fn spelling(value: ScalarCell, words: &mut impl ScalarWords) -> WordSpelling<'_> {
    WordSpelling(match value.0 {
        CellKind::Symbol => spelling_id(value).map_or(Cow::Borrowed(&[][..]), |id| {
            Cow::Borrowed(words.symbols().text(id).into())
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
fn compare(
    left: ScalarCell,
    right: ScalarCell,
    res: &mut impl ScalarWords,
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
            let left_text: &[u8] = dictionary.text(spelling_id(left)?).into();
            let right_text: &[u8] = dictionary.text(spelling_id(right)?).into();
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
