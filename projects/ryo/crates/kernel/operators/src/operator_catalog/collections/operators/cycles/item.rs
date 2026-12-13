//! Arguments of the cycles operator.
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::concepts::input_shapes::interface::InputShapes as _;
use crate::operator_catalog::concepts::shape_columns::interface::ShapeColumns as _;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::concepts::steps::types::StepNumber;
use ryo_table::Shape;

/// The input step and endpoint names written in the query.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CyclesArguments {
    /// The step containing the edge table.
    pub edges: StepNumber,
    /// The column containing each edge origin.
    pub source: ryo_table::ColumnName,
    /// The column containing each edge destination.
    pub destination: ryo_table::ColumnName,
}

/// The input steps read by this call, in written order.
fn inputs(arguments: &CyclesArguments) -> StepInputs {
    StepInputs(vec![arguments.edges])
}

/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &CyclesArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    let source = shapes.primary()?;
    Ok(vec![
        source.named(&arguments.source)?.clone(),
        source.named(&arguments.destination)?.clone(),
    ]
    .into())
}

item!(Cycles, CyclesArguments);

impl<
    Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments
        + super::super::interface::GraphTraversal,
> super::super::interface::CyclesKernel for Owner
{
    type Arguments = CyclesArguments;
    /// Emit the members of cyclic components.
    fn cycles(
        &self,
        arguments: &CyclesArguments,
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
