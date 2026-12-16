//! Assemble a worker from independently chosen kernel policies.
use super::concepts::execution_policies::interface::ExecutionPoliciesServicePort;
use super::interface::KernelsServicePort;
use super::service::KernelsService;
use crate::compare::concepts::binding::interface::BindingServicePort;
use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use crate::compare::concepts::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::compare::concepts::scalar_selection::interface::ScalarSelectionServicePort;
use crate::compare::interface::CompareServicePort;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort as _;
use crate::kernels::concepts::select::interface::SelectServicePort;
use crate::kernels::concepts::select_uniqueness::interface::SelectUniquenessServicePort;
use crate::kernels::concepts::traversal_binding::interface::TraversalBindingServicePort;
use crate::operator_catalog::collections::operators::interface::{
    OperatorBindings, OperatorSelection,
};
use crate::operator_catalog::collections::operators::ordered_dfs::types::Walk;
use crate::operator_catalog::collections::operators::worklist::types::WorkQueue;
use crate::operator_catalog::concepts::columns::interface::ColumnsServicePort as _;
use crate::operator_catalog::concepts::ordered_dfs_execution::interface::OrderedDfsExecutionServicePort;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::concepts::worklist_execution::interface::WorklistExecutionServicePort;
use crate::operator_catalog::types::OperatorCall;
use instrumentation::Instruments;
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::table_write::interface::TableWriteServicePort;

use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Select the worker's catalog, scalar implementation, dictionary and projection policies.
pub fn new<S, C, I, Binder, Select, Uniqueness, Ops, Fns, Catalog, Policies>(
    catalog: &Catalog,
    compare: C,
    binder: Binder,
    instruments: I,
    select: Select,
    uniqueness: Uniqueness,
    policies: Policies,
) -> impl KernelsServicePort<S, Selection = Fns>
+ use<S, C, I, Binder, Select, Uniqueness, Ops, Fns, Catalog, Policies>
where
    S: WorkerTablesServicePort,
    Policies: ExecutionPoliciesServicePort,
    Catalog: OperatorSelection<Items = Ops>,
    Select: SelectServicePort,
    Uniqueness: SelectUniquenessServicePort,
    C: CompareServicePort
        + EvaluationBindingServicePort
        + Clone
        + Send
        + Sync
        + ScalarBindingsServicePort<Selection = Fns>,
    I: Instruments,
    Binder: BindingServicePort,
    Ops: OperatorBindings<OperatorCall> + Clone + Send + Sync,
    Fns: ScalarSelectionServicePort + Clone + Send + Sync,
{
    KernelsService::new(
        catalog,
        compare,
        binder,
        instruments,
        select,
        uniqueness,
        policies,
    )
}

impl<Compare, I, Binder, Select, Uniqueness, Policies: ExecutionPoliciesServicePort, Ops, Fns>
    TraversalBindingServicePort
    for KernelsService<Compare, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
{
    fn ordered<'a, L, R, W>(
        &'a self,
        roots: &'a L,
        edges: &'a R,
        out: &'a mut W,
        walk: &'a mut Walk,
    ) -> impl OrderedDfsExecutionServicePort + 'a
    where
        L: TableColumnsServicePort + 'a,
        R: TableColumnsServicePort + 'a,
        W: RowWriteServicePort + TableWriteServicePort + 'a,
    {
        let columns = Self::Pair::from((self.pair_policy(), roots, edges, [], out));
        crate::operator_catalog::concepts::ordered_dfs_kernel::factory::new(columns, walk)
    }
    fn work_queue<'a, L, R, K, W>(
        &'a self,
        roots: &'a L,
        edges: &'a R,
        out: &'a mut W,
        lattice: &'a K,
        queue: &'a mut WorkQueue,
    ) -> impl WorklistExecutionServicePort + 'a
    where
        L: TableColumnsServicePort + 'a,
        R: TableColumnsServicePort + 'a,
        K: TableColumnsServicePort + 'a,
        W: RowWriteServicePort + TableWriteServicePort + 'a,
    {
        let columns = Self::Pair::from((self.pair_policy(), roots, edges, [], out));
        let kit = columns.recorder();
        let order = crate::operator_catalog::concepts::worklist_lattice::factory::new(
            kit,
            lattice,
            &mut queue.lattice,
        );
        let frontier = crate::operator_catalog::concepts::worklist_traversal::factory::new(
            kit,
            &mut queue.traversal,
        );
        crate::kernels::concepts::worklist_kernel::factory::new(
            crate::operator_catalog::concepts::worklist_columns::factory::new(columns),
            order,
            frontier,
            &mut queue.walk,
        )
    }
}
