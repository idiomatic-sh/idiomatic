//! Arguments of the span-between operator.
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::prepare::concepts::steps::types::StepNumber;

/// `span-between`: every input row with the span from the start of one span to the end of another.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SpanBetweenArguments {
    /// The rows.
    pub from: StepNumber,
    /// The span whose start begins it.
    pub start: ryo_table::ColumnName,
    /// The span whose end ends it.
    pub end: ryo_table::ColumnName,
    /// The column it is written to.
    pub output: ryo_table::ColumnName,
}

/// The input steps read by this call, in written order.
pub(crate) fn inputs(arguments: &SpanBetweenArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

use crate::operator_catalog::concepts::columns::service::{append, field, first};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::{CellKind, Shape};
/// Derive this operator’s output columns without reading any rows.
pub(crate) fn shape(
    arguments: &SpanBetweenArguments,
    shapes: &[&Shape],
) -> Result<Shape, OperatorFault> {
    Ok(append(
        first(shapes)?,
        [field(&arguments.output, CellKind::Span)],
    ))
}

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::super::interface::SpanBetweenKernel for Owner
{
    type Arguments = SpanBetweenArguments;
    /// Append the interval between the two spans in the caller’s written order.
    fn span_between(
        &self,
        arguments: &SpanBetweenArguments,
        input: &impl ryo_table::TableColumns,
        shape: &Shape,
        source_len: ryo_table::Count,
        writer: &mut impl ryo_table::TableWrite,
    ) -> Result<(), OperatorFault> {
        use instrumentation::Instruments as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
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
            })
    }
}

/// Append the composed spans after validating the operand columns and file offsets.
pub(super) fn write(
    input: &impl ryo_table::TableColumns,
    operands: [ryo_table::ColumnNumber; 2],
    source_len: ryo_table::Count,
    writer: &mut impl ryo_table::TableWrite,
) -> Result<(), OperatorFault> {
    use crate::operator_catalog::concepts::columns::service::{require_spans, row_numbers};
    use ryo_table::ColumnRead as _;
    require_spans(input, operands)?;
    let [start, end] = operands.map(|column| input.column(column));
    let absent = (u64::from(u32::from(ryo_table::NO_SPAN.start)) << u32::BITS)
        | u64::from(u32::from(ryo_table::NO_SPAN.end));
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

item!(SpanBetween, SpanBetweenArguments);
