//! Bind source-column references and scalar calls once before scanning rows.
use super::interface::ScalarCompare;
use crate::compare::types::{AnswerScope, Scalar};
use crate::compare::types::{
    ExpressionColumn, Function, FunctionCall, Membership, PlanConstant, PlanExpression, PlanNumber,
    SourceAlias,
};
use crate::operator_catalog::errors::OperatorFault;
use ryo_symbols::Intern;
use ryo_table::{CellKind, Shape};

/// Resolve a qualified column, or preserve an unqualified literal name.
fn column<'a>(
    column: &ExpressionColumn,
    shapes: &[&Shape],
    aliases: impl Iterator<Item = &'a SourceAlias> + Clone,
    symbols: &mut impl Intern,
) -> Result<Scalar, OperatorFault> {
    let mut matched = None;
    for (source_index, (alias, shape)) in aliases.zip(shapes).enumerate() {
        if matches!(column.alias, SourceAlias::Unwritten)
            || *alias == column.alias
            || (shapes.len() == 1 && matches!(alias, SourceAlias::Unwritten))
        {
            matched = Some(*shape);
            if let Ok(id) =
                ryo_table::table::service::column_number(shape, column.column.as_ref().into())
            {
                let index = usize::try_from(u32::from(id))
                    .map_err(|_overflow| OperatorFault::MissingInput)?;
                let kind = ryo_table::table::service::columns(shape)
                    .get(index)
                    .ok_or(OperatorFault::MissingInput)?
                    .kind;
                return Ok(Scalar::Column(source_index.into(), id, kind));
            }
        }
    }
    if matches!(column.alias, SourceAlias::Unwritten) {
        Ok(literal(symbols, column.column.as_ref().as_bytes().into()))
    } else {
        Err(match matched {
            Some(shape) => OperatorFault::NoColumnNamed {
                name: column.column.clone(),
                shape: shape.clone(),
            },
            None => OperatorFault::MissingInput,
        })
    }
}
/// Precompile fixed patterns and retain recursive evaluation for dynamic operands.
fn call(
    call: &FunctionCall,
    cmp: &impl ScalarCompare,
    mut recurse: impl FnMut(&PlanExpression) -> Result<Scalar, OperatorFault>,
) -> Result<Scalar, OperatorFault> {
    Ok(
        if call.function == Function::GlobAny
            && let [left, PlanExpression::List(items)] = &*call.arguments
        {
            let patterns = items
                .iter()
                .map(|item| match item {
                    PlanExpression::Literal(PlanConstant::Text(text)) => Ok(text.clone()),
                    PlanExpression::And(_)
                    | PlanExpression::Call(_)
                    | PlanExpression::Column(_)
                    | PlanExpression::Compare(_)
                    | PlanExpression::In(_)
                    | PlanExpression::List(_)
                    | PlanExpression::Literal(_)
                    | PlanExpression::Not(_)
                    | PlanExpression::NotIn(_)
                    | PlanExpression::Number(_)
                    | PlanExpression::Or(_) => Err(OperatorFault::WrongBinding),
                })
                .collect::<Result<Vec<_>, _>>()?;
            Scalar::Test(
                cmp.bind_glob_list(&patterns)?,
                Box::new(recurse(left)?),
                AnswerScope::Shared,
            )
        } else if matches!(
            crate::compare::service::scalar_function(call.function).operation,
            crate::compare::collections::functions::interface::FunctionOperation::Predicate(_)
        ) && let [left, PlanExpression::Literal(PlanConstant::Text(right))] =
            &*call.arguments
        {
            Scalar::Test(
                cmp.bind_comparison(call.function, right.as_ref().as_bytes().into())?,
                Box::new(recurse(left)?),
                AnswerScope::Shared,
            )
        } else {
            Scalar::Call(
                call.function,
                call.arguments
                    .iter()
                    .map(recurse)
                    .collect::<Result<_, _>>()?,
            )
        },
    )
}
/// Intern a literal once during binding.
fn literal(symbols: &mut impl Intern, text: ryo_symbols::TextBytes<'_>) -> Scalar {
    Scalar::Value(
        CellKind::Symbol,
        u64::from(u32::from(symbols.intern(text))).into(),
    )
}

