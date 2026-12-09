//! Arguments of the select operator.
use super::types::{Multiplicity, SelectArguments, Selection};
use crate::compare::concepts::binding::interface::ScalarCompare;
use crate::compare::types::PredicateOutcome;
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::concepts::arguments::types::{RowCondition, SelectedColumns};
use crate::run::concepts::resources::interface::Resources;

/// The input steps read by this call, in written order.
pub(crate) fn inputs(arguments: &SelectArguments) -> StepInputs {
    StepInputs(arguments.sources.iter().map(|source| source.step).collect())
}

use crate::operator_catalog::errors::OperatorFault;
use ryo_table::Shape;
/// Derive this operator’s output columns without reading any rows.
pub(crate) fn shape(
    arguments: &SelectArguments,
    shapes: &[&Shape],
) -> Result<Shape, OperatorFault> {
    crate::operator_catalog::concepts::select_execution::service::projected(arguments, shapes)
}

use crate::compare::types::Scalar;

use ryo_symbols::Intern;
use ryo_table::{CellKind, ColumnNumber, TableRead, TableWrite};
/// The prepared predicate used for native input and early-stop decisions.
pub(crate) fn condition(selection: &Selection) -> &Scalar {
    &selection.condition
}

/// Bind a select against the supplied source schemas and comparison implementation.
pub(crate) fn prepare(
    args: &SelectArguments,
    shapes: &[&Shape],
    compare: &impl ScalarCompare,
    symbols: &mut impl Intern,
) -> Result<Selection, OperatorFault> {
    let mut admission = None;
    let mut resolve = |expr: &crate::compare::types::PlanExpression| {
        compare
            .bind_expression(
                expr,
                shapes,
                args.sources.iter().map(|source| &source.alias),
                symbols,
                &mut admission,
            )
            .map_err(|later| admission.take().map_or(later, |first| *first))
    };
    let condition = match &args.condition {
        RowCondition::Every => Scalar::Value(CellKind::Flag, 1.into()),
        RowCondition::Tested(expr) => resolve(crate::compare::service::expression(expr))?,
    };
    let values = match &args.columns {
        SelectedColumns::All => {
            let mut names = rustc_hash::FxHashSet::default();
            let mut fields = Vec::new();
            for (source, shape) in shapes.iter().enumerate() {
                for (i, col) in ryo_table::table::service::columns(shape).iter().enumerate() {
                    if names.insert(&col.name) {
                        fields.push(Scalar::Column(
                            source.into(),
                            u32::try_from(i)
                                .map_err(|_cause| OperatorFault::ShapeMismatch)?
                                .into(),
                            col.kind,
                        ));
                    }
                }
            }
            fields
        }
        SelectedColumns::Items(items) => items
            .as_ref()
            .0
            .as_ref()
            .iter()
            .map(|item| resolve(&item.value))
            .collect::<Result<_, _>>()?,
    };
    let distinct = matches!(shapes, [source] if values.len() < ryo_table::table::service::columns(source).len())
        && values
            .iter()
            .all(|value| matches!(value, Scalar::Column(..)));
    Ok(Selection {
        admission,
        candidates: crate::operator_catalog::concepts::select_execution::service::candidates(
            &condition,
            shapes.len().into(),
        ),
        values,
        condition,
        multiplicity: if distinct {
            Multiplicity::Distinct
        } else {
            Multiplicity::All
        },
    })
}
/// Matcher-free recipes can be shared as read-only data by the entire compatible graph.
pub(crate) fn matcher(selection: &Selection) -> Option<&crate::compare::types::BoundComparison> {
    crate::compare::service::matcher(&selection.condition).or_else(|| {
        selection
            .values
            .iter()
            .find_map(crate::compare::service::matcher)
    })
}

/// Give only the retained worker step a private result cache for its literal matchers.
pub(crate) fn retain_answers(selection: &mut Selection) {
    crate::compare::service::retain(&mut selection.condition);
    selection
        .values
        .iter_mut()
        .for_each(crate::compare::service::retain);
}

