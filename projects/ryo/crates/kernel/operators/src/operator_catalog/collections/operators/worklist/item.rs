//! Schema and execution point for the catalog worklist operator.
use crate::kernels::concepts::worklist_kernel::interface::WorklistKernelSessionServicePort;
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::paired_columns::schema::{
    NamedField, SelectedFields, StepShape,
};
use crate::operator_catalog::concepts::worklist_execution::interface::WorklistExecutionServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::WorklistArguments;
use crate::steps::types::SourceOrdinal;
use instrumentation::Instruments as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};

/// The input steps read by this call, in written order.
fn inputs(arguments: &WorklistArguments) -> StepInputs {
    StepInputs(arguments.written_inputs.0.clone())
}

/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &WorklistArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    let input = |step| {
        <&Shape>::try_from(StepShape {
            source: (&arguments.written_inputs, step),
            shapes,
        })
    };
    let source = input(arguments.from)?;
    let edges = input(arguments.edges)?;
    let lattice = input(arguments.lattice)?;
    if arguments.root_keys.len() != arguments.edge_keys.len() {
        return Err(OperatorFault::ShapeMismatch);
    }
    let mut output = Vec::from(SelectedFields::try_from((
        source,
        arguments.root_keys.as_slice(),
    ))?);
    for (key, other) in output.iter().zip(&arguments.edge_keys) {
        if key.kind != <&ShapeColumn>::try_from(NamedField(edges, other))?.kind {
            return Err(OperatorFault::ShapeMismatch);
        }
    }
    let root = <&ShapeColumn>::try_from(NamedField(source, &arguments.root))?.kind;
    let state = <&ShapeColumn>::try_from(NamedField(source, &arguments.state))?.kind;
    for (shape, column, kind) in [
        (edges, &arguments.source, root),
        (edges, &arguments.destination, root),
        (edges, &arguments.order, CellKind::Number),
        (edges, &arguments.before, state),
        (edges, &arguments.after, state),
        (lattice, &arguments.lower, state),
        (lattice, &arguments.upper, state),
    ] {
        if <&ShapeColumn>::try_from(NamedField(shape, column))?.kind != kind {
            return Err(OperatorFault::ShapeMismatch);
        }
    }
    output.extend([
        ShapeColumn {
            name: arguments.root.clone(),
            kind: root,
        },
        ShapeColumn {
            name: arguments.source.clone(),
            kind: root,
        },
        ShapeColumn {
            name: arguments.destination.clone(),
            kind: root,
        },
        ShapeColumn {
            name: arguments.order.clone(),
            kind: CellKind::Number,
        },
        ShapeColumn {
            name: arguments.before.clone(),
            kind: state,
        },
        ShapeColumn {
            name: arguments.output.clone(),
            kind: state,
        },
    ]);
    Ok(output.into())
}

item!(WorklistItem, Worklist, WorklistArguments);

impl<'scan, Kernel: WorklistKernelSessionServicePort<'scan>> WorklistExecutionServicePort
    for Kernel
{
    fn run_worklist(
        &mut self,
        arguments: &WorklistArguments,
        shapes: &[Shape],
        positions: [SourceOrdinal; 3],
    ) -> Result<(), OperatorFault> {
        self.recorder()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                let [roots, edges, lattice] = positions;
                let source = |position: SourceOrdinal| {
                    shapes
                        .get(usize::from(position))
                        .ok_or(OperatorFault::ShapeMismatch)
                };
                self.write_worklist(arguments, source(roots)?, source(edges)?, source(lattice)?)
            })
    }
}
