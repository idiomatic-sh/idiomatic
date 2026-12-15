//! Catalog and execution behavior for the union operator.
use super::types::UnionSource;
use crate::operands::types::StepInputs;
use crate::operator_catalog::collections::operators::interface::UnionKernelServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use instrumentation::Instruments as _;

use crate::operator_catalog::types::UnionArguments;

/// The input steps read by this call, in written order.
fn inputs(arguments: &UnionArguments) -> StepInputs {
    let mut all = Vec::with_capacity(2 + arguments.extra.len());
    all.push(arguments.left);
    all.push(arguments.right);
    all.extend_from_slice(&arguments.extra);
    StepInputs(all)
}

use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::Shape;
/// Derive this operator’s output columns without reading any rows.
fn shape(_: &UnionArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    if shapes.len() < 2 {
        return Err(OperatorFault::MissingInput);
    }
    let Some(&left) = shapes.first() else {
        return Err(OperatorFault::MissingInput);
    };
    Ok(left.clone())
}

/// Append one aligned or column-reordered reader into `writer`.
fn append_aligned<S>(
    writer: &mut S::Writer,
    source: &impl ryo_table::table_columns::interface::TableColumnsServicePort,
    columns: Option<&[ryo_table::table::schema::ColumnNumber]>,
    numbers: &mut Vec<ryo_table::table::types::RowNumber>,
) -> Result<(), OperatorFault>
where
    S: ryo_table::worker_tables::interface::WorkerTablesServicePort,
{
    let Some(order) = columns else {
        crate::operator_catalog::concepts::columns::interface::RowWriteServicePort::append(
            writer, source,
        );
        return Ok(());
    };
    let aligned = order
        .iter()
        .copied()
        .enumerate()
        .all(|(index, column)| usize::try_from(u32::from(column)) == Ok(index))
        && usize::from(source.width()) == order.len();
    if aligned {
        crate::operator_catalog::concepts::columns::interface::RowWriteServicePort::append(
            writer, source,
        );
    } else {
        let rows = crate::operator_catalog::concepts::columns::service::row_numbers(source.rows())?;
        numbers.clear();
        numbers.extend(rows);
        crate::operator_catalog::concepts::columns::interface::RowWriteServicePort::gather(
            writer, source, numbers, order,
        );
    }
    Ok(())
}

item!(UnionItem, Union, UnionArguments, bind_recipe);

/// Resolve this operation's immutable fields while its input schemas and query dictionary are available.
fn bind_recipe(
    _arguments: &UnionArguments,
    inputs: &[&Shape],
) -> Result<crate::kernels::concepts::recipe::types::BoundOperation, OperatorFault> {
    let Some((&left, rest)) = inputs.split_first() else {
        return Err(OperatorFault::MissingInput);
    };
    if rest.is_empty() {
        return Err(OperatorFault::MissingInput);
    }
    let left_cols = left.as_ref();
    let mut mappings = Vec::with_capacity(rest.len().saturating_mul(left_cols.len()));
    for &other in rest {
        for col in left_cols {
            mappings.push(
                crate::operator_catalog::concepts::columns::service::ordinal(other, &col.name)?,
            );
        }
    }
    Ok(crate::kernels::concepts::recipe::types::BoundOperation::Columns(mappings.into()))
}

impl<Owner: ObservationServicePort> UnionKernelServicePort for Owner {
    /// Append both inputs in encounter order and deduplicate complete rows in the store.
    fn union<S>(
        &self,
        store: &mut S,
        prepared: &S::Prepared,
        lhs: &impl ryo_table::table_columns::interface::TableColumnsServicePort,
        rhs: &impl ryo_table::table_columns::interface::TableColumnsServicePort,
        right_columns: &[ryo_table::table::schema::ColumnNumber],
        numbers: &mut Vec<ryo_table::table::types::RowNumber>,
    ) -> Result<S::Table, OperatorFault>
    where
        S: ryo_table::worker_tables::interface::WorkerTablesServicePort,
    {
        self.operation_observer().measure(
            concat!(module_path!(), stringify!(::union)).into(),
            || {
                use ryo_table::table_write::interface::TableWriteServicePort as _;
                let total = usize::from(lhs.rows())
                    .checked_add(usize::from(rhs.rows()))
                    .ok_or(OperatorFault::ShapeMismatch)?;
                let mut writer = store.write(prepared, total.into());
                append_aligned::<S>(&mut writer, lhs, None, numbers)?;
                append_aligned::<S>(&mut writer, rhs, Some(right_columns), numbers)?;
                Ok(store.distinct(writer.finish()))
            },
        )
    }
    /// Append all non-empty union inputs in encounter order and deduplicate complete rows once.
    fn append_union<S>(
        &self,
        store: &mut S,
        prepared: &S::Prepared,
        width: ryo_table::table::types::Count,
        sources: &[UnionSource<&S::Reader<'_>>],
        column_mappings: &[ryo_table::table::schema::ColumnNumber],
        numbers: &mut Vec<ryo_table::table::types::RowNumber>,
    ) -> Result<S::Table, OperatorFault>
    where
        S: ryo_table::worker_tables::interface::WorkerTablesServicePort,
    {
        self.operation_observer().measure(
            concat!(module_path!(), stringify!(::union_many)).into(),
            || {
                use ryo_table::{
                    stored_read::interface::StoredReadServicePort as _,
                    table_write::interface::TableWriteServicePort as _,
                };
                let width_usize = usize::from(width);
                let mut total = 0_usize;
                for source in sources {
                    total = total
                        .checked_add(usize::from(source.reader.rows()))
                        .ok_or(OperatorFault::ShapeMismatch)?;
                }
                let mut writer = store.write(prepared, total.into());
                for source in sources {
                    let input_idx = usize::from(source.input);
                    let cols = if input_idx == 0 {
                        None
                    } else {
                        let start = input_idx
                            .checked_sub(1)
                            .and_then(|offset| offset.checked_mul(width_usize))
                            .ok_or(OperatorFault::ShapeMismatch)?;
                        let end = start
                            .checked_add(width_usize)
                            .ok_or(OperatorFault::ShapeMismatch)?;
                        let slice = column_mappings
                            .get(start..end)
                            .ok_or(OperatorFault::ShapeMismatch)?;
                        Some(slice)
                    };
                    append_aligned::<S>(&mut writer, source.reader, cols, numbers)?;
                }
                Ok(store.distinct(writer.finish()))
            },
        )
    }
}