/// Fork the regex engines and retain the owner's exact resolved columns and literal IDs.
pub(crate) fn fork(selection: &Selection) -> Selection {
    Selection {
        admission: selection.admission.clone(),
        candidates: selection.candidates,
        multiplicity: selection.multiplicity,
        condition: crate::compare::service::fork(&selection.condition),
        values: selection
            .values
            .iter()
            .map(crate::compare::service::fork)
            .collect(),
    }
}
/// A keyed select projects only source columns, so its requested output key
/// can constrain its originating input without changing any predicate.
pub(crate) fn mapped(
    select: &Selection,
    column: ColumnNumber,
) -> Option<super::types::ProjectedColumn> {
    if !select
        .values
        .iter()
        .all(|value| matches!(value, Scalar::Column(..)))
    {
        return None;
    }
    let Ok(index) = usize::try_from(u32::from(column)) else {
        return None;
    };
    crate::operator_catalog::concepts::select_execution::service::projected_column(
        select.values.get(index)?,
    )
}
/// Visit rows in source order; a two-source semijoin stops consuming partners after the first match.
pub(crate) fn run<S>(
    select: &Selection,
    args: &SelectArguments,
    inputs: &[S],
    resources: &mut impl Resources,
    compare: &impl ScalarCompare,
    writer: &mut (impl TableWrite + ryo_table::TableFill),
    seen: &mut crate::run::concepts::row_groups::schema::DistinctRows,
) -> Result<(), OperatorFault>
where
    S: TableRead,
{
    let columns = inputs
        .iter()
        .map(crate::operator_catalog::concepts::columns::service::all_columns)
        .collect::<Result<Vec<_>, _>>()?;
    if inputs.iter().any(|reader| usize::from(reader.rows()) == 0) {
        return Ok(());
    }
    let unique = match select.multiplicity {
        Multiplicity::Distinct => {
            let [source] = inputs else {
                return Err(OperatorFault::ShapeMismatch);
            };
            Some(
                select
                    .values
                    .iter()
                    .map(|expr| match expr {
                        Scalar::Column(_, column, _) => Ok(source.column(*column)),
                        Scalar::Value(..)
                        | Scalar::Compare(..)
                        | Scalar::And(..)
                        | Scalar::Or(..)
                        | Scalar::Not(_)
                        | Scalar::Member(..)
                        | Scalar::Test(..)
                        | Scalar::RejectedPattern(..) | Scalar::Call(..) => Err(OperatorFault::ShapeMismatch),
                    })
                    .collect::<Result<Vec<<S as ryo_table::TableColumns>::Cursor<'_>>, OperatorFault>>()?,
            )
        }
        Multiplicity::All => None,
    };
    crate::run::concepts::resources::service::clear(seen);
    let mut fields = select
        .values
        .iter()
        .map(|_| writer.take())
        .collect::<Vec<_>>();
    let visited = crate::operator_catalog::concepts::select_execution::service::visit(
        select.candidates,
        &args.probe,
        inputs,
        |current| {
            if compare.selected(&select.condition, &columns, current, resources)?
                != PredicateOutcome::Holds
            {
                return Ok(ryo_table::RowHit::Miss);
            }
            if let Some(keys) = &unique {
                let [one] = current else {
                    return Err(OperatorFault::ShapeMismatch);
                };
                if crate::run::concepts::resources::service::first(seen, keys, *one)
                    == crate::run::concepts::row_groups::schema::Occurrence::Repeated
                {
                    return Ok(ryo_table::RowHit::Hit);
                }
            }
            if fields.is_empty() {
                writer.row(&[]);
            } else {
                for (field, expr) in fields.iter_mut().zip(&select.values) {
                    field.push(compare.projected(expr, &columns, current, resources)?);
                }
            }
            Ok(ryo_table::RowHit::Hit)
        },
    );
    for mut field in fields {
        if visited.is_err() {
            field.clear();
        }
        ryo_table::TableFill::column(writer, field);
    }
    visited
}

item!(Select, SelectArguments, bind_recipe);

/// Resolve this operation's immutable fields while its input schemas and query dictionary are available.
fn bind_recipe<C>(
    arguments: &SelectArguments,
    inputs: &[&Shape],
    compare: &C,
    symbols: &mut impl Intern,
) -> Result<crate::kernels::concepts::recipe::types::BoundOperation, OperatorFault>
where
    C: ScalarCompare,
{
    Ok(
        crate::kernels::concepts::recipe::types::BoundOperation::Select(prepare(
            arguments, inputs, compare, symbols,
        )?),
    )
}
