//! Catalog and execution behavior for the cycles operator.
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::columns::service::{first, named};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::Shape;

use crate::operator_catalog::types::CyclesArguments;

/// The input steps read by this call, in written order.
fn inputs(arguments: &CyclesArguments) -> StepInputs {
    StepInputs(vec![arguments.edges])
}

/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &CyclesArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    let source = first(shapes)?;
    Ok(vec![
        named(source, &arguments.source)?.clone(),
        named(source, &arguments.destination)?.clone(),
    ]
    .into())
}

item!(CyclesItem, Cycles, CyclesArguments);

impl<
    Owner: crate::operator_catalog::concepts::observation::interface::ObservationServicePort
        + super::super::interface::GraphTraversalServicePort,
> super::super::interface::CyclesKernelServicePort for Owner
{
    type Arguments = CyclesArguments;
    /// Emit the members of cyclic components.
    fn cycles(
        &self,
        arguments: &CyclesArguments,
        scratch: &mut crate::kernels::schema::GraphScratch,
        source: &impl ryo_table::table_columns::interface::TableColumnsServicePort,
        shape: &Shape,
        out: &mut impl crate::operator_catalog::concepts::columns::interface::RowWriteServicePort,
    ) -> Result<(), OperatorFault> {
        use crate::operator_catalog::concepts::columns::schema::ShapedInput;
        use instrumentation::Instruments as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                let endpoints = crate::kernels::schema::Endpoints {
                    start: &arguments.source,
                    end: &arguments.destination,
                };
                self.cyclic_vertices(
                    scratch,
                    endpoints,
                    ShapedInput {
                        rows: source,
                        shape,
                    },
                    out,
                )
            })
    }
}
