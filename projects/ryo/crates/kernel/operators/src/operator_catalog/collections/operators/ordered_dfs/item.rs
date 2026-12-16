//! Catalog and execution behavior for the ordered-dfs operator.
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::ordered_dfs_execution::interface::OrderedDfsExecutionServicePort;
use crate::operator_catalog::concepts::ordered_dfs_kernel::interface::OrderedDfsKernelSessionServicePort;
use crate::operator_catalog::concepts::paired_columns::schema::{NamedField, SelectedFields};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OrderedDfsArguments;
use instrumentation::Instruments as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};

/// The input steps read by this call, in written order.
fn inputs(arguments: &OrderedDfsArguments) -> StepInputs {
    StepInputs(vec![arguments.from, arguments.edges])
}

/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &OrderedDfsArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    let [roots, edges] = shapes else {
        return Err(OperatorFault::MissingInput);
    };
    let mut output = Vec::from(SelectedFields::try_from((
        *roots,
        arguments.keys.as_slice(),
    ))?);
    output.push(<&ShapeColumn>::try_from(NamedField(roots, &arguments.root))?.clone());
    for column in [&arguments.source, &arguments.destination, &arguments.edge] {
        output.push(<&ShapeColumn>::try_from(NamedField(edges, column))?.clone());
    }
    output.push(ShapeColumn {
        name: arguments.output.clone(),
        kind: CellKind::Number,
    });
    Ok(output.into())
}

item!(OrderedDfsItem, OrderedDfs, OrderedDfsArguments);

impl<'scan, Kernel: OrderedDfsKernelSessionServicePort<'scan>> OrderedDfsExecutionServicePort
    for Kernel
{
    fn run_ordered_dfs(
        &mut self,
        arguments: &OrderedDfsArguments,
        root_shape: &Shape,
        edge_shape: &Shape,
    ) -> Result<(), OperatorFault> {
        self.recorder()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                self.write_ordered_dfs(arguments, root_shape, edge_shape)
            })
    }
}
