//! Catalog and execution behavior for the closure operator.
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

impl<
    Owner: crate::operator_catalog::concepts::observation::interface::ObservationServicePort
        + super::super::interface::GraphTraversalServicePort,
> super::super::interface::ClosureKernelServicePort for Owner
{
    type Arguments = EdgeArguments;
    /// Emit all reachable endpoints per graph partition.
    fn closure(
        &self,
        arguments: &EdgeArguments,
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
                    crate::kernels::schema::Destinations::Reachable,
                )
            })
    }
}
