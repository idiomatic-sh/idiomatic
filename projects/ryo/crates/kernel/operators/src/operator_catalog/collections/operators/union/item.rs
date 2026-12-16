//! Catalog and execution behavior for the union operator.
use super::types::{UnionColumns, UnionSource};
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::kernels::concepts::union_kernel::interface::UnionKernelServicePort;
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::column_access::factory as column_access;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::columns::schema::DeclaredFieldIndex;
use crate::operator_catalog::concepts::columns::schema::RowNumbers;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::UnionArguments;
use crate::steps::types::SourceOrdinal;
use instrumentation::Instruments as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::RowNumber;
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// The input steps read by this call, in written order.
fn inputs(arguments: &UnionArguments) -> StepInputs {
    let mut all = Vec::with_capacity(2 + arguments.extra.len());
    all.push(arguments.left);
    all.push(arguments.right);
    all.extend_from_slice(&arguments.extra);
    StepInputs(all)
}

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
    source: &impl TableColumnsServicePort,
    columns: Option<&[ColumnNumber]>,
    numbers: &mut Vec<RowNumber>,
) -> Result<(), OperatorFault>
where
    S: WorkerTablesServicePort,
{
    let Some(order) = columns else {
        RowWriteServicePort::append(writer, column_access::new(source).batches(), source.rows());
        return Ok(());
    };
    let aligned = order
        .iter()
        .copied()
        .enumerate()
        .all(|(index, column)| usize::try_from(u32::from(column)) == Ok(index))
        && usize::from(source.width()) == order.len();
    if aligned {
        RowWriteServicePort::append(writer, column_access::new(source).batches(), source.rows());
    } else {
        let rows = RowNumbers::try_from(source.rows())?;
        numbers.clear();
        numbers.extend(rows);
        RowWriteServicePort::gather(
            writer,
            column_access::new(source).gathered(numbers, order),
            numbers.len().into(),
        );
    }
    Ok(())
}

item!(UnionItem, Union, UnionArguments, bind_recipe);

/// Resolve this operation's immutable fields while its input schemas and query dictionary are available.
fn bind_recipe(
    _arguments: &UnionArguments,
    inputs: &[&Shape],
) -> Result<BoundOperation, OperatorFault> {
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
            mappings.push(ColumnNumber::try_from(DeclaredFieldIndex(
                other, &col.name,
            ))?);
        }
    }
    Ok(BoundOperation::Columns(mappings.into()))
}

impl<Owner: ObservationServicePort> UnionKernelServicePort for Owner {
    /// Append inputs in encounter order and deduplicate complete rows once.
    fn union<S>(
        &self,
        store: &mut S,
        prepared: &S::Prepared,
        sources: &[UnionSource<S::Reader<'_>>],
        layout: UnionColumns<'_>,
        numbers: &mut Vec<RowNumber>,
    ) -> Result<S::Table, OperatorFault>
    where
        S: WorkerTablesServicePort,
    {
        let (point, width_usize, column_mappings) = match layout {
            UnionColumns::Restricted(columns) => (
                concat!(module_path!(), stringify!(::union)),
                columns.len(),
                columns,
            ),
            UnionColumns::Authored { width, columns } => (
                concat!(module_path!(), stringify!(::union_many)),
                usize::from(width),
                columns,
            ),
        };
        self.operation_observer().measure(point.into(), || {
            if let UnionColumns::Restricted(_) = layout {
                match sources {
                    [] | [_] => return Err(OperatorFault::MissingInput),
                    [left, right]
                        if usize::from(left.input) == 0 && usize::from(right.input) == 1 => {}
                    _ => return Err(OperatorFault::ShapeMismatch),
                }
            }
            // Empty source tables can be absent. Use authored ordinals rather
            // than indices into the surviving readers for both passes.
            let mapping_for = |ordinal: SourceOrdinal| {
                let Some(offset) = usize::from(ordinal).checked_sub(1) else {
                    return Ok(None);
                };
                let start = offset
                    .checked_mul(width_usize)
                    .ok_or(OperatorFault::ShapeMismatch)?;
                let end = start
                    .checked_add(width_usize)
                    .ok_or(OperatorFault::ShapeMismatch)?;
                column_mappings
                    .get(start..end)
                    .map(Some)
                    .ok_or(OperatorFault::ShapeMismatch)
            };
            // Validate all projections before opening a writer or changing row scratch.
            let mut total = 0_usize;
            for source in sources {
                let available = usize::from(source.reader.width());
                let valid = match mapping_for(source.input)? {
                    None => available == width_usize,
                    Some(order) => order.iter().all(|&column| {
                        usize::try_from(u32::from(column)).is_ok_and(|index| index < available)
                    }),
                };
                if !valid {
                    return Err(OperatorFault::ShapeMismatch);
                }
                total = total
                    .checked_add(usize::from(source.reader.rows()))
                    .ok_or(OperatorFault::ShapeMismatch)?;
            }
            let mut writer = store.write(prepared, total.into());
            for source in sources {
                append_aligned::<S>(
                    &mut writer,
                    &source.reader,
                    mapping_for(source.input)?,
                    numbers,
                )?;
            }
            Ok(store.distinct(writer.finish()))
        })
    }
}
