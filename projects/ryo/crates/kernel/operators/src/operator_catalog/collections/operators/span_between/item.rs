//! Catalog and execution behavior for the span-between operator.
use crate::kernels::concepts::unary::interface::UnaryIo;
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;

use crate::operator_catalog::types::SpanBetweenArguments;

/// The input steps read by this call, in written order.
fn inputs(arguments: &SpanBetweenArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

use crate::operator_catalog::concepts::columns::service::{append, field, first};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::{schema::Shape, types::CellKind};
/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &SpanBetweenArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(append(
        first(shapes)?,
        [field(&arguments.output, CellKind::Span)],
    ))
}

impl<'scan, Session>
    crate::kernels::concepts::span_between_kernel::interface::SpanBetweenKernelServicePort
    for Session
where
    Session: crate::kernels::concepts::unary::interface::UnaryServicePort<'scan>,
    Session::Writer: ryo_table::table_write::interface::TableWriteServicePort,
{
    type Arguments = SpanBetweenArguments;
    /// Append the interval between the two spans in the caller’s written order.
    fn span_between(
        &mut self,
        arguments: &SpanBetweenArguments,
        shape: &Shape,
    ) -> Result<(), OperatorFault> {
        use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;
        use crate::run::concepts::resources::interface::Resources as _;

        use instrumentation::Instruments as _;
        let owner = self.worker();
        let UnaryIo {
            source: input,
            resources,
            writer,
        } = self.active_io();
        let source_len: ryo_table::table::types::Count =
            <&[u8]>::from(resources.source()).len().into();

        owner.operation_observer().measure(
            concat!(module_path!(), stringify!(::run)).into(),
            || {
                use crate::operator_catalog::concepts::columns::service::ordinal;
                write(
                    input,
                    [
                        ordinal(shape, &arguments.start)?,
                        ordinal(shape, &arguments.end)?,
                    ],
                    source_len,
                    writer,
                )
            },
        )
    }
}

/// Append the composed spans after validating the operand columns and file offsets.
pub(super) fn write(
    input: &impl ryo_table::table_columns::interface::TableColumnsServicePort,
    operands: [ryo_table::table::schema::ColumnNumber; 2],
    source_len: ryo_table::table::types::Count,
    writer: &mut impl ryo_table::table_write::interface::TableWriteServicePort,
) -> Result<(), OperatorFault> {
    use crate::operator_catalog::concepts::columns::service::row_numbers;
    use ryo_table::column_read::interface::ColumnReadServicePort as _;
    input.require_spans(operands)?;
    let [start, end] = operands.map(|column| input.column(column));
    let absent = (u64::from(u32::from(ryo_table::table::types::ByteSpan::NO_SPAN.start))
        << u32::BITS)
        | u64::from(u32::from(ryo_table::table::types::ByteSpan::NO_SPAN.end));
    let low = u64::from(u32::MAX);
    let mut spans = Vec::with_capacity(usize::from(input.rows()));
    for row in row_numbers(input.rows())? {
        let left = u64::from(start.at(row));
        let right = u64::from(end.at(row));
        for word in [left, right] {
            let upper = word & low;
            if word != absent
                && (word >> u32::BITS > upper
                    || usize::try_from(upper)
                        .map_or(true, |offset| offset > usize::from(source_len)))
            {
                return Err(OperatorFault::InvalidSpan);
            }
        }
        let composed = if left == absent || right == absent {
            absent
        } else {
            if left >> u32::BITS > right & low {
                return Err(OperatorFault::InvalidSpan);
            }
            (left & !low) | (right & low)
        };
        spans.push(composed.into());
    }
    writer.column(spans);
    Ok(())
}

item!(SpanBetweenItem, SpanBetween, SpanBetweenArguments);
