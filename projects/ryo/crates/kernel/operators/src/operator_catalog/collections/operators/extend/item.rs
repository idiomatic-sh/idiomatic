//! Catalog and execution behavior for the extend operator.
use crate::compare::concepts::binding_words::interface::BindingWordsServicePort as _;
use crate::compare::types::{PlanConstant, PlanNumber};
use crate::file_resources::interface::FileResourcesServicePort as _;
use crate::kernels::concepts::extend_kernel::interface::ExtendKernelServicePort;
use crate::kernels::concepts::unary::interface::{UnaryIo, UnaryServicePort};
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::column_resolution::interface::ColumnResolutionServicePort as _;
use crate::operator_catalog::concepts::columns::schema::InputShapes;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::ExtendArguments;
use instrumentation::Instruments as _;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::table_write::interface::TableWriteServicePort;

/// The input steps read by this call, in written order.
fn inputs(arguments: &ExtendArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &ExtendArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(
        <&Shape>::try_from(InputShapes(shapes))?.with_columns(arguments.values.iter().map(
            |value| ShapeColumn {
                name: value.name.clone(),
                kind: match &value.value {
                    PlanConstant::Number(_) => CellKind::Number,
                    PlanConstant::Text(text) if text.as_ref().parse::<bool>().is_ok() => {
                        CellKind::Flag
                    }
                    PlanConstant::Text(_)
                    | PlanConstant::List(_)
                    | PlanConstant::Map(_)
                    | PlanConstant::Absent => CellKind::Symbol,
                },
            },
        )),
    )
}

impl<'scan, Session> ExtendKernelServicePort for Session
where
    Session: UnaryServicePort<'scan>,
    Session::Writer: TableWriteServicePort,
{
    type Arguments = ExtendArguments;
    /// Append authored constants to the existing row columns.
    fn extend(&mut self, arguments: &ExtendArguments) -> Result<(), OperatorFault> {
        let owner = self.worker();
        let UnaryIo {
            source,
            resources,
            writer,
        } = self.active_io();
        let symbols = resources.symbols();
        let count = source.rows();

        owner.operation_observer().measure(
            concat!(module_path!(), stringify!(::run)).into(),
            || {
                for entry in &arguments.values {
                    let value = match &entry.value {
                        PlanConstant::Number(PlanNumber::Whole(n)) => i64::from(*n).cast_unsigned(),
                        PlanConstant::Text(text) => text.as_ref().parse::<bool>().map_or_else(
                            |_not_flag| {
                                u64::from(u32::from(
                                    owner
                                        .literals()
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
            },
        )
    }
}

item!(ExtendItem, Extend, ExtendArguments);
