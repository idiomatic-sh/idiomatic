//! Catalog and execution behavior for the span-between operator.
use crate::file_resources::interface::FileResourcesServicePort as _;
use crate::kernels::concepts::span_between_kernel::interface::SpanBetweenKernelServicePort;
use crate::kernels::concepts::unary::interface::{UnaryIo, UnaryServicePort};
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;
use crate::operator_catalog::concepts::paired_columns::schema::{
    DeclaredFieldIndex, ExtendedFields,
};
use crate::operator_catalog::concepts::paired_columns::schema::{InputShapes, RowNumbers};
use crate::operator_catalog::concepts::span_interval::interface::SpanIntervalServicePort;
use crate::operator_catalog::concepts::span_interval::schema::{CheckedSpan, SpanInterval};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::SpanBetweenArguments;
use instrumentation::Instruments as _;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, Count, ShapeColumn};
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

        owner.operation_observer().measure(
            concat!(module_path!(), stringify!(::run)).into(),
            || {
                self.append_interval([
                    ColumnNumber::from(DeclaredFieldIndex::try_from((shape, &arguments.start))?),
                    ColumnNumber::from(DeclaredFieldIndex::try_from((shape, &arguments.end))?),
                ])
            },
        )
    }
}

impl<'scan, Session> SpanIntervalServicePort<'scan> for Session
where
    Session: UnaryServicePort<'scan>,
    Session::Writer: TableWriteServicePort,
{
    fn append_interval(&mut self, operands: [ColumnNumber; 2]) -> Result<(), OperatorFault> {
        let UnaryIo {
            source: input,
            writer,
            resources,
        } = self.active_io();
        let source_len: Count = <&[u8]>::from(resources.source()).len().into();
        input.require_spans(operands)?;
        let [start, end] = operands.map(|column| input.column(column));
        let mut spans = Vec::with_capacity(usize::from(input.rows()));
        for row in RowNumbers::try_from(input.rows())? {
            let span = CheckedSpan::try_from(SpanInterval {
                left: start.at(row),
                right: end.at(row),
                source_len,
            })?;
            spans.push(span.into());
        }
        writer.column(spans);
        Ok(())
    }
}
item!(SpanBetweenItem, SpanBetween, SpanBetweenArguments);
