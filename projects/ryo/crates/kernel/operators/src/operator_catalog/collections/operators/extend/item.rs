//! Arguments of the extend operator.
use crate::compare::types::{PlanConstant, PlanNumber};
use crate::operator_catalog::concepts::arguments::types::ExtendedValue;
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::concepts::column_field::interface::ColumnField as _;
use crate::operator_catalog::concepts::input_shapes::interface::InputShapes as _;
use crate::operator_catalog::concepts::shape_columns::interface::ShapeColumns as _;
use crate::prepare::concepts::steps::types::StepNumber;

/// `extend`: every input row with constant columns added.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ExtendArguments {
    /// The rows extended.
    pub from: StepNumber,
    /// The columns added, in the order the query wrote them.
    pub values: Vec<ExtendedValue>,
}

/// The input steps read by this call, in written order.
fn inputs(arguments: &ExtendArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

use crate::operator_catalog::errors::OperatorFault;
use ryo_table::{CellKind, Shape};
/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &ExtendArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(shapes
        .primary()?
        .append_fields(arguments.values.iter().map(|value| {
            value.name.field(match &value.value {
                PlanConstant::Number(_) => CellKind::Number,
                PlanConstant::Text(text) if text.as_ref().parse::<bool>().is_ok() => CellKind::Flag,
                PlanConstant::Text(_)
                | PlanConstant::List(_)
                | PlanConstant::Map(_)
                | PlanConstant::Absent => CellKind::Symbol,
            })
        })))
}

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::super::interface::ExtendKernel for Owner
{
    type Arguments = ExtendArguments;
    /// Append authored constants to the existing row columns.
    fn extend(
        &self,
        arguments: &ExtendArguments,
        count: ryo_table::RowCount,
        symbols: &mut impl ryo_symbols::Intern,
        writer: &mut impl ryo_table::TableWrite,
    ) -> Result<(), OperatorFault> {
        use instrumentation::Instruments as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                for entry in &arguments.values {
                    let value = match &entry.value {
                        PlanConstant::Number(PlanNumber::Whole(n)) => i64::from(*n).cast_unsigned(),
                        PlanConstant::Text(text) => text.as_ref().parse::<bool>().map_or_else(
                            |_not_flag| {
                                u64::from(u32::from(
                                    symbols.intern(text.as_ref().as_bytes().into()),
                                ))
                            },
                            u64::from,
                        ),
                        PlanConstant::Number(_)
                        | PlanConstant::List(_)
                        | PlanConstant::Map(_)
                        | PlanConstant::Absent => {
                            return Err(OperatorFault::WrongBinding);
                        }
                    };
                    writer.column(vec![value.into(); usize::from(count)]);
                }
                Ok(())
            })
    }
}

item!(Extend, ExtendArguments);
