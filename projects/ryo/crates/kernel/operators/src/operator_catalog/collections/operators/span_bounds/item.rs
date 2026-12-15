//! Catalog and execution behavior for the span-bounds operator.
use crate::kernels::concepts::unary::interface::UnaryIo;
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;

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

impl<'scan, Session>
    crate::kernels::concepts::span_bounds_kernel::interface::SpanBoundsKernelServicePort for Session
where
    Session: crate::kernels::concepts::unary::interface::UnaryServicePort<'scan>,
    Session::Writer: ryo_table::table_write::interface::TableWriteServicePort,
{
    type Arguments = SpanBoundsArguments;
    /// Append both endpoints; splitting a stored span does not need the original file.
    fn span_bounds(
        &mut self,
        arguments: &SpanBoundsArguments,
        shape: &Shape,
    ) -> Result<(), OperatorFault> {
        use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;

        use instrumentation::Instruments as _;
        let owner = self.worker();
        let UnaryIo {
            source: input,
            writer,
            ..
        } = self.active_io();

        owner.operation_observer().measure(
            concat!(module_path!(), stringify!(::run)).into(),
            || {
                write(
                    input,
                    crate::operator_catalog::concepts::columns::service::ordinal(
                        shape,
                        &arguments.span,
                    )?,
                    writer,
                )
            },
        )
    }
}

/// Append the checked start and end offsets of each input span.
pub(super) fn write(
    input: &impl ryo_table::table_columns::interface::TableColumnsServicePort,
    column: ryo_table::table::schema::ColumnNumber,
    writer: &mut impl ryo_table::table_write::interface::TableWriteServicePort,
) -> Result<(), OperatorFault> {
    use crate::operator_catalog::concepts::columns::service::row_numbers;
    use ryo_table::column_read::interface::ColumnReadServicePort as _;
    input.require_spans([column])?;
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
