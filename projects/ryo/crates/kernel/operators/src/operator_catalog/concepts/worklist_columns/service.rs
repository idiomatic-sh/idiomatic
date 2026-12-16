//! Open the physical worklist columns only after the lattice has been validated.
use super::interface::WorklistColumnsServicePort;
use super::interface::WorklistColumnsSessionServicePort;
use super::schema::WorklistColumns;
use crate::kernels::concepts::columns::schema::BoundCursors;
use crate::kernels::concepts::columns::schema::OpenedColumns;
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
                let pair = self.active.active_pair();
                let roots = pair.left;
                let edges = pair.right;
                let (mut root_opened, mut edge_opened) =
                    (OpenedColumns::default(), OpenedColumns::default());
                let root_fields = roots.bind_columns(&mut root_opened, root_keys);
                let edge_fields = edges.bind_columns(&mut edge_opened, edge_keys);
                let root_column = ColumnNumber::from(DeclaredFieldIndex::try_from((
                    root_shape,
                    &arguments.root,
                ))?);
                let state_column = ColumnNumber::from(DeclaredFieldIndex::try_from((
                    root_shape,
                    &arguments.state,
                ))?);
                let [entity, initial] =
                    [root_column, state_column].map(|col| roots.open_column(&mut root_opened, col));
                let output_kinds = [root_column, state_column].map(|column| roots.kind(column));

                let edge_column =
                    |name| DeclaredFieldIndex::try_from((edge_shape, name)).map(ColumnNumber::from);
                let source = edges.open_column(&mut edge_opened, edge_column(&arguments.source)?);
                let target =
                    edges.open_column(&mut edge_opened, edge_column(&arguments.destination)?);
                let before = edges.open_column(&mut edge_opened, edge_column(&arguments.before)?);
                let after = edges.open_column(&mut edge_opened, edge_column(&arguments.after)?);
                let rank = edges.open_column(&mut edge_opened, edge_column(&arguments.order)?);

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
