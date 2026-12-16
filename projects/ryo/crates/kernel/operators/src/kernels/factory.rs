//! Assemble a worker from independently chosen kernel policies.
use super::concepts::execution_policies::interface::ExecutionPoliciesServicePort;
use super::concepts::kernel_execution::interface::KernelExecutionServicePort as _;
use super::interface::KernelsServicePort;
use super::service::KernelsService;
use super::types::{
    DispatchFrame, Evaluation, KernelLoanService, KernelOutcome, KernelRun, PreparedStep,
    SelectionPolicies,
};
use crate::active_kernel::interface::ActiveKernelServicePort;
use crate::compare::concepts::binding::interface::BindingServicePort;
use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use crate::compare::concepts::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::compare::concepts::scalar_selection::interface::ScalarSelectionServicePort;
use crate::compare::interface::CompareServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::execution_binding::interface::ExecutionBindingServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run::types::FileBuffers;
use crate::run_driver::interface::RunDriverServicePort;

use crate::kernels::concepts::select::interface::SelectServicePort;
use crate::kernels::concepts::select_uniqueness::interface::SelectUniquenessServicePort;
use crate::kernels::concepts::traversal_binding::interface::{
    OrderedLoanServicePort, QueueLoanServicePort, TraversalBindingServicePort,
};
use crate::kernels::concepts::traversal_binding::types::{OrderedLoanService, QueueLoanService};
use crate::operator_catalog::collections::operators::interface::{
    OperatorBindings, OperatorSelection,
};
use crate::operator_catalog::concepts::columns::interface::ColumnsServicePort;
use crate::operator_catalog::concepts::ordered_dfs_execution::interface::OrderedDfsExecutionServicePort;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::concepts::select_execution::interface::SelectExecutionServicePort;
use crate::operator_catalog::concepts::worklist_execution::interface::WorklistExecutionServicePort;
use crate::operator_catalog::types::OperatorCall;
use instrumentation::Instruments;
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::table_write::interface::TableWriteServicePort;

use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Select the worker's catalog, scalar implementation, dictionary and projection policies.
pub fn new<S, C, I, Binder, Select, Uniqueness, Ops, Fns, Catalog, Policies, Planner>(
    catalog: &Catalog,
    compare: C,
    binder: Binder,
    instruments: I,
    select: SelectionPolicies<Planner, Select>,
    uniqueness: Uniqueness,
    policies: Policies,
) -> impl KernelsServicePort<S, Selection = Fns>
+ use<S, C, I, Binder, Select, Uniqueness, Ops, Fns, Catalog, Policies, Planner>
where
    S: WorkerTablesServicePort,
    Policies: ExecutionPoliciesServicePort,
    Catalog: OperatorSelection<Items = Ops>,
    Planner: SelectExecutionServicePort,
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
    type Ordered<'a, L, R, W>
        = OrderedLoanService<'a, Self::Pair<'a, L, R, W, 0>>
    where
        Self: 'a,
        L: TableColumnsServicePort + 'a,
        R: TableColumnsServicePort + 'a,
        W: RowWriteServicePort + TableWriteServicePort + 'a;
    /// The lattice can have a different physical reader from either column source.
    type Queue<'a, L, R, W, K>
        = QueueLoanService<'a, Self::Pair<'a, L, R, W, 0>, K>
    where
        Self: 'a,
        L: TableColumnsServicePort + 'a,
        R: TableColumnsServicePort + 'a,
        W: RowWriteServicePort + TableWriteServicePort + 'a,
        K: TableColumnsServicePort + 'a;
}

impl<'a, C> OrderedLoanServicePort for OrderedLoanService<'a, C>
where
    C: ColumnsServicePort<'a, 0, Writer: TableWriteServicePort> + 'a,
{
    fn ordered(self) -> impl OrderedDfsExecutionServicePort {
        crate::operator_catalog::concepts::ordered_dfs_kernel::factory::new(self.columns, self.walk)
    }
}
impl<'a, C, K> QueueLoanServicePort for QueueLoanService<'a, C, K>
where
    C: ColumnsServicePort<'a, 0, Writer: TableWriteServicePort> + 'a,
    K: TableColumnsServicePort + 'a,
{
    fn work_queue(self) -> impl WorklistExecutionServicePort {
        let Self {
            columns,
            lattice,
            queue,
        } = self;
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

impl<'a, K, D, S, P, R> ActiveKernelServicePort<'a, S> for KernelLoanService<'a, K, D, S, P, R>
where
    K: ExecutionBindingServicePort + ObservationServicePort,
    D: RunDriverServicePort<S>,
    S: WorkerTablesServicePort + 'a,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
{
    fn kernel(self, step: &PreparedStep) -> KernelOutcome<S::Table> {
        let worker = self.worker;
        let loan = self.frame;
        let run = loan.run;
        let mut frame = Evaluation {
            driver: loan.driver,
            program: run.program,
            node: run.node,
            buffers: loan.buffers,
            inputs: loan.inputs,
            resources: loan.resources,
            excluded: run.excluded,
            frame_slots: run.frame_slots,
            primary_reader: loan.primary_reader,
            rows_in: run.rows_in,
            output: run.output,
        };
        crate::active_kernel::factory::new::<S, _, _>(worker.operation_observer(), move |request| {
            let answer = worker.execution(&mut frame).execute(request);
            KernelOutcome {
                answer,
                rows_in: frame.rows_in,
                output: frame.output,
            }
        })
        .kernel(step)
    }
}

impl<'a, K, D, S: WorkerTablesServicePort + 'a, P, R>
    From<(
        &'a K,
        &'a D,
        &'a mut P,
        &'a mut R,
        &'a mut FileBuffers<S>,
        Option<S::Reader<'a>>,
        KernelRun<'a, S>,
    )> for KernelLoanService<'a, K, D, S, P, R>
{
    fn from(
        (worker, driver, inputs, resources, buffers, primary_reader, run): (
            &'a K,
            &'a D,
            &'a mut P,
            &'a mut R,
            &'a mut FileBuffers<S>,
            Option<S::Reader<'a>>,
            KernelRun<'a, S>,
        ),
    ) -> Self {
        Self {
            worker,
            frame: DispatchFrame {
                driver,
                inputs,
                resources,
                buffers,
                primary_reader,
                run,
            },
        }
    }
}
