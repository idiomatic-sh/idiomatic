//! Open the physical worklist columns only after the lattice has been validated.
use super::interface::WorklistColumnsServicePort;
use super::interface::WorklistColumnsSessionServicePort;
use super::schema::WorklistColumns;
use crate::kernels::concepts::columns::schema::BoundCursors;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::paired_columns::interface::PairedColumnsServicePort;
use crate::operator_catalog::concepts::paired_columns::schema::DeclaredFieldIndex;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::WorklistArguments;
use instrumentation::Instruments;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;

/// Native projections retain narrow keys inline on each side.
type BoundFields<'a, C> = WorklistColumns<
    <<C as PairedColumnsServicePort<'a, 0>>::Left as TableColumns>::Cursor<'a>,
    <<C as PairedColumnsServicePort<'a, 0>>::Right as TableColumns>::Cursor<'a>,
    BoundCursors<<<C as PairedColumnsServicePort<'a, 0>>::Left as TableColumns>::Cursor<'a>>,
    BoundCursors<<<C as PairedColumnsServicePort<'a, 0>>::Right as TableColumns>::Cursor<'a>>,
>;
/// A configured worker lends its observer to each active columns session.
#[derive(Clone)]
pub(super) struct WorklistColumnsService<I, A> {
    /// Observer chosen at worker assembly.
    kit: I,
    /// Input borrowed during a scan, empty between scans.
    active: A,
}
impl<I: Instruments> WorklistColumnsService<I, ()> {
    /// Configure this worker before opening its first scan.
    pub(super) const fn new(kit: I) -> Self {
        Self { kit, active: () }
    }
}
impl<I: Instruments> WorklistColumnsServicePort for WorklistColumnsService<I, ()> {
    type Policy = I;
    fn columns_policy(&self) -> &I {
        &self.kit
    }
    type Session<'a, C: PairedColumnsServicePort<'a, 0> + 'a>
        = WorklistColumnsService<&'a I, C>
    where
        Self: 'a;
}
impl<'a, I: Instruments, C: PairedColumnsServicePort<'a, 0> + 'a> From<(&'a I, C)>
    for WorklistColumnsService<&'a I, C>
{
    fn from((kit, columns): (&'a I, C)) -> Self {
        Self {
            kit,
            active: columns,
        }
    }
}
impl<'a, I: Instruments, C: PairedColumnsServicePort<'a, 0> + 'a>
    WorklistColumnsSessionServicePort<'a> for WorklistColumnsService<&'a I, C>
{
    type Pair = C;
    type RootKeys = BoundCursors<<C::Left as TableColumns>::Cursor<'a>>;
    type EdgeKeys = BoundCursors<<C::Right as TableColumns>::Cursor<'a>>;
    fn pair(&mut self) -> &mut C {
        &mut self.active
    }
    fn bind_worklist(
        &mut self,
        arguments: &WorklistArguments,
        root_shape: &Shape,
        edge_shape: &Shape,
        root_keys: &[ColumnNumber],
        edge_keys: &[ColumnNumber],
    ) -> Result<BoundFields<'a, C>, OperatorFault> {
        self.kit.measure_result(
            concat!(module_path!(), stringify!(::bind_worklist)).into(),
            || {
                let (roots, edges, _, _) = self.active.active_pair();
                let root_column = ColumnNumber::from(DeclaredFieldIndex::try_from((
                    root_shape,
                    &arguments.root,
                ))?);
                let state_column = ColumnNumber::from(DeclaredFieldIndex::try_from((
                    root_shape,
                    &arguments.state,
                ))?);
                let mut root_inline = [root_column; 16];
                let mut root_overflow = Vec::new();
                let root_total = root_keys.len() + 2;
                let root_all = if let Some(prefix) = root_inline.get_mut(..root_total) {
                    if let Some(head) = prefix.get_mut(..root_keys.len()) {
                        head.copy_from_slice(root_keys);
                    }
                    if let Some(tail) = prefix.get_mut(root_keys.len()..) {
                        tail.copy_from_slice(&[root_column, state_column]);
                    }
                    &*prefix
                } else {
                    root_overflow.reserve_exact(root_total);
                    root_overflow.extend_from_slice(root_keys);
                    root_overflow.push(root_column);
                    root_overflow.push(state_column);
                    root_overflow.as_slice()
                };
                let bound_roots = roots.bind_columns(root_all);
                let [root_slice @ .., entity, initial] = bound_roots.as_ref() else {
                    return Err(OperatorFault::ShapeMismatch);
                };
                let root_fields = BoundCursors::from(root_slice);
                let output_kinds = [root_column, state_column].map(|column| roots.kind(column));

                let edge_column =
                    |name| DeclaredFieldIndex::try_from((edge_shape, name)).map(ColumnNumber::from);
                let edge_tail = [
                    edge_column(&arguments.source)?,
                    edge_column(&arguments.destination)?,
                    edge_column(&arguments.before)?,
                    edge_column(&arguments.after)?,
                    edge_column(&arguments.order)?,
                ];
                let mut edge_inline = [edge_tail[0]; 16];
                let mut edge_overflow = Vec::new();
                let edge_total = edge_keys.len() + 5;
                let edge_all = if let Some(prefix) = edge_inline.get_mut(..edge_total) {
                    if let Some(head) = prefix.get_mut(..edge_keys.len()) {
                        head.copy_from_slice(edge_keys);
                    }
                    if let Some(tail) = prefix.get_mut(edge_keys.len()..) {
                        tail.copy_from_slice(&edge_tail);
                    }
                    &*prefix
                } else {
                    edge_overflow.reserve_exact(edge_total);
                    edge_overflow.extend_from_slice(edge_keys);
                    edge_overflow.extend_from_slice(&edge_tail);
                    edge_overflow.as_slice()
                };
                let bound_edges = edges.bind_columns(edge_all);
                let [edge_slice @ .., source, target, before, after, rank] = bound_edges.as_ref()
                else {
                    return Err(OperatorFault::ShapeMismatch);
                };
                let edge_fields = BoundCursors::from(edge_slice);

                Ok(WorklistColumns {
                    root_keys: root_fields,
                    edge_keys: edge_fields,
                    roots: [*entity, *initial],
                    edges: [*source, *target, *before, *after, *rank],
                    kinds: output_kinds,
                })
            },
        )
    }
}
