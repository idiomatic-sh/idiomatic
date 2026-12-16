//! Catalog and execution behavior for the closure operator.
use crate::kernels::concepts::closure_kernel::interface::ClosureKernelServicePort;
use crate::kernels::concepts::graph_traversal::interface::GraphTraversalServicePort;
use crate::kernels::schema::{Destinations, Endpoints};
use crate::operands::types::{EdgeKeys, StepInputs};
use crate::operator_catalog::concepts::paired_columns::schema::InputShapes;
use crate::operator_catalog::concepts::paired_columns::schema::{NamedField, SelectedFields};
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
        EdgeKeys::Written(keys) => Vec::from(SelectedFields::try_from((source, keys.as_slice()))?),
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
    Session: GraphTraversalServicePort<'scan>,
{
    type Arguments = EdgeArguments;
    /// Emit all reachable endpoints per graph partition.
    fn closure(&mut self, arguments: &EdgeArguments, shape: &Shape) -> Result<(), OperatorFault> {
        self.graph_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                let endpoints = Endpoints {
                    start: &arguments.source,
                    end: &arguments.destination,
                };
                let partitions = match &arguments.keys {
                    EdgeKeys::Written(names) => names.as_slice(),
                    EdgeKeys::Unwritten => &[],
                };
                self.reach(endpoints, partitions, shape, Destinations::Reachable)
            })
    }
}
