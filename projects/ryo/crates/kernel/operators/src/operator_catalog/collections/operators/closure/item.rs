//! Catalog and execution behavior for the closure operator.
use crate::kernels::concepts::unary::interface::UnaryIo;
use crate::operands::types::EdgeKeys;
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::columns::service::{first, named, pick};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::Shape;

use crate::operator_catalog::types::EdgeArguments;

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

item!(ClosureItem, Closure, EdgeArguments);

impl<'scan, Session> crate::kernels::concepts::closure_kernel::interface::ClosureKernelServicePort
    for Session
where
    Session: crate::kernels::concepts::unary::interface::UnaryServicePort<'scan>,
{
    type Arguments = EdgeArguments;
    /// Emit all reachable endpoints per graph partition.
    fn closure(
        &mut self,
        arguments: &EdgeArguments,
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
                let partitions = match &arguments.keys {
                    EdgeKeys::Written(names) => names.as_slice(),
                    EdgeKeys::Unwritten => &[],
                };
                owner.reach(
                    scratch,
                    endpoints,
                    partitions,
                    ShapedInput {
                        rows: source,
                        shape,
                    },
                    out,
                    crate::kernels::schema::Destinations::Reachable,
                )
            },
        )
    }
}
