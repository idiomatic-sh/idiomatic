//! Literal source predicates that the screen can evaluate before opening a file.
use crate::compare::types::{
    ExpressionColumn, Function, LiteralText, PlanConstant, PlanExpression, SourceAlias,
};
use crate::operator_catalog::collections::operators::select::types::SelectArguments;
use crate::prepare::types::{InputNumber, StepTest};
use ryo_symbols::Intern;
use ryo_table::{ColumnName, ColumnNumber, Shape, table::service::column_number};

/// Where a copied column can be read before the operation is executed.
pub(crate) struct SourceColumn {
    /// Producer position within the consuming operation.
    pub input: InputNumber,
    /// Column ordinal in that producer's shape.
    pub column: ColumnNumber,
}

/// Resolve a named input column when its schema is available.
pub(crate) fn read_column(
    shapes: &[&Shape],
    input: InputNumber,
    name: &ColumnName,
) -> Option<ColumnNumber> {
    let Ok(column) = column_number(shapes.get(usize::from(input))?, name.as_ref().into()) else {
        return None;
    };
    Some(column)
}

/// Trace one output column to the input that supplies its values.
pub(crate) fn source(
    select: &SelectArguments,
    shapes: &[&Shape],
    column: &ExpressionColumn,
) -> Option<SourceColumn> {
    select
        .sources
        .iter()
        .enumerate()
        .filter(|(_, source)| {
            column.alias == SourceAlias::Unwritten
                || source.alias == column.alias
                || (shapes.len() == 1 && source.alias == SourceAlias::Unwritten)
        })
        .find_map(|(input, _)| {
            read_column(shapes, input.into(), &column.column).map(|column| SourceColumn {
                input: input.into(),
                column,
            })
        })
}

/// Remaining allowance for the bounded build-139 disjunction, shared by its branches.
struct GlobBudget {
    /// Number of further calls the screen can represent.
    calls: ryo_table::Count,
    /// Total remaining bytes including each literal's separator.
    bytes: ryo_table::Count,
}
/// The recorded file predicate is usable only when every branch describes the same source
/// column. Build 139 bounds both the disjunction (32 calls) and the literal bytes (16 KiB).
fn literals<'a>(
    expr: &'a PlanExpression,
    result: &mut Vec<&'a LiteralText>,
    budget: &mut GlobBudget,
) -> Option<&'a ExpressionColumn> {
    match expr {
        PlanExpression::Or(pair) => {
            let left = literals(&pair.left, result, budget)?;
            let right = literals(&pair.right, result, budget)?;
            (left == right).then_some(left)
        }
        PlanExpression::Call(call) if call.function == Function::GlobAny => {
            let [PlanExpression::Column(column), pattern] = call.arguments.as_slice() else {
                return None;
            };
            budget.calls = usize::from(budget.calls).checked_sub(1)?.into();
            let mut add = |candidate: &'a PlanExpression| {
                let PlanExpression::Literal(PlanConstant::Text(text)) = candidate else {
                    return None;
                };
                budget.bytes = usize::from(budget.bytes)
                    .checked_sub(text.as_ref().len().checked_add(1)?)?
                    .into();
                result.push(text);
                Some(())
            };
            if let PlanExpression::List(list) = pattern {
                for term in list {
                    add(term)?;
                }
            } else {
                add(pattern)?;
            }
            Some(column)
        }
        PlanExpression::And(_)
        | PlanExpression::Call(_)
        | PlanExpression::Column(_)
        | PlanExpression::Compare(_)
        | PlanExpression::In(_)
        | PlanExpression::List(_)
        | PlanExpression::Literal(_)
        | PlanExpression::Not(_)
        | PlanExpression::NotIn(_)
        | PlanExpression::Number(_) => None,
    }
}

/// Retain conservative literal tests for screening an input before execution.
pub(crate) fn tests(
    select: &SelectArguments,
    shapes: &[&Shape],
    expr: &PlanExpression,
    symbols: &mut impl Intern,
    output: &mut Vec<StepTest>,
) {
    if let PlanExpression::And(pair) = expr {
        tests(select, shapes, &pair.left, symbols, output);
        tests(select, shapes, &pair.right, symbols, output);
        return;
    }
    let mut words = Vec::new();
    let (function, column) = if let Some(column) = literals(
        expr,
        &mut words,
        &mut GlobBudget {
            calls: 32.into(),
            bytes: (16 * 1024).into(),
        },
    ) {
        (Function::GlobAny, column)
    } else if let PlanExpression::Call(call) = expr
        && matches!(
            call.function,
            Function::StartsWith
                | Function::EndsWith
                | Function::Matches
                | Function::NaturalLess
                | Function::NumericGreaterOrEqual
                | Function::FloatTextGreaterOrEqual
                | Function::IntegerSuccessor
        )
        && let [
            PlanExpression::Column(column),
            PlanExpression::Literal(PlanConstant::Text(literal)),
        ] = call.arguments.as_slice()
    {
        words.clear();
        words.push(literal);
        (call.function, column)
    } else {
        return;
    };
    if !words.is_empty()
        && let Some(source) = source(select, shapes, column)
    {
        output.push(StepTest {
            input: source.input,
            column: source.column,
            function,
            literals: words
                .into_iter()
                .map(|text| symbols.intern(text.as_ref().as_bytes().into()))
                .collect(),
        });
    }
}
