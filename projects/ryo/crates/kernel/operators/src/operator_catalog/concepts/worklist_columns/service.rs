//! Open the physical worklist columns only after the lattice has been validated.
use super::interface::WorklistColumnsServicePort;
use super::schema::WorklistColumns;
use crate::kernels::concepts::columns::schema::OpenedColumns;
use crate::operator_catalog::concepts::column_access::factory as column_access;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::columns::interface::ColumnsServicePort;
use crate::operator_catalog::concepts::columns::schema::DeclaredFieldIndex;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::WorklistArguments;
use instrumentation::Instruments;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};

/// Own the session so projection and later row reads use the same physical columns.
pub(super) struct WorklistColumnsService<'scan, I, C> {
    /// Recorder selected with the original pair.
    kit: &'scan I,
    /// Reader pair and transition writer.
    columns: C,
}
impl<'scan, I: Instruments, C> WorklistColumnsService<'scan, I, C> {
    /// Retain both readers without opening a column yet.
    pub(super) const fn new(kit: &'scan I, columns: C) -> Self {
        Self { kit, columns }
    }
}
impl<'scan, I: Instruments, C: ColumnsServicePort<'scan, 0>> WorklistColumnsServicePort<'scan>
    for WorklistColumnsService<'scan, I, C>
{
    type Pair = C;
    fn pair(&mut self) -> &mut C {
        &mut self.columns
    }
    fn bind_worklist(
        &mut self,
        arguments: &WorklistArguments,
        root_shape: &Shape,
        edge_shape: &Shape,
        root_keys: &[ColumnNumber],
        edge_keys: &[ColumnNumber],
    ) -> Result<WorklistColumns<'scan, C::Left, C::Right>, OperatorFault> {
        self.kit.measure_result(
            concat!(module_path!(), stringify!(::bind_worklist)).into(),
            || {
                let pair = self.columns.active_pair();
                let roots = pair.left;
                let edges = pair.right;
                let (mut root_opened, mut edge_opened) =
                    (OpenedColumns::default(), OpenedColumns::default());
                let root_fields =
                    column_access::new(roots).bind_columns(&mut root_opened, root_keys);
                let edge_fields =
                    column_access::new(edges).bind_columns(&mut edge_opened, edge_keys);
                let root_column =
                    ColumnNumber::try_from(DeclaredFieldIndex(root_shape, &arguments.root))?;
                let state_column =
                    ColumnNumber::try_from(DeclaredFieldIndex(root_shape, &arguments.state))?;
                let [entity, initial] = [root_column, state_column]
                    .map(|col| column_access::new(roots).open_column(&mut root_opened, col));
                let output_kinds = [root_column, state_column].map(|column| roots.kind(column));

                let source = column_access::new(edges).open_column(
                    &mut edge_opened,
                    ColumnNumber::try_from(DeclaredFieldIndex(edge_shape, &arguments.source))?,
                );
                let target = column_access::new(edges).open_column(
                    &mut edge_opened,
                    ColumnNumber::try_from(DeclaredFieldIndex(edge_shape, &arguments.destination))?,
                );
                let before = column_access::new(edges).open_column(
                    &mut edge_opened,
                    ColumnNumber::try_from(DeclaredFieldIndex(edge_shape, &arguments.before))?,
                );
                let after = column_access::new(edges).open_column(
                    &mut edge_opened,
                    ColumnNumber::try_from(DeclaredFieldIndex(edge_shape, &arguments.after))?,
                );
                let rank = column_access::new(edges).open_column(
                    &mut edge_opened,
                    ColumnNumber::try_from(DeclaredFieldIndex(edge_shape, &arguments.order))?,
                );

                Ok(WorklistColumns {
                    root_keys: root_fields,
                    edge_keys: edge_fields,
                    roots: [entity, initial],
                    edges: [source, target, before, after, rank],
                    kinds: output_kinds,
                })
            },
        )
    }
}
