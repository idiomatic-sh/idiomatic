//! Catalog and execution behavior for the span-bounds operator.
use crate::kernels::concepts::span_bounds_kernel::interface::SpanBoundsKernelServicePort;
use crate::kernels::concepts::unary::interface::{UnaryIo, UnaryServicePort};
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;
use crate::operator_catalog::concepts::paired_columns::schema::{
    DeclaredFieldIndex, ExtendedFields,
};
use crate::operator_catalog::concepts::paired_columns::schema::{InputShapes, RowNumbers};
use crate::operator_catalog::concepts::span_endpoints::interface::SpanEndpointsServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::SpanBoundsArguments;
use instrumentation::Instruments as _;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::table_write::interface::TableWriteServicePort;

/// The input steps read by this call, in written order.
fn inputs(arguments: &SpanBoundsArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &SpanBoundsArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(Shape::from(ExtendedFields(
        <&Shape>::try_from(InputShapes(shapes))?,
        [
            ShapeColumn {
                name: arguments.start_output.clone(),
                kind: CellKind::Number,
            },
            ShapeColumn {
                name: arguments.end_output.clone(),
                kind: CellKind::Number,
            },
        ],
    )))
}

impl<'scan, Session> SpanBoundsKernelServicePort for Session
where
    Session: UnaryServicePort<'scan>,
    Session::Writer: TableWriteServicePort,
{
    type Arguments = SpanBoundsArguments;
    /// Append both endpoints; splitting a stored span does not need the original file.
    fn span_bounds(
        &mut self,
        arguments: &SpanBoundsArguments,
        shape: &Shape,
    ) -> Result<(), OperatorFault> {
        let owner = self.worker();

        owner.operation_observer().measure(
            concat!(module_path!(), stringify!(::run)).into(),
            || {
                self.append_endpoints(ColumnNumber::from(DeclaredFieldIndex::try_from((
                    shape,
                    &arguments.span,
                ))?))
            },
        )
    }
}

impl<'scan, Session> SpanEndpointsServicePort<'scan> for Session
where
    Session: UnaryServicePort<'scan>,
    Session::Writer: TableWriteServicePort,
{
    fn append_endpoints(&mut self, column: ColumnNumber) -> Result<(), OperatorFault> {
        let UnaryIo {
            source: input,
            writer,
            ..
        } = self.active_io();
        input.require_spans([column])?;
        let span = input.column(column);
        let width = usize::from(input.rows());
        let mut starts = Vec::with_capacity(width);
        let mut ends = Vec::with_capacity(width);
        for row in RowNumbers::try_from(input.rows())? {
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
}
item!(SpanBoundsItem, SpanBounds, SpanBoundsArguments);
