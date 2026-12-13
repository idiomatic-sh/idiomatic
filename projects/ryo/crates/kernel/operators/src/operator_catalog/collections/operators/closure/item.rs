//! Arguments of the closure operator.
use crate::operator_catalog::concepts::arguments::types::EdgeKeys;
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::concepts::input_shapes::interface::InputShapes as _;
use crate::operator_catalog::concepts::shape_columns::interface::ShapeColumns as _;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::concepts::steps::types::StepNumber;
use ryo_table::{ColumnName, Shape};

/// The input step and endpoint names written in the query.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct EdgeArguments {
    /// The step containing the edge table.
    pub edges: StepNumber,
    /// The column containing each edge origin.
    pub source: ColumnName,
    /// The column containing each edge destination.
    pub destination: ColumnName,
    /// The ordered columns identifying independent graphs.
    pub keys: EdgeKeys,
}

/// The input steps read by this call, in written order.
fn inputs(arguments: &EdgeArguments) -> StepInputs {
    StepInputs(vec![arguments.edges])
}

/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &EdgeArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    let source = shapes.primary()?;
    let mut output = match &arguments.keys {
        EdgeKeys::Unwritten => Vec::new(),
        EdgeKeys::Written(keys) => source.pick(keys)?,
    };
    output.extend([
        source.named(&arguments.source)?.clone(),
        source.named(&arguments.destination)?.clone(),
    ]);
    Ok(output.into())
}

item!(Closure, EdgeArguments);

impl<
    Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments
        + super::super::interface::GraphTraversal,
> super::super::interface::ClosureKernel for Owner
{
    type Arguments = EdgeArguments;
    /// Emit all reachable endpoints per graph partition.
    fn closure(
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
                    crate::kernels::schema::Destinations::Reachable,
                )
            })
    }
}
