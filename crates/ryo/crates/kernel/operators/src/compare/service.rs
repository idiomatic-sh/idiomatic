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
use instrumentation::{Instruments, PointName};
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
    pub point: PointName,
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
        let start = self.instruments.enter(item.point);
        let result = prepare(item.operation, right);
        self.instruments.leave(start, &[]);
        result
    }
    fn bind_globs(&self, patterns: &[LiteralText]) -> Result<BoundComparison, OperatorFault> {
        let start = self.instruments.enter(glob_any::item::GlobAnyItem::POINT);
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
pub(crate) fn retain(expr: &mut super::types::Scalar) {
    use super::types::{AnswerScope, Scalar};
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
