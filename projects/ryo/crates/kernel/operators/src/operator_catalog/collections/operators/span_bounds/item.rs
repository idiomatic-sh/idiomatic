//! Catalog and execution behavior for the span-bounds operator.
use crate::operands::types::StepInputs;

use crate::operator_catalog::types::SpanBoundsArguments;

/// The input steps read by this call, in written order.
fn inputs(arguments: &SpanBoundsArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

use crate::operator_catalog::concepts::columns::service::{append, field, first};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::{schema::Shape, types::CellKind};
/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &SpanBoundsArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(append(
        first(shapes)?,
        [
            field(&arguments.start_output, CellKind::Number),
            field(&arguments.end_output, CellKind::Number),
        ],
    ))
}

impl<Owner: crate::operator_catalog::concepts::observation::interface::ObservationServicePort>
    super::super::interface::SpanBoundsKernelServicePort for Owner
{
    type Arguments = SpanBoundsArguments;
    /// Append both endpoints; splitting a stored span does not need the original file.
    fn span_bounds(
        &self,
        arguments: &SpanBoundsArguments,
        input: &impl ryo_table::table_columns::interface::TableColumnsServicePort,
        shape: &Shape,
        writer: &mut impl ryo_table::table_write::interface::TableWriteServicePort,
    ) -> Result<(), OperatorFault> {
        use instrumentation::Instruments as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                write(
                    input,
                    crate::operator_catalog::concepts::columns::service::ordinal(
                        shape,
                        &arguments.span,
                    )?,
                    writer,
                )
            })
    }
}

/// Append the checked start and end offsets of each input span.
pub(super) fn write(
    input: &impl ryo_table::table_columns::interface::TableColumnsServicePort,
    column: ryo_table::table::schema::ColumnNumber,
    writer: &mut impl ryo_table::table_write::interface::TableWriteServicePort,
) -> Result<(), OperatorFault> {
    use crate::operator_catalog::concepts::columns::service::{require_spans, row_numbers};
    use ryo_table::column_read::interface::ColumnReadServicePort as _;
    require_spans(input, [column])?;
    let span = input.column(column);
    let width = usize::from(input.rows());
    let mut starts = Vec::with_capacity(width);
    let mut ends = Vec::with_capacity(width);
    for row in row_numbers(input.rows())? {
        let word = u64::from(span.at(row));
        let start = word >> u32::BITS;
        let end = word & u64::from(u32::MAX);
        if start > end {
            return Err(OperatorFault::InvalidSpanBounds);
        }
        starts.push(start.into());
        ends.push(end.into());
    }
    writer.column(starts);
    writer.column(ends);
    Ok(())
}

item!(SpanBoundsItem, SpanBounds, SpanBoundsArguments);
