//! Catalog and execution behavior for the cycles operator.
use crate::kernels::concepts::unary::interface::UnaryIo;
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

impl<'scan, Session> crate::kernels::concepts::cycles_kernel::interface::CyclesKernelServicePort
    for Session
where
    Session: crate::kernels::concepts::unary::interface::UnaryServicePort<'scan>,
{
    type Arguments = CyclesArguments;
    /// Emit the members of cyclic components.
    fn cycles(
        &mut self,
        arguments: &CyclesArguments,
        scratch: &mut crate::kernels::schema::GraphScratch,
        shape: &Shape,
    ) -> Result<(), OperatorFault> {
        use super::super::interface::GraphTraversalServicePort as _;

        use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;

        use crate::operator_catalog::concepts::columns::schema::ShapedInput;
        use instrumentation::Instruments as _;
        let owner = self.worker();
        let UnaryIo {
            source,
            writer: out,
            ..
        } = self.active_io();

        owner.operation_observer().measure(
            concat!(module_path!(), stringify!(::run)).into(),
            || {
                let endpoints = crate::kernels::schema::Endpoints {
                    start: &arguments.source,
                    end: &arguments.destination,
                };
                owner.cyclic_vertices(
                    scratch,
                    endpoints,
                    ShapedInput {
                        rows: source,
                        shape,
                    },
                    out,
                )
            },
        )
    }
}
