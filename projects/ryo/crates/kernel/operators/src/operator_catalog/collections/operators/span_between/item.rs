//! Catalog and execution behavior for the span-between operator.
use crate::file_resources::interface::FileResourcesServicePort as _;
use crate::kernels::concepts::span_between_kernel::interface::SpanBetweenKernelServicePort;
use crate::kernels::concepts::unary::interface::{UnaryIo, UnaryServicePort};
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::columns::schema::{DeclaredFieldIndex, ExtendedFields};
use crate::operator_catalog::concepts::columns::schema::{InputShapes, RowNumbers};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;
use crate::operator_catalog::concepts::span_interval::interface::SpanIntervalServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::SpanBetweenArguments;
use instrumentation::Instruments as _;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{ByteSpan, CellKind, Count, ShapeColumn};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::table_write::interface::TableWriteServicePort;

/// The input steps read by this call, in written order.
fn inputs(arguments: &SpanBetweenArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &SpanBetweenArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(Shape::from(ExtendedFields(
        <&Shape>::try_from(InputShapes(shapes))?,
        [ShapeColumn {
            name: arguments.output.clone(),
            kind: CellKind::Span,
        }],
    )))
}

impl<'scan, Session> SpanBetweenKernelServicePort for Session
where
    Session: UnaryServicePort<'scan>,
    Session::Writer: TableWriteServicePort,
{
    type Arguments = SpanBetweenArguments;
    /// Append the interval between the two spans in the caller’s written order.
    fn span_between(
        &mut self,
        arguments: &SpanBetweenArguments,
        shape: &Shape,
    ) -> Result<(), OperatorFault> {
        let owner = self.worker();

        let source_len: Count = <&[u8]>::from(self.active_io().resources.source())
            .len()
            .into();

        owner.operation_observer().measure(
            concat!(module_path!(), stringify!(::run)).into(),
            || {
                self.append_interval(
                    [
                        ColumnNumber::try_from(DeclaredFieldIndex(shape, &arguments.start))?,
                        ColumnNumber::try_from(DeclaredFieldIndex(shape, &arguments.end))?,
                    ],
                    source_len,
                )
            },
        )
    }
}

impl<'scan, Session> SpanIntervalServicePort<'scan> for Session
where
    Session: UnaryServicePort<'scan>,
    Session::Writer: TableWriteServicePort,
{
    fn append_interval(
        &mut self,
        operands: [ColumnNumber; 2],
        source_len: Count,
    ) -> Result<(), OperatorFault> {
        let UnaryIo {
            source: input,
            writer,
            ..
        } = self.active_io();
        input.require_spans(operands)?;
        let [start, end] = operands.map(|column| input.column(column));
        let absent = (u64::from(u32::from(ByteSpan::NO_SPAN.start)) << u32::BITS)
            | u64::from(u32::from(ByteSpan::NO_SPAN.end));
        let low = u64::from(u32::MAX);
        let mut spans = Vec::with_capacity(usize::from(input.rows()));
        for row in RowNumbers::try_from(input.rows())? {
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
}
item!(SpanBetweenItem, SpanBetween, SpanBetweenArguments);
