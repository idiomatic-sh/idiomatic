//! Arguments of the difference operator.
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::prepare::concepts::steps::types::StepNumber;

/// Inputs and operand ordering for set difference or intersection.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SetArguments {
    /// Step furnishing the left operand.
    pub left: StepNumber,
    /// Step furnishing the right operand.
    pub right: StepNumber,
    /// Steps in the order written by the caller.
    pub written_inputs: StepInputs,
}

/// The input steps read by this call, in written order.
pub(crate) fn inputs(arguments: &SetArguments) -> StepInputs {
    StepInputs(arguments.written_inputs.0.clone())
}

use crate::operator_catalog::concepts::columns::service::by_step;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::Shape;
/// Derive this operator’s output columns without reading any rows.
pub(crate) fn shape(arguments: &SetArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(by_step(&arguments.written_inputs, shapes, arguments.left)?.clone())
}

/// Keep complete rows belonging to the indicated set, once each in left-input order.
pub(in crate::operator_catalog::collections::operators) fn members(
    owner: &impl crate::operator_catalog::concepts::columns::interface::FilteredRows,
    left: &impl ryo_table::TableColumns,
    right: &impl ryo_table::TableColumns,
    order: &[ryo_table::ColumnNumber],
    expected: ryo_table::RowHit,
    writer: &mut impl crate::operator_catalog::concepts::columns::interface::RowWrite,
) -> Result<(), OperatorFault> {
    use crate::operator_catalog::concepts::columns::service::{all_columns, cursors, row_numbers};
    use crate::run::concepts::resources::service::{first, membership};
    use crate::run::concepts::row_groups::schema::{DistinctRows, Occurrence};
    let right_columns = cursors(right, order);
    let left_columns = all_columns(left)?;
    let mut members = DistinctRows::default();
    for row in row_numbers(right.rows())? {
        let _new_member = first(&mut members, &right_columns, row);
    }
    let mut emitted = DistinctRows::default();
    owner.copy_matching(left, &left_columns, writer, |row| {
        if membership(&members, &right_columns, &left_columns, row) == expected
            && first(&mut emitted, &left_columns, row) == Occurrence::First
        {
            ryo_table::RowHit::Hit
        } else {
            ryo_table::RowHit::Miss
        }
    })
}

item!(Difference, SetArguments, bind_recipe);
/// Bind the name and kind mapping before the worker reads either population.
pub(in crate::operator_catalog::collections::operators) fn bind_recipe(
    arguments: &SetArguments,
    inputs: &[&Shape],
    _symbols: &mut impl ryo_symbols::Intern,
) -> Result<crate::kernels::concepts::recipe::types::BoundOperation, OperatorFault> {
    use ryo_table::table::service::columns;
    let left = by_step(&arguments.written_inputs, inputs, arguments.left)?;
    let right = by_step(&arguments.written_inputs, inputs, arguments.right)?;
    let left_fields = columns(left);
    let right_fields = columns(right);
    let order = left_fields
        .iter()
        .map(|field| {
            crate::operator_catalog::concepts::columns::service::ordinal(right, &field.name)
        })
        .collect::<Result<Vec<_>, _>>()?;
    if order.len() != right_fields.len()
        || left_fields.iter().zip(&order).any(|(field, &index)| {
            let Ok(offset) = usize::try_from(u32::from(index)) else {
                return true;
            };
            right_fields
                .get(offset)
                .is_none_or(|right_field| right_field.kind != field.kind)
        })
    {
        return Err(OperatorFault::ShapeMismatch);
    }
    Ok(crate::kernels::concepts::recipe::types::BoundOperation::Columns(order.into()))
}

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::super::interface::DifferenceKernel for Owner
{
    /// Keep distinct left rows missing from the right input.
    fn difference(
        &self,
        left: &impl ryo_table::TableColumns,
        right: &impl ryo_table::TableColumns,
        order: &[ryo_table::ColumnNumber],
        writer: &mut impl crate::operator_catalog::concepts::columns::interface::RowWrite,
    ) -> Result<(), OperatorFault> {
        use instrumentation::Instruments as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                members(self, left, right, order, ryo_table::RowHit::Miss, writer)
            })
    }
}
