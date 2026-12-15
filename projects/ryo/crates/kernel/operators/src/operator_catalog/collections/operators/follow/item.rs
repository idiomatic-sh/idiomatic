//! Operations for follow calls.
use crate::operands::types::EdgeKeys;
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::columns::service::{first, named, pick};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::EdgeArguments;
use ryo_table::table::schema::Shape;

/// The input steps read by this call, in written order.
fn inputs(arguments: &EdgeArguments) -> StepInputs {
    StepInputs(vec![arguments.edges])
}

/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &EdgeArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    let source = first(shapes)?;
    let mut output = match &arguments.keys {
        EdgeKeys::Unwritten => Vec::new(),
        EdgeKeys::Written(keys) => pick(source, keys)?,
    };
    output.extend([
        named(source, &arguments.source)?.clone(),
        named(source, &arguments.destination)?.clone(),
    ]);
    Ok(output.into())
}

item!(FollowItem, Follow, EdgeArguments);

impl<'scan, Session> crate::kernels::concepts::follow_kernel::interface::FollowKernelServicePort
    for Session
where
    Session: crate::kernels::concepts::unary::interface::UnaryServicePort<'scan>,
{
    type Arguments = EdgeArguments;
    /// Emit reachable fixed points per graph partition.
    fn follow(
        &mut self,
        arguments: &EdgeArguments,
        scratch: &mut crate::kernels::schema::GraphScratch,
        shape: &Shape,
    ) -> Result<(), OperatorFault> {
        use crate::kernels::concepts::graph_traversal::interface::GraphTraversalServicePort as _;

        use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;

        use instrumentation::Instruments as _;
        let owner = self.worker();

        owner.operation_observer().measure(
            concat!(module_path!(), stringify!(::run)).into(),
            || {
                let endpoints = crate::kernels::schema::Endpoints {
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
                    crate::kernels::schema::Destinations::Fixed,
                )
            },
        )
    }
}
