//! Arguments of the span-bounds operator.
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::concepts::column_field::interface::ColumnField as _;
use crate::operator_catalog::concepts::input_shapes::interface::InputShapes as _;
use crate::operator_catalog::concepts::row_numbers::interface::RowNumbers as _;
use crate::operator_catalog::concepts::shape_columns::interface::ShapeColumns as _;
use crate::operator_catalog::concepts::span_operands::interface::SpanOperands as _;
use crate::prepare::concepts::steps::types::StepNumber;

/// `span-bounds`: every input row with the start and the end of one of its spans.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SpanBoundsArguments {
    /// The rows.
    pub from: StepNumber,
    /// The span column.
    pub span: ryo_table::ColumnName,
    /// The column its start is written to.
    pub start_output: ryo_table::ColumnName,
    /// The column its end is written to.
    pub end_output: ryo_table::ColumnName,
}

/// The input steps read by this call, in written order.
fn inputs(arguments: &SpanBoundsArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

use crate::operator_catalog::errors::OperatorFault;
use ryo_table::{CellKind, Shape};
/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &SpanBoundsArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(shapes.primary()?.append_fields([
        arguments.start_output.field(CellKind::Number),
        arguments.end_output.field(CellKind::Number),
    ]))
}

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::super::interface::SpanBoundsKernel for Owner
{
    type Arguments = SpanBoundsArguments;
    /// Append both endpoints; splitting a stored span does not need the original file.
    fn span_bounds(
        &self,
        arguments: &SpanBoundsArguments,
        input: &impl ryo_table::TableColumns,
        shape: &Shape,
        writer: &mut impl ryo_table::TableWrite,
    ) -> Result<(), OperatorFault> {
        use instrumentation::Instruments as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                write(input, shape.ordinal(&arguments.span)?, writer)
            })
    }
}

/// Append the checked start and end offsets of each input span.
pub(super) fn write(
    input: &impl ryo_table::TableColumns,
    column: ryo_table::ColumnNumber,
    writer: &mut impl ryo_table::TableWrite,
) -> Result<(), OperatorFault> {
    use ryo_table::ColumnRead as _;
    input.require_spans([column])?;
    let span = input.column(column);
    let width = usize::from(input.rows());
    let mut starts = Vec::with_capacity(width);
    let mut ends = Vec::with_capacity(width);
    for row in input.rows().row_numbers()? {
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

item!(SpanBounds, SpanBoundsArguments);
