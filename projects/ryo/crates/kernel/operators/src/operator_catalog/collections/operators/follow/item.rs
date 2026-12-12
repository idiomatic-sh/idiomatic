//! Operations for follow calls.
use super::super::closure::item::EdgeArguments;
use crate::operator_catalog::concepts::arguments::types::EdgeKeys;
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::concepts::columns::service::{first, named, pick};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::Shape;

/// The input steps read by this call, in written order.
pub(crate) fn inputs(arguments: &EdgeArguments) -> StepInputs {
    StepInputs(vec![arguments.edges])
}

/// Derive this operator’s output columns without reading any rows.
pub(crate) fn shape(arguments: &EdgeArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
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

item!(Follow, EdgeArguments);

impl<
    Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments
        + super::super::interface::GraphTraversal,
> super::super::interface::FollowKernel for Owner
{
    type Arguments = EdgeArguments;
    /// Emit reachable fixed points per graph partition.
    fn follow(
        &self,
        arguments: &EdgeArguments,
        scratch: &mut crate::kernels::schema::GraphScratch,
        source: &impl ryo_table::TableColumns,
        shape: &Shape,
        out: &mut impl crate::operator_catalog::concepts::columns::interface::RowWrite,
    ) -> Result<(), OperatorFault> {
        use crate::operator_catalog::concepts::columns::schema::ShapedInput;
        use instrumentation::Instruments as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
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
                    ShapedInput {
                        rows: source,
                        shape,
                    },
                    out,
                    crate::kernels::schema::Destinations::Fixed,
                )
            })
    }
}