/// Resolve column aliases and bind literal patterns before scanning.
pub(crate) fn bind<'a>(
    expr: &PlanExpression,
    shapes: &[&Shape],
    aliases: impl Iterator<Item = &'a SourceAlias> + Clone,
    cmp: &impl ScalarCompare,
    symbols: &mut impl Intern,
    admission: &mut Option<Box<OperatorFault>>,
) -> Result<Scalar, OperatorFault> {
    let mut recurse =
        |operand: &PlanExpression| bind(operand, shapes, aliases.clone(), cmp, symbols, admission);
    Ok(match expr {
        PlanExpression::Column(reference) => return column(reference, shapes, aliases, symbols),
        PlanExpression::Literal(PlanConstant::Text(text)) => {
            literal(symbols, text.as_ref().as_bytes().into())
        }
        PlanExpression::Number(PlanNumber::Whole(number))
        | PlanExpression::Literal(PlanConstant::Number(PlanNumber::Whole(number))) => {
            Scalar::Value(
                CellKind::Number,
                (i64::from(*number).cast_unsigned()).into(),
            )
        }
        PlanExpression::Compare(column) => Scalar::Compare(
            column.comparator,
            Box::new(recurse(&column.left)?),
            Box::new(recurse(&column.right)?),
        ),
        PlanExpression::And(pair) => Scalar::And(
            Box::new(recurse(&pair.left)?),
            Box::new(recurse(&pair.right)?),
        ),
        PlanExpression::Or(pair) => Scalar::Or(
            Box::new(recurse(&pair.left)?),
            Box::new(recurse(&pair.right)?),
        ),
        PlanExpression::Not(operand) => Scalar::Not(Box::new(recurse(operand)?)),
        PlanExpression::In(pair) | PlanExpression::NotIn(pair) => {
            let PlanExpression::List(items) = pair.right.as_ref() else {
                return Err(OperatorFault::WrongBinding);
            };
            Scalar::Member(
                Box::new(recurse(&pair.left)?),
                items.iter().map(recurse).collect::<Result<_, _>>()?,
                if matches!(expr, PlanExpression::NotIn(_)) {
                    Membership::Outside
                } else {
                    Membership::Inside
                },
            )
        }
        PlanExpression::Call(expression) => match call(expression, cmp, &mut recurse) {
            Err(OperatorFault::InvalidPattern { pattern, reason })
                if expression.function == Function::Matches =>
            {
                // Preserve the emitted-rule diagnosis. A worker evaluates this call only on rows
                // reaching this operand, exactly as it does for a row-supplied pattern.
                let _first = admission.get_or_insert_with(|| {
                    Box::new(OperatorFault::InvalidPattern {
                        pattern: pattern.clone(),
                        reason: reason.clone(),
                    })
                });
                let arguments = expression
                    .arguments
                    .iter()
                    .map(|value| bind(value, shapes, aliases.clone(), cmp, symbols, admission))
                    .collect::<Result<_, _>>()?;
                Scalar::RejectedPattern(pattern, std::sync::Arc::new(reason), arguments)
            }
            other => other?,
        },
        PlanExpression::List(_)
        | PlanExpression::Literal(_)
        | PlanExpression::Number(PlanNumber::Fraction(_)) => {
            return Err(OperatorFault::WrongBinding);
        }
    })
}

impl<R: crate::run::concepts::resources::interface::Resources> super::interface::ScalarWords for R {
    fn path(&self, file: ryo_table::CellWord) -> ryo_symbols::TextBytes<'_> {
        crate::run::concepts::resources::interface::Resources::path(self, file)
    }
    fn symbols(&mut self) -> &mut ryo_symbols::Dictionary {
        crate::run::concepts::resources::interface::Resources::symbols(self)
    }
}
