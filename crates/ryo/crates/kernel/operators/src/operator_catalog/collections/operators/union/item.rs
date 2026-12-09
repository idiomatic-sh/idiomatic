//! Arguments of the union operator.
use crate::compare::concepts::binding::interface::ScalarCompare;
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::prepare::concepts::steps::types::StepNumber;

/// `union`: the rows of both inputs, each once.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Copy)]
pub struct UnionArguments {
    /// The first input.
    pub left: StepNumber,
    /// The second input.
    pub right: StepNumber,
}

/// The input steps read by this call, in written order.
pub(crate) fn inputs(arguments: &UnionArguments) -> StepInputs {
    StepInputs(vec![arguments.left, arguments.right])
}

use crate::operator_catalog::errors::OperatorFault;
use ryo_table::Shape;
/// Derive this operator’s output columns without reading any rows.
pub(crate) fn shape(_: &UnionArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    let [left, _right] = shapes else {
        return Err(OperatorFault::MissingInput);
    };
    Ok((*left).clone())
}

/// Append both inputs in encounter order and deduplicate complete rows in the store.
pub(crate) fn union<S>(
    store: &mut S,
    prepared: &S::Prepared,
    lhs: &impl ryo_table::TableColumns,
    rhs: &impl ryo_table::TableColumns,
    right_columns: &[ryo_table::ColumnNumber],
    numbers: &mut Vec<ryo_table::RowNumber>,
) -> Result<S::Table, OperatorFault>
where
    S: ryo_table::Tables,
{
    use ryo_table::TableWrite as _;
    let total = usize::from(lhs.rows())
        .checked_add(usize::from(rhs.rows()))
        .ok_or(OperatorFault::ShapeMismatch)?;
    let aligned = right_columns
        .iter()
        .copied()
        .enumerate()
        .all(|(index, column)| usize::try_from(u32::from(column)) == Ok(index))
        && usize::from(rhs.width()) == right_columns.len();
    if !aligned {
        let rows = crate::operator_catalog::concepts::columns::service::row_numbers(rhs.rows())?;
        numbers.clear();
        numbers.extend(rows);
    }
    let mut writer = store.write(prepared, total.into());
    writer.append(lhs);
    if aligned {
        writer.append(rhs);
    } else {
        writer.gather(rhs, numbers, right_columns);
    }
    Ok(store.distinct(writer.finish()))
}

item!(Union, UnionArguments, bind_recipe);

/// Resolve this operation's immutable fields while its input schemas and query dictionary are available.
fn bind_recipe<C>(
    _arguments: &UnionArguments,
    inputs: &[&Shape],
    _compare: &C,
    _symbols: &mut impl ryo_symbols::Intern,
) -> Result<crate::kernels::concepts::recipe::types::BoundOperation, OperatorFault>
where
    C: ScalarCompare,
{
    Ok({
        let [left, right] = inputs else {
            return Err(OperatorFault::MissingInput);
        };
        crate::kernels::concepts::recipe::types::BoundOperation::Columns(
            ryo_table::table::service::columns(left)
                .iter()
                .map(|col| {
                    crate::operator_catalog::concepts::columns::service::ordinal(right, &col.name)
                })
                .collect::<Result<_, _>>()?,
        )
    })
}
