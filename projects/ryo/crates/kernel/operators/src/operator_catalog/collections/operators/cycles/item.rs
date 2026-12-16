//! Catalog and execution behavior for the cycles operator.
use crate::kernels::concepts::cycles_kernel::interface::CyclesKernelServicePort;
use crate::kernels::concepts::graph_traversal::interface::GraphTraversalServicePort as _;
use crate::kernels::concepts::unary::interface::UnaryServicePort;
use crate::kernels::schema::{Endpoints, GraphScratch};
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::columns::schema::InputShapes;
use crate::operator_catalog::concepts::columns::schema::NamedField;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::CyclesArguments;
use instrumentation::Instruments as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::ShapeColumn;

/// The input steps read by this call, in written order.
fn inputs(arguments: &CyclesArguments) -> StepInputs {
    StepInputs(vec![arguments.edges])
}

/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &CyclesArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    let source = <&Shape>::try_from(InputShapes(shapes))?;
    Ok(vec![
        <&ShapeColumn>::try_from(NamedField(source, &arguments.source))?.clone(),
        <&ShapeColumn>::try_from(NamedField(source, &arguments.destination))?.clone(),
    ]
    .into())
}

item!(CyclesItem, Cycles, CyclesArguments);

impl<'scan, Session> CyclesKernelServicePort for Session
where
    Session: UnaryServicePort<'scan>,
{
    type Arguments = CyclesArguments;
    /// Emit the members of cyclic components.
    fn cycles(
        &mut self,
        arguments: &CyclesArguments,
        scratch: &mut GraphScratch,
        shape: &Shape,
    ) -> Result<(), OperatorFault> {
        let owner = self.worker();

        owner.operation_observer().measure(
            concat!(module_path!(), stringify!(::run)).into(),
            || {
                let endpoints = Endpoints {
                    start: &arguments.source,
                    end: &arguments.destination,
                };
                self.cyclic_vertices(scratch, endpoints, shape)
            },
        )
    }
}
