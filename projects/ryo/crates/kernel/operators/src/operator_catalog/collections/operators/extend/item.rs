//! Catalog and execution behavior for the extend operator.
use crate::compare::types::{PlanConstant, PlanNumber};
use crate::operands::types::StepInputs;

use crate::operator_catalog::types::ExtendArguments;

/// The input steps read by this call, in written order.
fn inputs(arguments: &ExtendArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

use crate::operator_catalog::concepts::columns::service::{append, field, first};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::{schema::Shape, types::CellKind};
/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &ExtendArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(append(
        first(shapes)?,
        arguments.values.iter().map(|value| {
            field(
                &value.name,
                match &value.value {
                    PlanConstant::Number(_) => CellKind::Number,
                    PlanConstant::Text(text) if text.as_ref().parse::<bool>().is_ok() => {
                        CellKind::Flag
                    }
                    PlanConstant::Text(_)
                    | PlanConstant::List(_)
                    | PlanConstant::Map(_)
                    | PlanConstant::Absent => CellKind::Symbol,
                },
            )
        }),
    ))
}

use ryo_symbols::intern::interface::InternServicePort as _;
impl<
    Owner: crate::operator_catalog::concepts::observation::interface::ObservationServicePort
        + crate::compare::concepts::select_binding::interface::SelectBindingServicePort,
> super::super::interface::ExtendKernelServicePort for Owner
{
    type Arguments = ExtendArguments;
    /// Append authored constants to the existing row columns.
    fn extend(
        &self,
        arguments: &ExtendArguments,
        count: ryo_table::table::types::RowCount,
        symbols: &mut ryo_symbols::intern::types::Dictionary,
        writer: &mut impl ryo_table::table_write::interface::TableWriteServicePort,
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
                                    self.literals()
                                        .intern(symbols, text.as_ref().as_bytes().into()),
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

item!(ExtendItem, Extend, ExtendArguments);
