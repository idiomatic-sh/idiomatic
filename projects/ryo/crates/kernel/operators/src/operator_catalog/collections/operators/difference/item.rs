//! Arguments of the difference operator.
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::concepts::columns::interface::FilteredRows;
use crate::operator_catalog::concepts::observation::interface::OperationInstruments;
use crate::operator_catalog::concepts::read_columns::interface::ReadColumns as _;
use crate::operator_catalog::concepts::row_numbers::interface::RowNumbers as _;
use crate::operator_catalog::concepts::shape_columns::interface::ShapeColumns as _;
use crate::operator_catalog::concepts::step_lookup::interface::StepLookup as _;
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
fn inputs(arguments: &SetArguments) -> StepInputs {
    StepInputs(arguments.written_inputs.0.clone())
}

use crate::operator_catalog::errors::OperatorFault;
use ryo_table::Shape;
/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &SetArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(arguments
        .written_inputs
        .by_step(shapes, arguments.left)?
        .clone())
}

/// Keep complete rows belonging to the indicated set, once each in left-input order.
pub(in crate::operator_catalog::collections::operators) fn members(
    owner: &impl FilteredRows,
    left: &impl ryo_table::TableColumns,
    right: &impl ryo_table::TableColumns,
    order: &[ryo_table::ColumnNumber],
    expected: ryo_table::RowHit,
    writer: &mut impl crate::operator_catalog::concepts::columns::interface::RowWrite,
) -> Result<(), OperatorFault> {
    use crate::run::concepts::resources::service::{first, membership};
    use crate::run::concepts::row_groups::schema::{DistinctRows, Occurrence};
    let right_columns = right.cursors(order);
    let left_columns = left.all_columns()?;
    let mut members = DistinctRows::default();
    for row in right.rows().row_numbers()? {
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
    let left = arguments.written_inputs.by_step(inputs, arguments.left)?;
    let right = arguments.written_inputs.by_step(inputs, arguments.right)?;
    let left_fields = columns(left);
    let right_fields = columns(right);
    let order = left_fields
        .iter()
        .map(|field| right.ordinal(&field.name))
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

impl<Owner: OperationInstruments + FilteredRows> super::super::interface::DifferenceKernel
    for Owner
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

use crate::operator_catalog::concepts::write_projection::interface::WriteProjection as _;
impl<C, I, Ops, Fns> FilteredRows for crate::kernels::service::KernelsService<C, I, Ops, Fns>
where
    Self: OperationInstruments,
{
    fn copy_matching(
        &self,
        source: &impl ryo_table::StoredRead,
        columns: &[impl ryo_table::ColumnRead],
        writer: &mut impl crate::operator_catalog::concepts::columns::interface::RowWrite,
        mut keep: impl FnMut(ryo_table::RowNumber) -> ryo_table::RowHit,
    ) -> Result<(), OperatorFault> {
        use instrumentation::Instruments as _;
        self.operation_observer().measure_result(
            "ryo_operators::operator_catalog::concepts::columns::service::copy_matching".into(),
            || {
                for row in source.rows().row_numbers()? {
                    if keep(row) == ryo_table::RowHit::Hit {
                        writer.selected(source, columns, row);
                    }
                }
                Ok(())
            },
        )
    }
}
