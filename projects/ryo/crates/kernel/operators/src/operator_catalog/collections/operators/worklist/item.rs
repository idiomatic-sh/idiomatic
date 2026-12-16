//! Catalog shape and per-root frontier behavior for the worklist operator.
use crate::kernels::concepts::columns::schema::OpenedColumns;
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::columns::interface::ColumnsServicePort;
use crate::operator_catalog::concepts::columns::schema::StepShape;
use crate::operator_catalog::concepts::columns::schema::{FieldIndex, NamedField, SelectedFields};
use crate::operator_catalog::concepts::worklist_columns::interface::WorklistColumnsServicePort;
use crate::operator_catalog::concepts::worklist_columns::schema::WorklistColumns;
use crate::operator_catalog::concepts::worklist_lattice::schema::StateId;
use crate::operator_catalog::concepts::worklist_traversal::interface::WorklistTraversalServicePort;
use crate::operator_catalog::concepts::worklist_traversal::schema::{
    Scheduled, Transition, Traversal,
};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::WorklistArguments;
use instrumentation::Instruments as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::ShapeColumn;
use ryo_table::table::types::{CellKind, CellWord, RowNumber};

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
    let mut output = Vec::try_from(SelectedFields(source, &arguments.root_keys))?;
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

impl WorklistTraversalServicePort for Traversal {
    fn start(&mut self, first: RowNumber, origin: CellWord, state: StateId) {
        self.held.clear();
        let _: Option<StateId> = self.held.insert(origin, state);
        self.queue.clear();
        self.queue.push_back(Scheduled::Root(first));
        self.emitted.clear();
    }
    fn next(&mut self) -> Option<Scheduled> {
        self.queue.pop_front()
    }
    fn state(&self, from: CellWord) -> Option<StateId> {
        self.held.get(&from).copied()
    }
    fn reach(
        &mut self,
        edge: RowNumber,
        to: CellWord,
        bottom: StateId,
        reached: StateId,
    ) -> Option<StateId> {
        let old = self.held.entry(to).or_insert(bottom);
        if reached != *old {
            *old = reached;
            self.queue.push_back(Scheduled::Target(edge));
        }
        self.emitted
            .insert(Transition { edge, reached })
            .then_some(reached)
    }
}

impl<'scan, Session: ColumnsServicePort<'scan, 0>> WorklistColumnsServicePort<'scan> for Session {
    fn bind_worklist(
        &mut self,
        arguments: &WorklistArguments,
        root_shape: &Shape,
        edge_shape: &Shape,
        root_keys: &[ColumnNumber],
        edge_keys: &[ColumnNumber],
    ) -> Result<WorklistColumns<'scan, Self::Left, Self::Right>, OperatorFault> {
        self.recorder()
            .measure(concat!(module_path!(), "::run").into(), || {
                let pair = self.active_pair();
                let roots = pair.left;
                let edges = pair.right;
                let (mut root_opened, mut edge_opened) =
                    (OpenedColumns::default(), OpenedColumns::default());
                let root_fields = roots.bind_columns(&mut root_opened, root_keys);
                let edge_fields = edges.bind_columns(&mut edge_opened, edge_keys);
                let root_column = ColumnNumber::try_from(FieldIndex(root_shape, &arguments.root))?;
                let state_column =
                    ColumnNumber::try_from(FieldIndex(root_shape, &arguments.state))?;
                let [entity, initial] =
                    [root_column, state_column].map(|col| roots.open_column(&mut root_opened, col));
                let output_kinds = [root_column, state_column].map(|column| roots.kind(column));

                let source = edges.open_column(
                    &mut edge_opened,
                    ColumnNumber::try_from(FieldIndex(edge_shape, &arguments.source))?,
                );
                let target = edges.open_column(
                    &mut edge_opened,
                    ColumnNumber::try_from(FieldIndex(edge_shape, &arguments.destination))?,
                );
                let before = edges.open_column(
                    &mut edge_opened,
                    ColumnNumber::try_from(FieldIndex(edge_shape, &arguments.before))?,
                );
                let after = edges.open_column(
                    &mut edge_opened,
                    ColumnNumber::try_from(FieldIndex(edge_shape, &arguments.after))?,
                );
                let rank = edges.open_column(
                    &mut edge_opened,
                    ColumnNumber::try_from(FieldIndex(edge_shape, &arguments.order))?,
                );

                Ok(WorklistColumns {
                    root_keys: root_fields,
                    edge_keys: edge_fields,
                    roots: [entity, initial],
                    edges: [source, target, before, after, rank],
                    kinds: output_kinds,
                })
            })
    }
}
