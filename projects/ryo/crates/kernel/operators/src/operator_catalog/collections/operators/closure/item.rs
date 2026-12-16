//! Catalog and execution behavior for the closure operator.
use crate::kernels::concepts::closure_kernel::interface::ClosureKernelServicePort;
use crate::kernels::concepts::graph_traversal::interface::GraphTraversalServicePort as _;
use crate::kernels::concepts::unary::interface::UnaryServicePort;
use crate::kernels::schema::{Destinations, Endpoints, GraphScratch};
use crate::operands::types::{EdgeKeys, StepInputs};
use crate::operator_catalog::concepts::columns::schema::InputShapes;
use crate::operator_catalog::concepts::columns::schema::{NamedField, SelectedFields};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::EdgeArguments;
use instrumentation::Instruments as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::ShapeColumn;

/// The input steps read by this call, in written order.
fn inputs(arguments: &EdgeArguments) -> StepInputs {
    StepInputs(vec![arguments.edges])
}

/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &EdgeArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    let source = <&Shape>::try_from(InputShapes(shapes))?;
    let mut output = match &arguments.keys {
        EdgeKeys::Unwritten => Vec::new(),
        EdgeKeys::Written(keys) => Vec::try_from(SelectedFields(source, keys))?,
    };
    output.extend([
        <&ShapeColumn>::try_from(NamedField(source, &arguments.source))?.clone(),
        <&ShapeColumn>::try_from(NamedField(source, &arguments.destination))?.clone(),
    ]);
    Ok(output.into())
}

item!(ClosureItem, Closure, EdgeArguments);

impl<'scan, Session> ClosureKernelServicePort for Session
where
    Session: UnaryServicePort<'scan>,
{
    type Arguments = EdgeArguments;
    /// Emit all reachable endpoints per graph partition.
    fn closure(
        &mut self,
        arguments: &EdgeArguments,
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
                let partitions = match &arguments.keys {
                    EdgeKeys::Written(names) => names.as_slice(),
                    EdgeKeys::Unwritten => &[],
                };
                self.reach(
                    scratch,
                    endpoints,
                    partitions,
                    shape,
                    Destinations::Reachable,
                )
            },
        )
    }
}
