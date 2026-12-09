//! Arguments of the antijoin operator.
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::prepare::concepts::steps::types::StepNumber;

/// `antijoin`: the rows of the left input whose key no row of the right input has.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AntijoinArguments {
    /// The rows kept.
    pub left: StepNumber,
    /// The rows that remove them.
    pub right: StepNumber,
    /// The left key's columns.
    pub left_on: Vec<ryo_table::ColumnName>,
    /// The right key's columns, in the same order.
    pub right_on: Vec<ryo_table::ColumnName>,
}

/// The input steps read by this call, in written order.
pub(crate) fn inputs(arguments: &AntijoinArguments) -> StepInputs {
    StepInputs(vec![arguments.left, arguments.right])
}

use crate::operator_catalog::concepts::columns::service::first;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::Shape;
/// Derive this operator’s output columns without reading any rows.
pub(crate) fn shape(_: &AntijoinArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(first(shapes)?.clone())
}

/// Exclude a left row when the right-hand store finds its complete key.
pub(crate) fn run(
    arguments: &AntijoinArguments,
    left: &impl ryo_table::TableColumns,
    right: &impl ryo_table::TableRead,
    left_shape: &Shape,
    right_shape: &Shape,
    writer: &mut impl ryo_table::TableWrite,
) -> Result<(), OperatorFault> {
    use crate::operator_catalog::concepts::columns::service::{
        all_columns, cursors, ordinals, row_numbers,
    };
    use ryo_table::{ColumnRead as _, RowHit};
    if arguments.left_on.len() != arguments.right_on.len() {
        return Err(OperatorFault::ShapeMismatch);
    }
    let lhs = cursors(left, &ordinals(left_shape, &arguments.left_on)?);
    let rhs = ordinals(right_shape, &arguments.right_on)?;
    let right_tail = cursors(right, rhs.get(1..).unwrap_or_default());
    let output_columns = all_columns(left)?;
    for number in row_numbers(left.rows())? {
        let hit = match (lhs.split_first(), rhs.first()) {
            (Some((first, other)), Some(column)) => {
                right.find(*column, first.at(number), |at| {
                    if other
                        .iter()
                        .zip(&right_tail)
                        .all(|(left_column, right_column)| {
                            left_column.at(number) == right_column.at(at)
                        })
                    {
                        RowHit::Hit
                    } else {
                        RowHit::Miss
                    }
                }) == RowHit::Hit
            }
            _ => usize::from(right.rows()) != 0,
        };
        if !hit {
            crate::operator_catalog::concepts::columns::service::selected(
                writer,
                left,
                &output_columns,
                number,
            );
        }
    }
    Ok(())
}

item!(Antijoin, AntijoinArguments);
