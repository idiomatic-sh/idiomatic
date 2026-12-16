// ignore: idiomatic.arch/file-length - KernelsService owns all inherent &self methods using its injected compare and instruments collaborators in one module (clippy::multiple_inherent_impl forbids splitting inherent impls across files)
//! Invoke the selected operator implementation over bound schemas and worker tables.
use super::concepts::kernel_dispatch::interface::KernelDispatchServicePort;
use super::concepts::kernel_execution::interface::KernelExecutionServicePort;
use super::concepts::kernel_inputs::interface::KernelInputsServicePort;
use super::concepts::kernel_projection::interface::KernelProjectionServicePort;
use super::concepts::partner_descent::interface::PartnerDescentServicePort;
use super::concepts::partner_probe::interface::PartnerProbeServicePort;
use super::interface::KernelsServicePort;
use super::schema::{
    PairDescent, PairPartner, PairProbeOutcome, RestrictedSelectFrame, SubgraphDescent,
};
use crate::compare::concepts::binding::interface::BindingServicePort;
use crate::compare::concepts::binding_words::interface::BindingWordsServicePort;
use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use crate::compare::concepts::expression_binding::interface::ExpressionBindingServicePort;
use crate::compare::concepts::kernel_binding::interface::KernelBindingServicePort;
use crate::compare::concepts::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::compare::concepts::scalar_evaluation::interface::ScalarEvaluationServicePort;
use crate::compare::concepts::scalar_selection::interface::ScalarSelectionServicePort;
use crate::compare::concepts::scalar_words::interface::ScalarWordsServicePort;
use crate::compare::interface::CompareServicePort;
use crate::compare::schema::ScalarCell;
use crate::compare::types::FunctionItems;
use crate::compare::types::PredicateOutcome;
use crate::compare::types::Scalar;
use crate::compare::types::{BoundComparison, Function};
use crate::file_run::interface::FileRunServicePort as _;
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use crate::kernels::concepts::axis::interface::AxisServicePort;
use crate::kernels::concepts::axis_binding::interface::AxisBindingServicePort;
use crate::kernels::concepts::axis_binding::schema::AxisRows;
use crate::kernels::concepts::band::interface::BandServicePort;
use crate::kernels::concepts::band::schema::{PairContext, PairPhase};
use crate::kernels::concepts::band_binding::interface::BandBindingServicePort as _;
use crate::kernels::concepts::band_worker::interface::BandWorkerServicePort;
use crate::kernels::concepts::base_kernel::interface::BaseKernelServicePort as _;
use crate::kernels::concepts::execute::interface::ExecuteServicePort as _;
use crate::kernels::concepts::execute::schema::{
    AntiPhase, KernelDispatch, KernelProgress, KernelState, PairProbeState, PrimaryCount, PullKind,
};
use crate::kernels::concepts::execution_binding::interface::ExecutionBindingServicePort;
use crate::kernels::concepts::execution_policies::interface::ExecutionPoliciesServicePort;
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use crate::kernels::concepts::ordered_sets::types::RightAccess;
use crate::kernels::concepts::projection_writer::interface::ProjectionWriterServicePort;
use crate::kernels::concepts::scan_bindings::interface::ScanBindingsServicePort;
use crate::kernels::concepts::select::types::{AccessPath, Admission};
use crate::kernels::concepts::select_uniqueness::{
    schema::BoundProjectionFacts, types::RowDelivery,
};
use crate::kernels::concepts::selection_compiler::interface::SelectionCompilerServicePort;
use crate::kernels::concepts::selection_paths::service::SelectionPathsService;
use crate::operator_catalog::collections::operators::select::types::Multiplicity;
use crate::operator_catalog::concepts::columns::schema::DeclaredFieldIndex;
use crate::operator_catalog::concepts::select_execution::interface::SelectExecutionServicePort as _;
use crate::prepare::types::PreparedProgram;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;
use crate::run::concepts::worker_recipe::interface::WorkerRecipeServicePort as _;
use crate::run::concepts::writer_store::interface::WriterStoreServicePort as _;
use crate::run::types::Publication;
use crate::run_driver::interface::RunDriverServicePort;
use crate::steps::types::NodeAddress;
use instrumentation::MeasurementCount;
use ryo_table::table::types::RowNumber;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;

use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernel_prepare::interface::OperatorShapeServicePort;
use crate::kernels::concepts::axis::schema::TreeDomainCoverage;
use crate::kernels::concepts::axis::service as axis_kernel;
use crate::kernels::concepts::graph_index::interface::GraphIndexServicePort as _;
use crate::kernels::concepts::keyed::factory as keyed;
use crate::kernels::concepts::keyed::interface::KeyedServicePort as _;
use crate::kernels::concepts::keyed::schema::{
    Form, NullKeyPolicy, PairProbePhase, PendingPairFrame, ProbeEligibility, ProbeTarget,
    RestrictedTarget, SelectProbe, SelectedKey,
};
use crate::kernels::concepts::ordered_sets::interface::OrderedSetsServicePort;
use crate::kernels::concepts::ordered_sets_binding::interface::OrderedSetsBindingServicePort;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::kernels::concepts::recipe::types::StepRecipe;
use crate::kernels::concepts::restricted::factory as restricted;
use crate::kernels::concepts::restricted::interface::RestrictedServicePort as _;
use crate::kernels::concepts::select::interface::SelectServicePort;
use crate::kernels::concepts::select::service as select_kernel;
use crate::kernels::concepts::select_kernel::interface::SelectKernelServicePort as _;
use crate::kernels::concepts::select_order::interface::SelectOrderServicePort;
use crate::kernels::concepts::select_uniqueness::interface::SelectUniquenessServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::kernels::concepts::selection_scan::types::SelectSpec;
use crate::kernels::concepts::selection_worker::interface::SelectionWorkerServicePort;
use crate::kernels::concepts::subgraph::interface::SubgraphServicePort as _;
use crate::kernels::concepts::subgraph::schema::{PartitionEntry, SlotAvailability};
use crate::kernels::concepts::subgraph::service as subgraph;
use crate::kernels::schema::SelectScratch;
use crate::kernels::schema::{Destinations, Endpoints};
use crate::kernels::types::Evaluation;
use crate::kernels::types::PreparedStep;
use crate::operands::types::{FileDomain, ProbeMark};
use crate::operator_catalog::collections::operators;
use crate::operator_catalog::collections::operators::select::types::{Candidates, Selection};
use crate::operator_catalog::collections::operators::union::types::UnionSource;
use crate::operator_catalog::concepts::columns::interface::{
    ColumnsServicePort, RowWriteServicePort,
};
use crate::operator_catalog::concepts::columns::schema::WrittenStep;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::ordered_match_groups::interface::OrderedMatchGroupsServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorItems;
use crate::operator_catalog::types::{
    AntijoinArguments, OperatorCall, OperatorName, SelectArguments, SelectedRecipe,
};
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::{BoundNode, Producer, StepScope};
use crate::run::concepts::evaluate::interface::EvaluateServicePort;
use crate::run::concepts::evaluate::service as evaluate;
use crate::run::concepts::frame_accounting::interface::FrameAccountingServicePort as _;
use crate::run::concepts::inputs::interface::InputsServicePort;
use crate::run::concepts::inputs::service as inputs;
use crate::run::concepts::inputs::types::ResolvedInput;
use crate::run::concepts::native_keyed::interface::NativeKeyedServicePort;
use crate::run::concepts::native_keyed::schema::BucketedScan;
use crate::run::concepts::native_keyed::schema::NativePartner;
use crate::run::concepts::native_probe::interface::NativeProbeServicePort as _;
use crate::run::concepts::worker_output::interface::WorkerOutputServicePort as _;
use crate::run::concepts::writers::interface::WritersServicePort as _;
use crate::run::service as run;
use crate::run::types::{NodeRows, NodeTable, RunPhase, TableHandle, WriterSlot};
use crate::steps::types::{PlanNodeId, SourceOrdinal};
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use instrumentation::Instruments;
use operators::base::types::BaseTable;
use operators::interface::{OperatorBindings, OperatorRecipeServicePort, OperatorSelection};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{KeyReach, RowCount};
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::cell::OnceCell;

/// Concrete kernel set shared by all nodes of one graph.
#[derive(Clone, Debug)]
pub(crate) struct KernelsService<
    C,
    I,
    Binder,
    Select,
    Uniqueness,
    Policies,
    Ops = OperatorItems,
    Fns = FunctionItems,
> {
    /// Services retained for every kernel invocation.
    policies: Policies,
    /// Candidate access path selected by the caller.
    select: Select,
    /// Duplicate handling selected by the caller.
    uniqueness: Uniqueness,
    /// Scalar evaluation supplied by the composition root.
    compare: C,
    /// Resolve literals for this worker.
    binder: Binder,
    /// Operator recipes selected with the worker.
    operators: Ops,
    /// Scalar operations bound to the worker's selected instrumentation.
    instruments: I,
    /// Scalar selection supplied by the caller for this worker.
    items: Fns,
}
impl<Policies: ExecutionPoliciesServicePort, C, I, Binder, Select, Uniqueness, Ops, Fns>
    KernelsService<C, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
where
    Ops: Clone,
    Fns: Clone,
    C: ScalarBindingsServicePort<Selection = Fns>,
    I: Instruments,
{
    /// Retain the selected bindings for preparation and execution in the same worker.
    pub(crate) fn new(
        catalog: &impl OperatorSelection<Items = Ops>,
        compare: C,
        binder: Binder,
        instruments: I,
        select: Select,
        uniqueness: Uniqueness,
        policies: Policies,
    ) -> Self {
        let items = compare.selected_functions().clone();
        Self {
            compare,
            binder,
            operators: catalog.selected_operators().clone(),
            select,
            uniqueness,
            policies,
            items,
            instruments,
        }
    }
}

impl<
    Policies,
    Select,
    Uniqueness,
    C,
    I,
    Binder: BindingServicePort,
    Ops: OperatorBindings<OperatorCall>,
    Fns,
> OperatorShapeServicePort<OperatorCall>
    for KernelsService<C, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
{
    fn shape_of(&self, call: &OperatorCall, inputs: &[&Shape]) -> Result<Shape, OperatorFault> {
        self.operators.shape_of(call, inputs)
    }
}

impl<
    Policies,
    Select,
    Uniqueness,
    C,
    I,
    Binder: BindingServicePort,
    Ops: OperatorBindings<OperatorCall>,
    Fns,
> OperatorRecipeServicePort<OperatorCall>
    for KernelsService<C, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
{
    fn bind_item(
        &self,
        call: &OperatorCall,
        inputs: &[&Shape],
        symbols: &mut Dictionary,
    ) -> Result<PreparedStep, OperatorFault> {
        self.bind_selected(self.operators.bind_item(call, inputs)?, symbols)
    }

    fn bind_selected(
        &self,
        selection: SelectedRecipe,
        symbols: &mut Dictionary,
    ) -> Result<PreparedStep, OperatorFault> {
        match selection {
            SelectedRecipe::Ready(step) => Ok(step),
            SelectedRecipe::Rows(shared) => {
                let arguments = shared.as_ref();
                let mut rows = Vec::with_capacity(arguments.rows.len());
                for row in &arguments.rows {
                    if row.cells.len() != arguments.columns.len() {
                        return Err(OperatorFault::LiteralRowWidth);
                    }
                    rows.push(
                        row.cells
                            .iter()
                            .map(|text| {
                                self.binder
                                    .literals()
                                    .intern(symbols, text.as_ref().as_bytes().into())
                            })
                            .collect(),
                    );
                }

                Ok(PreparedStep::from((
                    OperatorName::Rows,
                    BoundOperation::Rows(rows.into()),
                )))
            }
        }
    }
}
impl<Policies, Select, Uniqueness, C, I: Instruments, Binder, Ops, Fns: ScalarSelectionServicePort>
    ObservationServicePort
    for KernelsService<C, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
{
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.instruments
    }
}

impl<
    Policies: ExecutionPoliciesServicePort,
    Store: Tables,
    Select: SelectServicePort,
    Uniqueness: SelectUniquenessServicePort,
    C: CompareServicePort + EvaluationBindingServicePort + Clone + Send + Sync,
    I: Instruments,
    Binder: BindingServicePort,
    Ops: OperatorBindings<OperatorCall> + Clone + Send + Sync,
    Fns: ScalarSelectionServicePort + Clone + Send + Sync,
> KernelsServicePort<Store>
    for KernelsService<C, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
{
    type Selection = <Self as ScalarBindingsServicePort>::Selection;
}

impl<Policies, Select, Uniqueness, C, I, Ops, Fns, Binder: BindingServicePort>
    BindingWordsServicePort
    for KernelsService<C, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
{
    type Words = Binder::Words;
    fn literals(&self) -> &Self::Words {
        self.binder.literals()
    }
}

impl<Policies, Select, Uniqueness, C: CompareServicePort, I, Binder: BindingServicePort, Ops, Fns>
    KernelBindingServicePort
    for KernelsService<C, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
{
    type Comparison = C;
    type Resolver = Binder;
    fn select_resolver(&self) -> &Binder {
        &self.binder
    }
    fn comparison(&self) -> &C {
        &self.compare
    }
}

impl<Policies, Select, Uniqueness, C, I, Binder, Ops, Fns> ScalarBindingsServicePort
    for KernelsService<C, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
{
    type Selection = Fns;
    fn selected_functions(&self) -> &Fns {
        &self.items
    }
}

impl<Policies, Select, Uniqueness, C: CompareServicePort, I, Binder, Ops, Fns>
    ExpressionBindingServicePort
    for KernelsService<C, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
{
    fn bind_expression(
        &self,
        function: Function,
        right: TextBytes<'_>,
    ) -> Result<BoundComparison, OperatorFault> {
        self.compare.bind(function, right)
    }
    fn evaluate_bound(
        &self,
        comparison: &BoundComparison,
        text: TextBytes<'_>,
    ) -> PredicateOutcome {
        self.compare.holds(comparison, text)
    }
}

impl<
    Policies,
    C,
    I: Instruments,
    Binder,
    Select: SelectServicePort,
    Uniqueness: SelectUniquenessServicePort,
    Ops,
    Fns: ScalarSelectionServicePort,
> SelectionCompilerServicePort
    for KernelsService<C, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
{
    fn build_selection(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        shapes: &[&Shape],
        condition: Scalar,
        values: Vec<Scalar>,
        admission: Option<Box<OperatorFault>>,
    ) -> Selection {
        let projection = BoundProjectionFacts {
            program,
            node,
            shapes,
            condition: &condition,
            values: &values,
        };
        let multiplicity = match self.uniqueness.select_multiplicity(projection.into()) {
            RowDelivery::All => Multiplicity::All,
            RowDelivery::Distinct => Multiplicity::Distinct,
        };
        let candidates = self.plan_candidates(&condition, shapes.len().into());
        let state = if admission.is_some() {
            Admission::Deferred
        } else {
            Admission::Admitted
        };
        let candidates = match self.select.build_selection((&candidates).into(), state) {
            AccessPath::Scan => Candidates::All,
            AccessPath::Probe => candidates,
        };
        Selection {
            admission,
            candidates,
            values,
            condition,
            multiplicity,
        }
    }
}

impl<C, I, Binder, Select, Uniqueness, Policies: ExecutionPoliciesServicePort, Ops, Fns>
    AxisBindingServicePort
    for KernelsService<C, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
{
    fn axis<'scan, 'src, 'extra, S, P, W>(
        &'scan self,
        input: &'scan S::Reader<'src>,
        domain: AxisRows<&'scan S::Reader<'extra>>,
        edges: AxisRows<S::Reader<'extra>>,
        inputs: &'scan P,
        writer: &'scan mut W,
    ) -> impl AxisServicePort<'scan> + 'scan
    where
        'src: 'scan,
        'extra: 'scan,
        S: Tables + 'src + 'extra,
        P: PlanInputsServicePort<S>,
        W: RowWriteServicePort,
    {
        self.policies
            .scans()
            .hierarchy()
            .axis::<S, _, _>(input, domain, edges, inputs, writer)
    }
}

impl<C, I, Binder, Select, Uniqueness, Policies: ExecutionPoliciesServicePort, Ops, Fns>
    PairedBindingServicePort
    for KernelsService<C, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
{
    fn paired<'scan, L, R, W, const N: usize>(
        &'scan self,
        left: &'scan L,
        right: &'scan R,
        related: [&'scan R; N],
        writer: &'scan mut W,
    ) -> impl ColumnsServicePort<
        'scan,
        N,
        Left = L,
        Right = R,
        Writer = W,
        Matcher: OrderedMatchGroupsServicePort,
    > + 'scan
    where
        L: TableColumnsServicePort,
        R: TableColumnsServicePort,
        W: RowWriteServicePort,
    {
        self.policies
            .scans()
            .paired_columns()
            .paired(left, right, related, writer)
    }
}
impl<C, I, Binder, Select, Uniqueness, Policies: ExecutionPoliciesServicePort, Ops, Fns>
    OrderedSetsBindingServicePort
    for KernelsService<C, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
{
    fn bind_sets<'scan, 'frame, D, S, P, R>(
        &'scan self,
        frame: &'scan mut Evaluation<'frame, D, S, P, R>,
    ) -> impl OrderedSetsServicePort<'scan, 'frame, S> + 'scan
    where
        S: Tables + 'frame,
        P: PlanInputsServicePort<S>,
        R: FileResourcesServicePort,
    {
        self.policies.scans().sets().bind_sets(frame)
    }
}
impl<C, I, Binder, Select, Uniqueness, Policies: ExecutionPoliciesServicePort, Ops, Fns>
    BandWorkerServicePort for KernelsService<C, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
where
    Self: ObservationServicePort,
{
    fn band<'scan, 'cols, S, E, F>(
        &'scan self,
        inputs: Option<[&'scan S; 2]>,
        ctx: PairContext<'scan, S::Cursor<'cols>>,
        eval: E,
        emit: F,
    ) -> impl BandServicePort + 'scan
    where
        'cols: 'scan,
        S: TableRead + 'cols,
        E: FnMut(&Scalar, &[RowNumber]) -> Result<ScalarCell, OperatorFault> + 'scan,
        F: FnMut([RowNumber; 2], &mut E) -> Result<(), OperatorFault> + 'scan,
    {
        let paths = crate::kernels::concepts::band_paths::factory::new(
            self.operation_observer(),
            inputs,
            ctx,
            eval,
            emit,
        );
        self.policies.scans().selection().bands().bind(paths)
    }
}

impl<C, I, Binder, Select, Uniqueness, Policies: ExecutionPoliciesServicePort, Ops, Fns>
    SelectionWorkerServicePort
    for KernelsService<C, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
where
    Self: ObservationServicePort + EvaluationBindingServicePort,
{
    type Binding = <Policies::Scans as ScanBindingsServicePort>::Selection;
    fn selection(&self) -> &Self::Binding {
        self.policies.scans().selection()
    }
    type Paths<'a, S, W, R>
        = SelectionPathsService<'a, <Self as ObservationServicePort>::Kit, Self, S, W, R>
    where
        Self: 'a,
        S: TableRead + 'a,
        W: ProjectionWriterServicePort + 'a,
        R: FileResourcesServicePort + 'a;
}

impl<C, I, Binder, Select, Uniqueness, Policies: ExecutionPoliciesServicePort, Ops, Fns>
    ExecutionBindingServicePort
    for KernelsService<C, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
where
    Self: ObservationServicePort
        + KernelPrepareServicePort
        + AxisBindingServicePort
        + OrderedSetsBindingServicePort
        + PairedBindingServicePort
        + SelectionWorkerServicePort,
{
    type Writers = Policies::Writers;
    fn writers(&self) -> &Self::Writers {
        self.policies.writers()
    }
    type Unary = <Policies::Scans as ScanBindingsServicePort>::Unary;
    fn unary(&self) -> &Self::Unary {
        self.policies.scans().single_source()
    }

    fn execution<'scope, 'r, D, Store, P, R>(
        &'scope self,
        run: &'scope mut Evaluation<'r, D, Store, P, R>,
    ) -> impl KernelExecutionServicePort<'scope, 'r, Store = Store> + 'scope
    where
        Store: Tables + 'r,
        D: RunDriverServicePort<Store>,
        P: PlanInputsServicePort<Store>,
        R: FileResourcesServicePort,
    {
        crate::kernels::concepts::execution_binding::factory::new(
            self,
            self.policies.evaluator(),
            self.policies.resolver(),
            self.policies.native(),
            self.policies.order(),
            run,
        )
    }
}

/// One outstanding kernel invocation. Suspend and resume keep a single borrow of the live frame.
pub(super) struct KernelExecutionService<
    'scope,
    'r,
    I: Instruments,
    O,
    D,
    Store: Tables,
    P,
    R,
    Eval,
    Resolver,
    Native,
    Order,
> {
    /// Existing recorder shared by every transition.
    kit: &'scope I,
    /// Selected worker capabilities.
    owner: &'scope O,
    /// Publish results into the selected worker scope.
    evaluator: &'scope Eval,
    /// Resolve the current input against the active worker.
    resolver: &'scope Resolver,
    /// Probe native indexes before materializing a partner.
    native: &'scope Native,
    /// Determine driving and probe sides from the live relation set.
    order: &'scope Order,
    /// The exact frame entered by the driver.
    run: &'scope mut Evaluation<'r, D, Store, P, R>,
}
impl<'scope, 'r, I: Instruments, O, D, Store, P, R, Eval, Resolver, Native, Order>
    KernelExecutionService<'scope, 'r, I, O, D, Store, P, R, Eval, Resolver, Native, Order>
where
    Store: Tables,
{
    /// Resolve the backing `Store::Table` for the primary input of a two-source `Select`, if owned or materialized.
    fn primary_table(&self, node: &BoundNode, kept_ord: SourceOrdinal) -> Option<&Store::Table> {
        if let Some(table) = self.run.frame_slots[0].get() {
            return Some(table);
        }
        if let Some(Producer::Node(id)) = node.producers.get(usize::from(kept_ord))
            && let NodeTable::Materialized(table) =
                crate::run::concepts::inputs::service::stored(&self.run.buffers.scratch, *id)
        {
            return Some(table.as_ref());
        }
        None
    }

    /// Return the upstream `PlanNodeId` that must be evaluated before pulling `(owner, ordinal)`,
    /// or `None` if that input is already ready (or is a non-node / lent-relation input).
    fn missing_node(
        &self,
        owner: PlanNodeId,
        ordinal: SourceOrdinal,
    ) -> Result<Option<PlanNodeId>, OperatorFault>
    where
        P: PlanInputsServicePort<Store>,
    {
        let Some(bound) = self
            .run
            .program
            .as_ref()
            .nodes
            .get(NodeAddress::from(owner).0)
        else {
            return Err(OperatorFault::NotRun);
        };
        let Some(&source) = bound.producers.get(usize::from(ordinal)) else {
            return Err(OperatorFault::MissingInput);
        };
        if let Producer::Node(id) = source
            && inputs::lent_relation(
                self.run.program,
                id,
                &self.run.buffers.scratch,
                &self.run.inputs.phase(),
            )
            .is_none()
            && matches!(
                inputs::stored(&self.run.buffers.scratch, id),
                NodeTable::Absent
            )
        {
            Ok(Some(id))
        } else {
            Ok(None)
        }
    }

    /// Find the first unmaterialized upstream node among `ordinals` for `owner`.
    fn first_missing_node(
        &self,
        owner: PlanNodeId,
        ordinals: impl IntoIterator<Item = SourceOrdinal>,
    ) -> Result<Option<PlanNodeId>, OperatorFault>
    where
        P: PlanInputsServicePort<Store>,
    {
        for ordinal in ordinals {
            if let Some(id) = self.missing_node(owner, ordinal)? {
                return Ok(Some(id));
            }
        }
        Ok(None)
    }

    /// Check if any extra input of a standard operator requires an upstream node run before opening readers.
    fn missing_standard_node(&self, node: &BoundNode) -> Result<Option<PlanNodeId>, OperatorFault>
    where
        P: PlanInputsServicePort<Store>,
    {
        let primary_nonempty = self
            .run
            .primary_reader
            .as_ref()
            .is_some_and(|reader| usize::from(reader.rows()) > 0);
        let owner = self.run.node;
        match &node.call {
            OperatorCall::Intersection(args) | OperatorCall::Difference(args) => self.missing_node(
                owner,
                WrittenStep::try_from((&args.written_inputs, args.right))?.ordinal,
            ),
            OperatorCall::AsOf(_) | OperatorCall::OrderedMatch(_) | OperatorCall::OrderedDfs(_) => {
                self.missing_node(owner, 1.into())
            }
            OperatorCall::SubtreeClass(_) if primary_nonempty => {
                self.first_missing_node(owner, [1.into(), 2.into(), 3.into()])
            }
            OperatorCall::Worklist(args) => self.first_missing_node(
                owner,
                [
                    WrittenStep::try_from((&args.written_inputs, args.edges))?.ordinal,
                    WrittenStep::try_from((&args.written_inputs, args.lattice))?.ordinal,
                    WrittenStep::try_from((&args.written_inputs, args.from))?.ordinal,
                ],
            ),
            OperatorCall::Axis(args) if primary_nonempty => {
                let extent = axis_kernel::axis_extent(self.run.program, node, self.run.inputs)?;
                if axis_kernel::is_universal_tree_domain(
                    self.run.program,
                    node,
                    args,
                    self.run.inputs,
                    extent,
                ) == TreeDomainCoverage::Universal
                {
                    Ok(None)
                } else {
                    self.missing_node(owner, 2.into())
                }
            }
            OperatorCall::Base(_)
            | OperatorCall::Rows(_)
            | OperatorCall::Select(_)
            | OperatorCall::Antijoin(_)
            | OperatorCall::Union(_)
            | OperatorCall::SubtreeClass(_)
            | OperatorCall::Axis(_)
            | OperatorCall::Capture(_)
            | OperatorCall::Closure(_)
            | OperatorCall::Cycles(_)
            | OperatorCall::Extend(_)
            | OperatorCall::FitsRendered(_)
            | OperatorCall::Follow(_)
            | OperatorCall::GroupCount(_)
            | OperatorCall::GroupDigest(_)
            | OperatorCall::GroupMax(_)
            | OperatorCall::GroupMin(_)
            | OperatorCall::GroupOrdinal(_)
            | OperatorCall::Order(_)
            | OperatorCall::Prefixes(_)
            | OperatorCall::Project(_)
            | OperatorCall::Rank(_)
            | OperatorCall::RenderSyntax(_)
            | OperatorCall::Replace(_)
            | OperatorCall::SourceMatches(_)
            | OperatorCall::SpanBetween(_)
            | OperatorCall::SpanBounds(_)
            | OperatorCall::Words(_) => Ok(None),
        }
    }

    /// Resolve piece-routing `KeyReach` for the columns probed by `candidates` on cross-file tables.
    fn select_candidate_reaches(
        &self,
        candidates: &Candidates,
        tables: &[Option<&Store::Table>; 2],
    ) -> [KeyReach; 2] {
        match candidates {
            Candidates::Literal { column, .. } | Candidates::Member { column, .. } => [
                tables[0].map_or(KeyReach::EveryPiece, |tbl| {
                    self.run.buffers.store.reach(tbl, *column)
                }),
                KeyReach::EveryPiece,
            ],
            Candidates::Pair { left, right } => [
                tables[0].map_or(KeyReach::EveryPiece, |tbl| {
                    self.run.buffers.store.reach(tbl, *left)
                }),
                tables[1].map_or(KeyReach::EveryPiece, |tbl| {
                    self.run.buffers.store.reach(tbl, *right)
                }),
            ],
            Candidates::All => [KeyReach::EveryPiece; 2],
        }
    }

    /// Keep the exclusive frame and its selected worker together until publication.
    pub(super) fn new(
        kit: &'scope I,
        owner: &'scope O,
        evaluator: &'scope Eval,
        resolver: &'scope Resolver,
        native: &'scope Native,
        order: &'scope Order,
        run: &'scope mut Evaluation<'r, D, Store, P, R>,
    ) -> Self {
        Self {
            kit,
            owner,
            evaluator,
            resolver,
            native,
            order,
            run,
        }
    }
}
impl<'r, I, O, D, Store, P, R, Eval, Resolver, Native, Order> KernelInputsServicePort<'r, Store, I>
    for KernelExecutionService<'_, 'r, I, O, D, Store, P, R, Eval, Resolver, Native, Order>
where
    Eval: EvaluateServicePort,
    Resolver: InputsServicePort,
    Native: NativeKeyedServicePort,
    Order: SelectOrderServicePort,
    I: Instruments,
    O: ObservationServicePort<Kit = I>,
    Store: Tables + 'r,
    P: PlanInputsServicePort<Store>,
    R: FileResourcesServicePort,
{
    fn take_primary(&mut self) -> Result<Store::Reader<'r>, OperatorFault> {
        self.run
            .primary_reader
            .take()
            .ok_or(OperatorFault::MissingInput)
    }

    /// Open an already-materialized or non-node input `(owner, ordinal)` into `slot`.
    fn pull_ready<'t>(
        &mut self,
        owner: PlanNodeId,
        ordinal: SourceOrdinal,
        slot: &'t OnceCell<Store::Table>,
    ) -> Result<Store::Reader<'t>, OperatorFault>
    where
        Store: 't,
    {
        match self
            .resolver
            .resolve_input(self.run, owner, ordinal, slot)?
        {
            ResolvedInput::Ready(reader) => Ok(reader),
            ResolvedInput::Fact(fact) => {
                let reader = if self.run.buffers.scratch.fills.contains(&fact.relation) {
                    inputs::read_filled_fact(self.run.buffers, self.run.inputs, fact, slot)?
                } else {
                    let start = self.kit.enter(crate::run::constants::FILL.into());
                    let filled = inputs::fill_and_read_fact(
                        self.run.buffers,
                        self.run.inputs,
                        self.run.resources,
                        fact,
                        slot,
                    );
                    let rows = filled
                        .as_ref()
                        .map_or(0, |reader| usize::from(reader.rows()));
                    self.kit.leave(
                        start,
                        &[MeasurementCount {
                            name: crate::run::constants::ROWS_OUT.into(),
                            value: u64::try_from(rows).unwrap_or(u64::MAX).into(),
                        }],
                    );
                    filled?
                };
                inputs::count_input(&mut self.run.rows_in, reader.rows());
                Ok(reader)
            }
            ResolvedInput::Node(producer) => {
                inputs::open_node_input(self.run, owner, ordinal, producer, slot)
            }
        }
    }

    /// Pull all `0..handles.len()` already-materialized inputs of `owner` into `handles`.
    fn pull_all<'t>(
        &mut self,
        owner: PlanNodeId,
        handles: &'t [OnceCell<Store::Table>],
    ) -> Result<Vec<Store::Reader<'t>>, OperatorFault>
    where
        Store: 't,
    {
        let mut readers = Vec::with_capacity(handles.len());
        for (ord, slot) in handles.iter().enumerate() {
            readers.push(self.pull_ready(owner, ord.into(), slot)?);
        }
        Ok(readers)
    }

    /// Ensure `run.primary_reader` is open and counted for `(owner, ordinal)`, or request its node.
    fn ensure_primary(
        &mut self,
        owner: PlanNodeId,
        ordinal: SourceOrdinal,
        state: &mut KernelState<'_, Store, I::Start>,
    ) -> Result<Option<PlanNodeId>, OperatorFault> {
        if let Some(reader) = self.run.primary_reader.as_ref() {
            if state.primary_counted == PrimaryCount::Pending {
                inputs::count_input(&mut self.run.rows_in, reader.rows());
                state.primary_counted = PrimaryCount::Counted;
            }
            return Ok(None);
        }
        if let Some(id) = self.missing_node(owner, ordinal)? {
            return Ok(Some(id));
        }
        let slot = &self.run.frame_slots[0];
        self.run.primary_reader = Some(self.pull_ready(owner, ordinal, slot)?);
        state.primary_counted = PrimaryCount::Counted;
        Ok(None)
    }

    /// Ensure a non-empty primary input, returning `Some(NeedNode | Done)` if suspended or empty.
    fn ensure_nonempty_primary(
        &mut self,
        owner: PlanNodeId,
        ordinal: SourceOrdinal,
        state: &mut KernelState<'_, Store, I::Start>,
    ) -> Result<Option<KernelProgress>, OperatorFault> {
        if let Some(id) = self.ensure_primary(owner, ordinal, state)? {
            return Ok(Some(KernelProgress::NeedNode(id)));
        }
        if self
            .run
            .primary_reader
            .as_ref()
            .is_some_and(|reader| usize::from(reader.rows()) == 0)
        {
            self.run.output = NodeTable::Empty;
            return Ok(Some(KernelProgress::Done));
        }
        Ok(None)
    }

    /// Close any open antijoin probe span stored in `state`.
    fn leave_probe(&mut self, state: &mut KernelState<'_, Store, I::Start>) {
        if let Some(span) = state.probe_span.take() {
            self.kit.leave(span, &[]);
        }
    }
}
impl<'r, I, O, D, Store, P, R, Eval, Resolver, Native, Order> KernelProjectionServicePort<Store>
    for KernelExecutionService<'_, 'r, I, O, D, Store, P, R, Eval, Resolver, Native, Order>
where
    Eval: EvaluateServicePort,
    Resolver: InputsServicePort,
    Native: NativeKeyedServicePort,
    Order: SelectOrderServicePort,
    I: Instruments,
    O: ObservationServicePort<Kit = I>
        + KernelPrepareServicePort
        + SelectionWorkerServicePort
        + ExecutionBindingServicePort,
    Store: Tables + 'r,
    P: PlanInputsServicePort<Store>,
    R: FileResourcesServicePort,
{
    /// Run a restricted select for keyed antijoin probing over already-opened source readers.
    fn finish_restricted_select(
        &mut self,
        probe: SelectProbe<'_, Store>,
        readers: &[Store::Reader<'_>],
        handles: &[OnceCell<Store::Table>],
    ) -> Result<Option<Store::Table>, OperatorFault> {
        let SelectProbe {
            id,
            node,
            selection_key,
            keys,
        } = probe;
        let term = selection_key.term;
        // Use the existing readers to decide whether gathering can shrink this selection.
        let source = usize::from(term.source);
        let source_rows = readers
            .iter()
            .map(|reader| usize::from(reader.rows()))
            .min()
            .ok_or(OperatorFault::MissingInput)?;
        if source_rows != 0 && keys.len() >= source_rows {
            return Ok(None);
        }
        let selected = readers.get(source).ok_or(OperatorFault::MissingInput)?;
        let shape = node
            .source_shapes
            .get(source)
            .ok_or(OperatorFault::MissingInput)?;
        let buffers = &mut *self.run.buffers;
        let filtered =
            buffers
                .store
                .gather_keys(&mut buffers.scratch, shape, selected, term.column, keys)?;
        // Preparation and projection can both fail after gathering. Return the
        // private table to this worker on every result, including early errors.
        let result = (|| {
            let bound = evaluate::bound_node(self.run.program, id)?;
            let step =
                if let Some(found) = buffers.store.cached_recipe(&mut buffers.scratch, id, bound) {
                    found
                } else {
                    let shapes = bound.source_shapes.iter().collect::<Vec<_>>();
                    let built = self.owner.prepare(
                        self.run.program,
                        id,
                        &shapes,
                        self.run.inputs.kind_words(),
                        self.run.resources.symbols(),
                    )?;
                    buffers
                        .store
                        .store_recipe(&mut buffers.scratch, id, bound, built)?
                };
            let BoundOperation::Select(selection) = &step.as_ref().as_ref().data else {
                return Err(OperatorFault::WrongOperation);
            };
            let state = &mut buffers.scratch;
            let slot_res = state
                .prepared
                .get(&id)
                .and_then(|slot| state.prepared_shapes.get(slot.0))
                .ok_or(OperatorFault::NotRun);
            match slot_res {
                Ok(prepared) => {
                    let mut next_readers = Vec::with_capacity(handles.len());
                    for (index, slot) in handles.iter().enumerate() {
                        let table = if index == source {
                            Some(&filtered)
                        } else {
                            slot.get()
                        };
                        if let Some(input) = table {
                            next_readers.push(buffers.store.read(input));
                        }
                    }
                    let mut out =
                        self.owner
                            .writers()
                            .output(&mut buffers.store, prepared, 0.into());
                    let scratch = SelectScratch {
                        seen: &mut state.projected,
                        answers: &mut state.answers,
                    };
                    let paths = O::Paths::from((
                        self.owner,
                        next_readers.as_slice(),
                        self.run.resources,
                        &mut out,
                        scratch,
                    ));
                    let outcome = <O::Binding as SelectionBindingServicePort>::Scan::from((
                        self.owner.selection(),
                        paths,
                    ))
                    .select_rows(SelectSpec {
                        select: selection,
                        args: selection_key.arguments,
                        bucketed: [None, None],
                        phase: PairPhase::SingleFile,
                        reaches: [KeyReach::EveryPiece; 2],
                    });
                    out.finish_lazy_table(outcome)
                }
                Err(fault) => Err(fault),
            }
        })();
        buffers.store.release(filtered);
        result.map(Some)
    }

    /// Write and publish a select result over opened `sources`, timing any probed band.
    fn finish_select_readers(
        &mut self,
        select: &Selection,
        args: &SelectArguments,
        sources: &[Store::Reader<'_>],
        bucketed: [Option<ColumnNumber>; 2],
        reaches: [KeyReach; 2],
    ) -> Result<KernelProgress, OperatorFault> {
        let phase = match self.run.inputs.phase() {
            RunPhase::File(_) => {
                if evaluate::bound_node(self.run.program, self.run.node)
                    .is_ok_and(|bound| bound.profile.file_domain == FileDomain::SingleFileClean)
                {
                    PairPhase::SingleFileClean
                } else {
                    PairPhase::SingleFile
                }
            }
            RunPhase::AfterLastFile(_) => PairPhase::CrossFile,
        };
        let band = matches!(args.probe, ProbeMark::Probed(_)).then(|| {
            self.kit
                .enter(crate::kernels::constants::SELECT_BAND.into())
        });
        let result = {
            let state = &mut self.run.buffers.scratch;
            let &slot = state
                .prepared
                .get(&self.run.node)
                .ok_or(OperatorFault::NotRun)?;
            let Some(prepared) = state.prepared_shapes.get(slot.0) else {
                return Err(OperatorFault::NotRun);
            };
            let mut out =
                self.owner
                    .writers()
                    .output(&mut self.run.buffers.store, prepared, 0.into());
            let scratch = SelectScratch {
                seen: &mut state.projected,
                answers: &mut state.answers,
            };
            let paths =
                O::Paths::from((self.owner, sources, self.run.resources, &mut out, scratch));
            let answer = <O::Binding as SelectionBindingServicePort>::Scan::from((
                self.owner.selection(),
                paths,
            ))
            .select_rows(SelectSpec {
                select,
                args,
                bucketed,
                phase,
                reaches,
            });
            if let Some(start) = band {
                self.kit.leave(start, &[]);
            }
            out.finish_lazy(answer)?.into()
        };
        run::publish_optional(self.run, result);
        Ok(KernelProgress::Done)
    }
}
impl<'r, I, O, D, Store, P, R, Eval, Resolver, Native, Order> PartnerDescentServicePort<'r, Store>
    for KernelExecutionService<'_, 'r, I, O, D, Store, P, R, Eval, Resolver, Native, Order>
where
    Eval: EvaluateServicePort,
    Resolver: InputsServicePort,
    Native: NativeKeyedServicePort,
    Order: SelectOrderServicePort,
    I: Instruments,
    O: ObservationServicePort<Kit = I>
        + KernelPrepareServicePort
        + ExecutionBindingServicePort
        + OrderedSetsBindingServicePort
        + PairedBindingServicePort
        + SelectionWorkerServicePort,
    Store: Tables + 'r,
    P: PlanInputsServicePort<Store>,
    R: FileResourcesServicePort,
{
    /// Descend one `Form::Anti` node during two-source `Select` keyed partner restriction.
    fn descend_pair_anti(
        &mut self,
        probe: &mut PairProbeState<'r, Store>,
        descent: PairDescent<'r, Store>,
        anti_args: &'r AntijoinArguments,
    ) -> Result<Option<PlanNodeId>, OperatorFault> {
        let PairDescent {
            target_id,
            target_node,
            target_col,
            keys,
            policy,
        } = descent;
        if let Some(missing) = self.missing_node(target_id, 0.into())? {
            probe.phase = Some(PairProbePhase::Descend {
                target_id,
                target_col,
                keys,
                policy,
            });
            return Ok(Some(missing));
        }
        let left_slot = OnceCell::new();
        let left_reader = self.pull_ready(target_id, 0.into(), &left_slot)?;
        let source_rows = usize::from(left_reader.rows());
        if source_rows != 0 && (source_rows < 128 || keys.len().saturating_mul(4) >= source_rows) {
            probe.phase = Some(PairProbePhase::Unwind { current: None });
            return Ok(None);
        }
        let Some(left_shape) = target_node.source_shapes.first() else {
            return Err(OperatorFault::MissingInput);
        };
        let filtered_left = self.run.buffers.store.gather_keys_ordered(
            &mut self.run.buffers.scratch,
            left_shape,
            &left_reader,
            target_col,
            keys,
            policy,
        )?;
        let filtered_rows = self.run.buffers.store.read(&filtered_left).rows();
        if usize::from(filtered_rows) == 0 {
            self.run
                .buffers
                .store
                .count_run(&mut self.run.buffers.scratch, target_id);
            probe.phase = Some(PairProbePhase::Unwind {
                current: Some(filtered_left),
            });
            return Ok(None);
        }
        let next_descend = if let (
            Some(left_name),
            Some(right_name),
            Some(Producer::Node(right_id)),
            Some(right_shape),
        ) = (
            anti_args.left_on.first(),
            anti_args.right_on.first(),
            target_node.producers.get(1),
            target_node.source_shapes.get(1),
        ) {
            let left_on = ColumnNumber::try_from(DeclaredFieldIndex(left_shape, left_name))?;
            let right_on = ColumnNumber::try_from(DeclaredFieldIndex(right_shape, right_name))?;
            (keyed::new(self.kit, self.run.buffers).pair_probe_eligibility(
                self.run.program,
                &self.run.inputs.phase(),
                *right_id,
                right_on,
                filtered_rows,
            )? == ProbeEligibility::Eligible)
                .then(|| {
                    let next_keys = self.run.buffers.store.each_key(&filtered_left, left_on);
                    (*right_id, right_on, next_keys)
                })
        } else {
            None
        };
        probe.stack.push(PendingPairFrame::Anti {
            id: target_id,
            node: target_node,
            args: anti_args,
            filtered_left,
        });
        probe.phase = Some(match next_descend {
            Some((next_id, next_col, next_keys)) => PairProbePhase::Descend {
                target_id: next_id,
                target_col: next_col,
                keys: next_keys,
                policy: NullKeyPolicy::KeepNull,
            },
            None => PairProbePhase::Unwind { current: None },
        });
        Ok(None)
    }

    /// Descend one two-source `Form::Select` node during `Select` keyed partner restriction.
    fn descend_pair_select(
        &mut self,
        probe: &mut PairProbeState<'r, Store>,
        descent: PairDescent<'r, Store>,
        sel_key: SelectedKey<'r>,
    ) -> Result<Option<PlanNodeId>, OperatorFault> {
        let PairDescent {
            target_id,
            target_node,
            target_col,
            keys,
            policy,
        } = descent;
        let keyed_ord = sel_key.term.source;
        let other_ord = self.order.kept_ordinal(keyed_ord);
        if let Some(missing) = self.missing_node(target_id, keyed_ord)? {
            probe.phase = Some(PairProbePhase::Descend {
                target_id,
                target_col,
                keys,
                policy,
            });
            return Ok(Some(missing));
        }
        let keyed_slot = OnceCell::new();
        let keyed_reader = self.pull_ready(target_id, keyed_ord, &keyed_slot)?;
        let source_rows = usize::from(keyed_reader.rows());
        if source_rows != 0 && (source_rows < 128 || keys.len().saturating_mul(4) >= source_rows) {
            probe.phase = Some(PairProbePhase::Unwind { current: None });
            return Ok(None);
        }
        let Some(keyed_shape) = target_node.source_shapes.get(usize::from(keyed_ord)) else {
            return Err(OperatorFault::MissingInput);
        };
        let filtered_source = self.run.buffers.store.gather_keys_ordered(
            &mut self.run.buffers.scratch,
            keyed_shape,
            &keyed_reader,
            sel_key.term.column,
            keys,
            policy,
        )?;
        let filtered_rows = self.run.buffers.store.read(&filtered_source).rows();
        if usize::from(filtered_rows) == 0 {
            self.run.buffers.store.release(filtered_source);
            self.run
                .buffers
                .store
                .count_run(&mut self.run.buffers.scratch, target_id);
            let empty = restricted::new(self.kit, self.owner, self.run.buffers, &[])
                .empty_table_of(target_id, &target_node.shape)?;
            probe.phase = Some(PairProbePhase::Unwind {
                current: Some(empty),
            });
            return Ok(None);
        }
        let eq_next = if let (Some(step), Some(Producer::Node(other_id))) = (
            target_node.binding.as_ref(),
            target_node.producers.get(usize::from(other_ord)),
        ) && let BoundOperation::Select(inner_sel) = &step.as_ref().as_ref().data
            && let Some(eq_cols) = keyed::new(self.kit, self.run.buffers).pair_equijoin_columns(
                inner_sel,
                other_ord,
                &target_node.source_shapes,
            )
            && keyed::new(self.kit, self.run.buffers).pair_probe_eligibility(
                self.run.program,
                &self.run.inputs.phase(),
                *other_id,
                eq_cols.partner,
                filtered_rows,
            )? == ProbeEligibility::Eligible
        {
            let next_keys = self
                .run
                .buffers
                .store
                .each_key(&filtered_source, eq_cols.kept);
            Some((*other_id, eq_cols.partner, next_keys))
        } else {
            None
        };
        probe.stack.push(PendingPairFrame::Select {
            id: target_id,
            node: target_node,
            args: sel_key.arguments,
            other_source: other_ord,
            filtered_source,
        });
        probe.phase = Some(match eq_next {
            Some((next_id, next_col, next_keys)) => PairProbePhase::Descend {
                target_id: next_id,
                target_col: next_col,
                keys: next_keys,
                policy: NullKeyPolicy::SkipNull,
            },
            None => PairProbePhase::Unwind { current: None },
        });
        Ok(None)
    }

    /// Execute one restricted derived two-source select frame into a temporary owned table.
    fn run_restricted_pair_table<'t>(
        &mut self,
        frame: RestrictedSelectFrame<'_>,
        spec: SelectSpec<'_>,
        filtered_source: &'t Store::Table,
        other_read: Store::Reader<'t>,
    ) -> Result<Store::Table, OperatorFault>
    where
        Store: 't,
    {
        let st = &mut self.run.buffers.scratch;
        let slot = self.run.buffers.store.ensure_output_slot(
            st,
            WriterSlot::Output(frame.id),
            &frame.node.shape,
        );
        let Some(prepared) = st.prepared_shapes.get(slot.0) else {
            return Err(OperatorFault::NotRun);
        };
        let filtered_read = self.run.buffers.store.read(filtered_source);
        let readers = self
            .order
            .order_pair_readers(frame.other_source, filtered_read, other_read);
        let mut out = self
            .owner
            .writers()
            .output(&mut self.run.buffers.store, prepared, 0.into());
        let scratch = SelectScratch {
            seen: &mut st.projected,
            answers: &mut st.answers,
        };
        let paths = O::Paths::from((
            self.owner,
            readers.as_slice(),
            self.run.resources,
            &mut out,
            scratch,
        ));
        let outcome = <O::Binding as SelectionBindingServicePort>::Scan::from((
            self.owner.selection(),
            paths,
        ))
        .select_rows(spec);
        out.finish_lazy_table(outcome)
    }

    /// Unwind one `PendingPairFrame::Anti` frame, releasing its owned restricted tables.
    fn unwind_pair_anti(
        &mut self,
        id: PlanNodeId,
        node: &BoundNode,
        args: &AntijoinArguments,
        filtered_left: Store::Table,
        current: Option<Store::Table>,
    ) -> Result<Store::Table, OperatorFault> {
        let next = if let Some(right_owned) = current {
            let out = {
                let right_read = self.run.buffers.store.read(&right_owned);
                restricted::new(self.kit, self.owner, self.run.buffers, &[right_read])
                    .finish_restricted_anti(
                        id,
                        node,
                        args,
                        &filtered_left,
                        node.profile.file_domain,
                    )
            };
            self.run.buffers.store.release(right_owned);
            out
        } else {
            let slot = OnceCell::new();
            match self.pull_ready(id, 1.into(), &slot) {
                Ok(fallback) => {
                    restricted::new(self.kit, self.owner, self.run.buffers, &[fallback])
                        .finish_restricted_anti(
                            id,
                            node,
                            args,
                            &filtered_left,
                            node.profile.file_domain,
                        )
                }
                Err(fault) => Err(fault),
            }
        };
        self.run.buffers.store.release(filtered_left);
        let table = next?;
        self.run
            .buffers
            .store
            .count_run(&mut self.run.buffers.scratch, id);
        Ok(table)
    }

    /// Unwind one `PendingPairFrame::Select` frame, releasing its owned restricted tables.
    fn unwind_pair_select(
        &mut self,
        frame: RestrictedSelectFrame<'_>,
        filtered_source: Store::Table,
        current: Option<Store::Table>,
    ) -> Result<Store::Table, OperatorFault> {
        let step_result = if let Some(found) = self.run.buffers.store.cached_recipe(
            &mut self.run.buffers.scratch,
            frame.id,
            frame.node,
        ) {
            Ok(found)
        } else {
            let shapes = frame.node.source_shapes.iter().collect::<Vec<_>>();
            self.owner
                .prepare(
                    self.run.program,
                    frame.id,
                    &shapes,
                    self.run.inputs.kind_words(),
                    self.run.resources.symbols(),
                )
                .and_then(|built| {
                    self.run.buffers.store.store_recipe(
                        &mut self.run.buffers.scratch,
                        frame.id,
                        frame.node,
                        built,
                    )
                })
        };
        let phase = if frame.node.profile.file_domain == FileDomain::SingleFileClean {
            PairPhase::SingleFileClean
        } else {
            PairPhase::SingleFile
        };
        let result = step_result.and_then(|step| {
            let BoundOperation::Select(selection) = &step.as_ref().as_ref().data else {
                return Err(OperatorFault::WrongOperation);
            };
            let spec = SelectSpec {
                select: selection,
                args: frame.args,
                bucketed: [None, None],
                phase,
                reaches: [KeyReach::EveryPiece; 2],
            };
            if let Some(other_owned) = current.as_ref() {
                let other_read = self.run.buffers.store.read(other_owned);
                self.run_restricted_pair_table(frame, spec, &filtered_source, other_read)
            } else {
                let slot = OnceCell::new();
                let other_read = self.pull_ready(frame.id, frame.other_source, &slot)?;
                self.run_restricted_pair_table(frame, spec, &filtered_source, other_read)
            }
        });
        if let Some(other_owned) = current {
            self.run.buffers.store.release(other_owned);
        }
        self.run.buffers.store.release(filtered_source);
        let table = result?;
        self.run
            .buffers
            .store
            .count_run(&mut self.run.buffers.scratch, frame.id);
        Ok(table)
    }

    /// Unwind one top frame of `probe.stack`, returning `NeedNode` if a fallback input is absent.
    fn unwind_one_pair_frame(
        &mut self,
        probe: &mut PairProbeState<'r, Store>,
        current: Option<Store::Table>,
    ) -> Result<Option<PairProbeOutcome<Store::Table>>, OperatorFault> {
        match probe.stack.last() {
            Some(PendingPairFrame::Anti { id: frame_id, .. }) => {
                let missing_id = *frame_id;
                if current.is_none()
                    && let Some(missing) = self.missing_node(missing_id, 1.into())?
                {
                    probe.phase = Some(PairProbePhase::Unwind { current });
                    return Ok(Some(PairProbeOutcome::NeedNode(missing)));
                }
                let Some(PendingPairFrame::Anti {
                    id,
                    node,
                    args,
                    filtered_left,
                }) = probe.stack.pop()
                else {
                    return Err(OperatorFault::NotRun);
                };
                let table = self.unwind_pair_anti(id, node, args, filtered_left, current)?;
                probe.phase = Some(PairProbePhase::Unwind {
                    current: Some(table),
                });
                Ok(None)
            }
            Some(PendingPairFrame::Select {
                id: frame_id,
                other_source: frame_other,
                ..
            }) => {
                let (missing_id, missing_ord) = (*frame_id, *frame_other);
                if current.is_none()
                    && let Some(missing) = self.missing_node(missing_id, missing_ord)?
                {
                    probe.phase = Some(PairProbePhase::Unwind { current });
                    return Ok(Some(PairProbeOutcome::NeedNode(missing)));
                }
                let Some(PendingPairFrame::Select {
                    id,
                    node,
                    args,
                    other_source,
                    filtered_source,
                }) = probe.stack.pop()
                else {
                    return Err(OperatorFault::NotRun);
                };
                let frame = RestrictedSelectFrame {
                    id,
                    node,
                    args,
                    other_source,
                };
                let table = self.unwind_pair_select(frame, filtered_source, current)?;
                probe.phase = Some(PairProbePhase::Unwind {
                    current: Some(table),
                });
                Ok(None)
            }
            None => Ok(Some(match current {
                Some(owned) => PairProbeOutcome::Restricted(owned),
                None => PairProbeOutcome::Fallback,
            })),
        }
    }
}
impl<'r, I, O, D, Store, P, R, Eval, Resolver, Native, Order> PartnerProbeServicePort<'r, Store, I>
    for KernelExecutionService<'_, 'r, I, O, D, Store, P, R, Eval, Resolver, Native, Order>
where
    Eval: EvaluateServicePort,
    Resolver: InputsServicePort,
    Native: NativeKeyedServicePort,
    Order: SelectOrderServicePort,
    I: Instruments,
    O: ObservationServicePort<Kit = I>
        + KernelPrepareServicePort
        + ExecutionBindingServicePort
        + OrderedSetsBindingServicePort
        + PairedBindingServicePort
        + SelectionWorkerServicePort,
    Store: Tables + 'r,
    P: PlanInputsServicePort<Store>,
    R: FileResourcesServicePort,
{
    /// Execute the restricted boundary `Select` of a closed partition-keyed subgraph.
    fn run_partition_entry_select(
        &mut self,
        entry: &PartitionEntry<'_>,
        filtered_source: &Store::Table,
    ) -> Result<Option<Store::Table>, OperatorFault> {
        let step = if let Some(found) = self.run.buffers.store.cached_recipe(
            &mut self.run.buffers.scratch,
            entry.entry_id,
            entry.entry_node,
        ) {
            found
        } else {
            let shapes = entry.entry_node.source_shapes.iter().collect::<Vec<_>>();
            let built = self.owner.prepare(
                self.run.program,
                entry.entry_id,
                &shapes,
                self.run.inputs.kind_words(),
                self.run.resources.symbols(),
            )?;
            self.run.buffers.store.store_recipe(
                &mut self.run.buffers.scratch,
                entry.entry_id,
                entry.entry_node,
                built,
            )?
        };
        let BoundOperation::Select(selection) = &step.as_ref().as_ref().data else {
            return Err(OperatorFault::WrongOperation);
        };
        let spec = SelectSpec {
            select: selection,
            args: entry.entry_args,
            bucketed: [None, None],
            phase: PairPhase::SingleFileClean,
            reaches: [KeyReach::EveryPiece; 2],
        };
        if entry.entry_node.producers.len() == 2 {
            let other_source = self.order.kept_ordinal(entry.keyed_source);
            let other_slot = OnceCell::new();
            let other_read = self.pull_ready(entry.entry_id, other_source, &other_slot)?;
            let frame = RestrictedSelectFrame {
                id: entry.entry_id,
                node: entry.entry_node,
                args: entry.entry_args,
                other_source,
            };
            self.run_restricted_pair_table(frame, spec, filtered_source, other_read)
                .map(Some)
        } else {
            let st = &mut self.run.buffers.scratch;
            let slot = self.run.buffers.store.ensure_output_slot(
                st,
                WriterSlot::Output(entry.entry_id),
                &entry.entry_node.shape,
            );
            let Some(prepared) = st.prepared_shapes.get(slot.0) else {
                return Err(OperatorFault::NotRun);
            };
            let filtered_read = self.run.buffers.store.read(filtered_source);
            let mut out =
                self.owner
                    .writers()
                    .output(&mut self.run.buffers.store, prepared, 0.into());
            let scratch = SelectScratch {
                seen: &mut st.projected,
                answers: &mut st.answers,
            };
            let paths = O::Paths::from((
                self.owner,
                std::slice::from_ref(&filtered_read),
                self.run.resources,
                &mut out,
                scratch,
            ));
            let outcome = <O::Binding as SelectionBindingServicePort>::Scan::from((
                self.owner.selection(),
                paths,
            ))
            .select_rows(spec);
            out.finish_lazy(outcome).map(Into::into)
        }
    }

    /// Restrict and install the boundary `Select` entry of a closed partition-keyed subgraph.
    fn descend_partition_subgraph(
        &mut self,
        probe: &mut PairProbeState<'r, Store>,
        descent: SubgraphDescent<Store>,
        entry: PartitionEntry<'r>,
    ) -> Result<Option<PlanNodeId>, OperatorFault> {
        let SubgraphDescent {
            target_id,
            target_col,
            keys,
            policy,
        } = descent;
        for ext_id in entry.external_nodes {
            if matches!(self.run.buffers.rows(*ext_id), NodeRows::Absent) {
                probe.phase = Some(PairProbePhase::Descend {
                    target_id,
                    target_col,
                    keys,
                    policy,
                });
                return Ok(Some(*ext_id));
            }
        }
        if subgraph::subgraph_slots_availability(self.run.buffers, entry.subgraph_nodes)
            != SlotAvailability::Vacant
        {
            probe.phase = Some(PairProbePhase::Unwind { current: None });
            return Ok(None);
        }
        let keyed_slot = OnceCell::new();
        let keyed_reader = self.pull_ready(entry.entry_id, entry.keyed_source, &keyed_slot)?;
        let filtered_source = match self.owner.restrict_source(
            self.run.buffers,
            &entry,
            &keyed_reader,
            keys,
            policy,
        )? {
            NodeTable::Absent => {
                probe.phase = Some(PairProbePhase::Unwind { current: None });
                return Ok(None);
            }
            NodeTable::Materialized(table) => table,
            NodeTable::Empty => {
                self.evaluator.install(
                    self.run.buffers,
                    entry.entry_id,
                    Publication(NodeTable::Empty),
                    StepScope::PerFile,
                );
                self.run
                    .buffers
                    .store
                    .count_run(&mut self.run.buffers.scratch, entry.entry_id);
                probe.phase = Some(PairProbePhase::RunSubgraph {
                    target_id,
                    subgraph_nodes: entry.subgraph_nodes,
                });
                return Ok(Some(target_id));
            }
        };
        let built_table = self.run_partition_entry_select(&entry, &filtered_source);
        self.run.buffers.store.release(filtered_source);
        let installed = match built_table? {
            None => NodeTable::Empty,
            Some(table) => {
                if usize::from(self.run.buffers.store.read(&table).rows()) == 0 {
                    self.run.buffers.store.release(table);
                    NodeTable::Empty
                } else {
                    NodeTable::Materialized(TableHandle::Owned(table))
                }
            }
        };
        self.evaluator.install(
            self.run.buffers,
            entry.entry_id,
            Publication(installed),
            StepScope::PerFile,
        );
        self.run
            .buffers
            .store
            .count_run(&mut self.run.buffers.scratch, entry.entry_id);
        probe.phase = Some(PairProbePhase::RunSubgraph {
            target_id,
            subgraph_nodes: entry.subgraph_nodes,
        });
        Ok(Some(target_id))
    }

    /// Advance iterative keyed partner restriction for a two-source `Call::Select`.
    #[cold]
    #[inline(never)]
    fn advance_pair_probe(
        &mut self,
        probe: &mut PairProbeState<'r, Store>,
    ) -> Result<PairProbeOutcome<Store::Table>, OperatorFault> {
        loop {
            match probe.phase.take() {
                Some(PairProbePhase::Descend {
                    target_id,
                    target_col,
                    keys,
                    policy,
                }) => {
                    if probe.stack.len() >= 8 {
                        probe.phase = Some(PairProbePhase::Unwind { current: None });
                        continue;
                    }
                    let key_rows = RowCount::from(keys.len());
                    let Some(target) = keyed::new(self.kit, self.run.buffers).pair_probe_target(
                        self.run.program,
                        &self.run.inputs.phase(),
                        target_id,
                        target_col,
                        key_rows,
                    )?
                    else {
                        if let Some(entry) =
                            crate::kernels::concepts::subgraph::service::lookup_partition_subgraph_entry(
                                self.run.program,
                                self.run.buffers,
                                &self.run.inputs.phase(),
                                target_id,
                                target_col,
                                key_rows,
                            )
                        {
                            let sub = SubgraphDescent {
                                target_id,
                                target_col,
                                keys,
                                policy,
                            };
                            if let Some(missing) =
                                self.descend_partition_subgraph(probe, sub, entry)?
                            {
                                return Ok(PairProbeOutcome::NeedNode(missing));
                            }
                            continue;
                        }
                        probe.phase = Some(PairProbePhase::Unwind { current: None });
                        continue;
                    };
                    let descent = PairDescent {
                        target_id: target.id,
                        target_node: target.node,
                        target_col,
                        keys,
                        policy,
                    };
                    let suspended = match target.form {
                        Form::Anti(anti_args) => {
                            self.descend_pair_anti(probe, descent, anti_args)?
                        }
                        Form::Select(sel_key) => {
                            self.descend_pair_select(probe, descent, sel_key)?
                        }
                        Form::Union(_) => {
                            probe.phase = Some(PairProbePhase::Unwind { current: None });
                            None
                        }
                    };
                    if let Some(missing) = suspended {
                        return Ok(PairProbeOutcome::NeedNode(missing));
                    }
                }
                Some(PairProbePhase::RunSubgraph {
                    target_id,
                    subgraph_nodes,
                }) => {
                    let buffers = &mut *self.run.buffers;
                    let owned = match buffers.table(target_id) {
                        NodeTable::Materialized(tbl) => Some(tbl),
                        NodeTable::Empty => {
                            let shape = &evaluate::bound_node(self.run.program, target_id)?.shape;
                            Some(
                                restricted::new(self.kit, self.owner, buffers, &[])
                                    .empty_table_of(target_id, shape)?,
                            )
                        }
                        NodeTable::Absent => None,
                    };
                    buffers
                        .store
                        .clear_temporary_subgraph(&mut buffers.scratch, subgraph_nodes);
                    probe.phase = Some(PairProbePhase::Unwind { current: owned });
                }
                Some(PairProbePhase::Unwind { current }) => {
                    if let Some(outcome) = self.unwind_one_pair_frame(probe, current)? {
                        return Ok(outcome);
                    }
                }
                None => return Ok(PairProbeOutcome::Fallback),
            }
        }
    }

    /// Attempt or resume keyed restriction of a derived partner node for a two-source `Select`.
    #[cold]
    #[inline(never)]
    fn try_select_pair_probe(
        &mut self,
        node: &'r BoundNode,
        select: &Selection,
        partner: SourceOrdinal,
        kept_ord: SourceOrdinal,
        state: &mut KernelState<'r, Store, I::Start>,
    ) -> Result<PairProbeOutcome<Store::Table>, OperatorFault> {
        if let Some(probe) = state.pair_probe.as_deref_mut() {
            let outcome = self.advance_pair_probe(probe)?;
            if !matches!(outcome, PairProbeOutcome::NeedNode(_)) {
                state.pair_probe = None;
            }
            return Ok(outcome);
        }
        let Some(Producer::Node(partner_id)) = node.producers.get(usize::from(partner)) else {
            return Ok(PairProbeOutcome::Fallback);
        };
        if !matches!(self.run.buffers.rows(*partner_id), NodeRows::Absent) {
            return Ok(PairProbeOutcome::Fallback);
        }
        let Some(eq_cols) = keyed::new(self.kit, self.run.buffers).pair_equijoin_columns(
            select,
            partner,
            &node.source_shapes,
        ) else {
            return Ok(PairProbeOutcome::Fallback);
        };
        let Some(kept_table) = self.primary_table(node, kept_ord) else {
            return Ok(PairProbeOutcome::Fallback);
        };
        let kept_rows = self.run.buffers.store.read(kept_table).rows();
        if keyed::new(self.kit, self.run.buffers).pair_probe_eligibility(
            self.run.program,
            &self.run.inputs.phase(),
            *partner_id,
            eq_cols.partner,
            kept_rows,
        )? != ProbeEligibility::Eligible
        {
            return Ok(PairProbeOutcome::Fallback);
        }
        let keys = self.run.buffers.store.each_key(kept_table, eq_cols.kept);
        let probe = state.pair_probe.insert(Box::new(PairProbeState {
            phase: Some(PairProbePhase::Descend {
                target_id: *partner_id,
                target_col: eq_cols.partner,
                keys,
                policy: NullKeyPolicy::SkipNull,
            }),
            stack: Vec::new(),
        }));
        let outcome = self.advance_pair_probe(probe)?;
        if !matches!(outcome, PairProbeOutcome::NeedNode(_)) {
            state.pair_probe = None;
        }
        Ok(outcome)
    }

    /// Resolve the non-native pair partner reader via bucket scan, heavy partition probe, or pull.
    fn resolve_pair_partner(
        &mut self,
        node: &'r BoundNode,
        select: &Selection,
        partner: SourceOrdinal,
        kept: &Store::Reader<'r>,
        state: &mut KernelState<'r, Store, I::Start>,
    ) -> Result<PairPartner<'r, Store>, OperatorFault> {
        let kept_ord = self.order.kept_ordinal(partner);
        let owner = self.run.node;
        let condition = &select.condition;
        let partner_slot = &self.run.frame_slots[1];
        let native = if state.pair_probe.is_none() {
            self.native
                .bind(self.run)
                .partner(condition.into(), partner, kept, partner_slot)?
        } else {
            NativePartner::Declined
        };
        match native {
            NativePartner::Matched(reader) => {
                return Ok(PairPartner::Ready {
                    reader,
                    bucket: None,
                });
            }
            NativePartner::Empty => {
                self.run.output = NodeTable::Empty;
                return Ok(PairPartner::Suspend(KernelProgress::Done));
            }
            NativePartner::Declined => {}
        }
        let bucket = if state.pair_probe.is_none() {
            self.native
                .bind(self.run)
                .select_bucket(partner, condition.into(), partner_slot)?
        } else {
            BucketedScan::Declined
        };
        match bucket {
            BucketedScan::Matched(bucketed) => {
                return Ok(PairPartner::Ready {
                    reader: bucketed.reader,
                    bucket: Some(bucketed.column),
                });
            }
            BucketedScan::Empty => {
                self.run.output = NodeTable::Empty;
                return Ok(PairPartner::Suspend(KernelProgress::Done));
            }
            BucketedScan::Declined => {}
        }
        let probe_candidate = state.pair_probe.is_some()
            || matches!(
                node.producers.get(usize::from(partner)),
                Some(Producer::Node(partner_id))
                    if self.run
                        .program
                        .as_ref()
                        .nodes
                        .get(NodeAddress::from(*partner_id).0)
                        .is_some_and(|target| {
                            target.profile.probe_reachable
                                == crate::prepare::types::ProbeReachability::HeavyPartition
                        })
            );
        let outcome = if probe_candidate {
            self.try_select_pair_probe(node, select, partner, kept_ord, state)?
        } else {
            PairProbeOutcome::Fallback
        };
        match outcome {
            PairProbeOutcome::NeedNode(id) => {
                Ok(PairPartner::Suspend(KernelProgress::NeedNode(id)))
            }
            PairProbeOutcome::Restricted(restricted) => {
                let table = partner_slot.get_or_init(|| restricted);
                self.run.buffers.scratch.temporaries.push(table.clone());
                Ok(PairPartner::Ready {
                    reader: self.run.buffers.store.read(table),
                    bucket: None,
                })
            }
            PairProbeOutcome::Fallback => {
                if let Some(id) = self.missing_node(owner, partner)? {
                    return Ok(PairPartner::Suspend(KernelProgress::NeedNode(id)));
                }
                Ok(PairPartner::Ready {
                    reader: self.pull_ready(owner, partner, partner_slot)?,
                    bucket: None,
                })
            }
        }
    }
}
impl<'r, I, O, D, Store, P, R, Eval, Resolver, Native, Order>
    KernelDispatchServicePort<'r, Store, I>
    for KernelExecutionService<'_, 'r, I, O, D, Store, P, R, Eval, Resolver, Native, Order>
where
    Eval: EvaluateServicePort,
    Resolver: InputsServicePort,
    Native: NativeKeyedServicePort,
    Order: SelectOrderServicePort,
    I: Instruments,
    O: ObservationServicePort<Kit = I>
        + KernelPrepareServicePort
        + AxisBindingServicePort
        + ExecutionBindingServicePort
        + OrderedSetsBindingServicePort
        + PairedBindingServicePort
        + SelectionWorkerServicePort,
    D: RunDriverServicePort<Store>,
    Store: Tables + 'r,
    P: PlanInputsServicePort<Store>,
    R: FileResourcesServicePort,
{
    /// Advance a two-source `Call::Select` with native keyed and bucket-scan shortcuts.
    fn step_select_pair(
        &mut self,
        node: &'r BoundNode,
        select: &Selection,
        args: &SelectArguments,
        state: &mut KernelState<'r, Store, I::Start>,
    ) -> Result<KernelProgress, OperatorFault> {
        let owner = self.run.node;
        let condition = &select.condition;
        let partner = self.order.choose_pair_partner(
            self.run.program,
            node,
            &self.run.buffers.scratch.fills,
            condition.into(),
            &args.probe,
        );
        let kept_ord = self.order.kept_ordinal(partner);
        if self.run.primary_reader.is_none() {
            let primary_slot = &self.run.frame_slots[0];
            match self.native.bind(self.run).select_bucket(
                kept_ord,
                condition.into(),
                primary_slot,
            )? {
                BucketedScan::Matched(bucketed) => {
                    self.run.primary_reader = Some(bucketed.reader);
                    state.primary_counted = PrimaryCount::Counted;
                    state.primary_bucket = Some(bucketed.column);
                }
                BucketedScan::Empty => {
                    self.run.output = NodeTable::Empty;
                    return Ok(KernelProgress::Done);
                }
                BucketedScan::Declined => {}
            }
        }
        if let Some(done) = self.ensure_nonempty_primary(owner, kept_ord, state)? {
            return Ok(done);
        }
        let kept = self.take_primary()?;
        let (matched, partner_bucket) =
            match self.resolve_pair_partner(node, select, partner, &kept, state)? {
                PairPartner::Ready { reader, bucket } => (reader, bucket),
                PairPartner::Suspend(KernelProgress::NeedNode(id)) => {
                    self.run.primary_reader = Some(kept);
                    return Ok(KernelProgress::NeedNode(id));
                }
                PairPartner::Suspend(other) => return Ok(other),
            };
        if usize::from(matched.rows()) == 0 {
            self.run.output = NodeTable::Empty;
            return Ok(KernelProgress::Done);
        }
        let sources = self.order.order_pair_readers(partner, kept, matched);
        let bucketed = self
            .order
            .order_pair_readers(partner, state.primary_bucket, partner_bucket);
        let reaches = if matches!(self.run.inputs.phase(), RunPhase::AfterLastFile(_)) {
            let source_tables = self.order.order_pair_readers(
                partner,
                self.run.frame_slots[0].get(),
                self.run.frame_slots[1].get(),
            );
            self.select_candidate_reaches(&select.candidates, &source_tables)
        } else {
            [KeyReach::EveryPiece; 2]
        };
        self.finish_select_readers(select, args, &sources, bucketed, reaches)
    }

    /// Advance `Call::Select` (seeded closure, paired probe, or general multi-source).
    fn step_select(
        &mut self,
        node: &'r BoundNode,
        step: &StepRecipe,
        args: &SelectArguments,
        state: &mut KernelState<'r, Store, I::Start>,
    ) -> Result<KernelProgress, OperatorFault> {
        let owner = self.run.node;
        let BoundOperation::Select(select) = &step.data else {
            return Err(OperatorFault::Unbound);
        };
        if let Some(target) =
            select_kernel::seeded_target(self.run.program, self.run.buffers, node, select, args)
        {
            if let Some(done) = self.ensure_nonempty_primary(owner, 0.into(), state)? {
                return Ok(done);
            }
            if let Some(id) = self.missing_node(target.closure_id, 0.into())? {
                return Ok(KernelProgress::NeedNode(id));
            }
            let driving = self.take_primary()?;
            let e_slot = OnceCell::new();
            let edges = self.pull_ready(target.closure_id, 0.into(), &e_slot)?;
            let start = self.kit.enter(crate::kernels::constants::ADJACENCY.into());
            let indexed = edges.index_graph(
                &mut self.run.buffers.scratch.graph,
                Endpoints {
                    start: &target.closure.source,
                    end: &target.closure.destination,
                },
                &[],
                target.edge_shape,
                Destinations::Reachable,
            );
            self.kit.leave(start, &[]);
            let destination = indexed?;
            let buffers = &mut *self.run.buffers;
            let out = buffers
                .store
                .writer(&mut buffers.scratch, owner, driving.rows())?;
            let table = select_kernel::seeded_closure(
                &target.projection,
                &driving,
                &destination,
                &mut buffers.scratch.graph,
                &mut buffers.store,
                out,
            )?;
            crate::run::service::publish(self.run, table);
            return Ok(KernelProgress::Done);
        }
        if node.source_shapes.len() == 2 {
            return self.step_select_pair(node, select, args, state);
        }
        if node.source_shapes.len() == 1 {
            let slot = OnceCell::new();
            let (source, bucket_col) = match self.native.bind(self.run).select_bucket(
                0.into(),
                (&select.condition).into(),
                &slot,
            )? {
                BucketedScan::Matched(bucketed) => (bucketed.reader, Some(bucketed.column)),
                BucketedScan::Empty => {
                    self.run.output = NodeTable::Empty;
                    return Ok(KernelProgress::Done);
                }
                BucketedScan::Declined => {
                    if let Some(id) = self.missing_node(owner, 0.into())? {
                        return Ok(KernelProgress::NeedNode(id));
                    }
                    (self.pull_ready(owner, 0.into(), &slot)?, None)
                }
            };
            if usize::from(source.rows()) == 0 {
                self.run.output = NodeTable::Empty;
                return Ok(KernelProgress::Done);
            }
            let reaches = if matches!(self.run.inputs.phase(), RunPhase::AfterLastFile(_)) {
                self.select_candidate_reaches(&select.candidates, &[slot.get(), None])
            } else {
                [KeyReach::EveryPiece; 2]
            };
            return self.finish_select_readers(
                select,
                args,
                &[source],
                [bucket_col, None],
                reaches,
            );
        }
        let count = node.source_shapes.len();
        if let Some(id) = self.first_missing_node(owner, (0..count).map(SourceOrdinal::from))? {
            return Ok(KernelProgress::NeedNode(id));
        }
        let handles = std::iter::repeat_with(OnceCell::new)
            .take(count)
            .collect::<Vec<_>>();
        let sources = self.pull_all(owner, &handles)?;
        self.finish_select_readers(
            select,
            args,
            &sources,
            [None, None],
            [KeyReach::EveryPiece; 2],
        )
    }

    /// Execute one probe step of `step_antijoin`, returning `Some(NeedNode)` if suspended.
    fn probe_one_anti(
        &mut self,
        cur_owner: PlanNodeId,
        cur_args: &'r AntijoinArguments,
        left_table: &Store::Table,
        state: &mut KernelState<'r, Store, I::Start>,
    ) -> Result<Option<PlanNodeId>, OperatorFault> {
        let active = state
            .anti_stack
            .last()
            .map_or(left_table, |frame| &frame.left);
        let Some(ProbeTarget {
            id,
            node,
            form,
            column,
            keys,
        }) = keyed::new(self.kit, self.run.buffers).probe_target(
            self.run.program,
            &self.run.inputs.phase(),
            cur_owner,
            cur_args,
            active,
        )?
        else {
            state.anti_phase = Some(AntiPhase::Unwind { current: None });
            return Ok(None);
        };
        let next_phase =
            match form {
                Form::Union(mapping) => {
                    if let Some(missing) = self.first_missing_node(id, [0.into(), 1.into()])? {
                        return Ok(Some(missing));
                    }
                    let (l_slot, r_slot) = (OnceCell::new(), OnceCell::new());
                    let lhs = self.pull_ready(id, 0.into(), &l_slot)?;
                    let rhs = self.pull_ready(id, 1.into(), &r_slot)?;
                    let rt = RestrictedTarget {
                        id,
                        node,
                        column,
                        keys,
                    };
                    restricted::new(self.kit, self.owner, self.run.buffers, &[lhs, rhs])
                        .apply_union_probe(rt, mapping)?
                }
                Form::Select(selection_key) => {
                    let count = node.producers.len();
                    if let Some(missing) =
                        self.first_missing_node(id, (0..count).map(SourceOrdinal::from))?
                    {
                        return Ok(Some(missing));
                    }
                    let handles = std::iter::repeat_with(OnceCell::new)
                        .take(count)
                        .collect::<Vec<_>>();
                    let readers = self.pull_all(id, &handles)?;
                    let probe = SelectProbe {
                        id,
                        node,
                        selection_key,
                        keys,
                    };
                    let ans = self.finish_restricted_select(probe, &readers, &handles)?;
                    if ans.is_some() {
                        self.run
                            .buffers
                            .store
                            .count_run(&mut self.run.buffers.scratch, id);
                    }
                    AntiPhase::Unwind { current: ans }
                }
                Form::Anti(inner_args) => {
                    if let Some(missing) = self.missing_node(id, 0.into())? {
                        return Ok(Some(missing));
                    }
                    let whole_slot = OnceCell::new();
                    let whole = self.pull_ready(id, 0.into(), &whole_slot)?;
                    let rt = RestrictedTarget {
                        id,
                        node,
                        column,
                        keys,
                    };
                    restricted::new(self.kit, self.owner, self.run.buffers, &[whole])
                        .apply_anti_probe(rt, inner_args, &mut state.anti_stack)?
                }
            };
        state.anti_phase = Some(next_phase);
        Ok(None)
    }

    /// Advance `Call::Antijoin` including iterative keyed right-producer probing and unwind.
    fn step_antijoin(
        &mut self,
        node: &BoundNode,
        args: &'r AntijoinArguments,
        state: &mut KernelState<'r, Store, I::Start>,
    ) -> Result<KernelProgress, OperatorFault> {
        let owner = self.run.node;
        if let Some(done) = self.ensure_nonempty_primary(owner, 0.into(), state)? {
            return Ok(done);
        }
        if state.probe_span.is_none() {
            state.probe_span = Some(self.kit.enter(crate::kernels::constants::ANTI_PROBE.into()));
            state.anti_phase = Some(AntiPhase::Probe { owner, args });
        }
        let Some(left_table) = self.run.frame_slots[0].get() else {
            return Err(OperatorFault::NotRun);
        };
        loop {
            match state.anti_phase.take() {
                Some(AntiPhase::Probe {
                    owner: cur_owner,
                    args: cur_args,
                }) => {
                    if let Some(id) = self.probe_one_anti(cur_owner, cur_args, left_table, state)? {
                        state.anti_phase = Some(AntiPhase::Probe {
                            owner: cur_owner,
                            args: cur_args,
                        });
                        return Ok(KernelProgress::NeedNode(id));
                    }
                }
                Some(AntiPhase::Unwind { mut current }) => {
                    if let Some(frame_id) = state.anti_stack.last().map(|frame| frame.id) {
                        if current.is_none()
                            && let Some(id) = self.missing_node(frame_id, 1.into())?
                        {
                            state.anti_phase = Some(AntiPhase::Unwind { current });
                            return Ok(KernelProgress::NeedNode(id));
                        }
                        let slot = OnceCell::new();
                        let fallback = if current.is_none() {
                            Some(self.pull_ready(frame_id, 1.into(), &slot)?)
                        } else {
                            None
                        };
                        let Some(frame) = state.anti_stack.pop() else {
                            return Err(OperatorFault::NotRun);
                        };
                        let result = if let Some(right) = current {
                            let next = {
                                let reader = self.run.buffers.store.read(&right);
                                restricted::new(self.kit, self.owner, self.run.buffers, &[reader])
                                    .unwind_anti_frame(frame)
                            };
                            self.run.buffers.store.release(right);
                            next
                        } else {
                            restricted::new(
                                self.kit,
                                self.owner,
                                self.run.buffers,
                                fallback.as_slice(),
                            )
                            .unwind_anti_frame(frame)
                        };
                        current = Some(result?);
                        state.anti_phase = Some(AntiPhase::Unwind { current });
                        continue;
                    }
                    if let Some(owned) = current {
                        self.leave_probe(state);
                        let left = self.take_primary()?;
                        self.ordered_sets()
                            .finish_anti_owned(node, args, &left, owned)?;
                        return Ok(KernelProgress::Done);
                    }
                    if let Some(id) = self.missing_node(owner, 1.into())? {
                        state.anti_phase = Some(AntiPhase::Unwind { current: None });
                        return Ok(KernelProgress::NeedNode(id));
                    }
                    let slot = OnceCell::new();
                    let right = self.pull_ready(owner, 1.into(), &slot)?;
                    self.leave_probe(state);
                    let left = self.take_primary()?;
                    self.ordered_sets().finish_antijoin(
                        node,
                        args,
                        &left,
                        &right,
                        slot.get()
                            .map_or(RightAccess::ReaderOnly, RightAccess::Table),
                    )?;
                    return Ok(KernelProgress::Done);
                }
                None => return Err(OperatorFault::NotRun),
            }
        }
    }

    /// Advance an N-ary `Call::Union` over two or more inputs in a single deduplicating pass.
    fn step_union(
        &mut self,
        node: &BoundNode,
        step: &PreparedStep,
        state: &mut KernelState<'_, Store, I::Start>,
    ) -> Result<KernelProgress, OperatorFault> {
        let owner = self.run.node;
        let count = node.producers.len();
        if count == 2 {
            if let Some(id) = self.ensure_primary(owner, 0.into(), state)? {
                return Ok(KernelProgress::NeedNode(id));
            }
            if let Some(id) = self.missing_node(owner, 1.into())? {
                return Ok(KernelProgress::NeedNode(id));
            }
            let left = self.take_primary()?;
            let right = self.pull_ready(owner, 1.into(), &self.run.frame_slots[1])?;
            let mut non_empty = Vec::with_capacity(2);
            if usize::from(left.rows()) > 0 {
                non_empty.push(UnionSource {
                    input: 0.into(),
                    reader: left,
                });
            }
            if usize::from(right.rows()) > 0 {
                non_empty.push(UnionSource {
                    input: 1.into(),
                    reader: right,
                });
            }
            if non_empty.is_empty() {
                self.run.output = NodeTable::Empty;
                return Ok(KernelProgress::Done);
            }
            self.ordered_sets().union_many(node, step, &non_empty)?;
            return Ok(KernelProgress::Done);
        }
        for ord in state.union_next..count {
            if let Some(id) = self.missing_node(owner, ord.into())? {
                state.union_next = ord;
                return Ok(KernelProgress::NeedNode(id));
            }
        }
        state.union_next = count;
        let mut active_ords = Vec::new();
        for ord in 0..count {
            if let Some(Producer::Node(id)) = node.producers.get(ord)
                && matches!(
                    crate::run::concepts::inputs::service::stored(&self.run.buffers.scratch, *id),
                    NodeTable::Empty
                )
            {
                continue;
            }
            active_ords.push(ord);
        }
        if active_ords.is_empty() {
            self.run.output = NodeTable::Empty;
            return Ok(KernelProgress::Done);
        }
        let handles = std::iter::repeat_with(OnceCell::new)
            .take(active_ords.len())
            .collect::<Vec<_>>();
        let mut non_empty = Vec::with_capacity(active_ords.len());
        for (&ord, slot) in active_ords.iter().zip(&handles) {
            let reader = self.pull_ready(owner, ord.into(), slot)?;
            if usize::from(reader.rows()) > 0 {
                non_empty.push(UnionSource {
                    input: ord.into(),
                    reader,
                });
            }
        }
        if non_empty.is_empty() {
            self.run.output = NodeTable::Empty;
            return Ok(KernelProgress::Done);
        }
        self.ordered_sets().union_many(node, step, &non_empty)?;
        Ok(KernelProgress::Done)
    }

    /// Advance one non-recursive step of kernel execution, returning `NeedNode` when an upstream run is needed.
    fn step_kernel(
        &mut self,
        node: &'r BoundNode,
        step: &PreparedStep,
        state: &mut KernelState<'r, Store, I::Start>,
    ) -> Result<KernelProgress, OperatorFault> {
        let owner = self.run.node;
        match KernelDispatch::try_from(&node.call)? {
            KernelDispatch::Base => {
                if let Some(id) = self.missing_node(owner, 0.into())? {
                    return Ok(KernelProgress::NeedNode(id));
                }
                let mark = self.run.buffers.scratch.temporaries.len().into();
                let slot = OnceCell::new();
                let rows = self.pull_ready(owner, 0.into(), &slot)?.rows();
                let temporaries = self.run.buffers.scratch.temporaries.len().into();
                self.owner
                    .finish_base(slot, rows, mark, temporaries, |table| match table {
                        BaseTable::Promote(result) => {
                            drop(self.run.buffers.scratch.temporaries.pop());
                            crate::run::service::publish(self.run, result);
                        }
                        BaseTable::Lend(result) => {
                            self.run.output = NodeTable::Materialized(TableHandle::Lent(result));
                        }
                        BaseTable::Empty => {
                            self.run.output = NodeTable::Empty;
                        }
                    })?;
                Ok(KernelProgress::Done)
            }
            KernelDispatch::Paired => {
                let first = self.order.choose_paired_first(
                    self.run.program,
                    node,
                    &self.run.buffers.scratch.fills,
                );
                let second = self.order.kept_ordinal(first);
                if let Some(done) = self.ensure_nonempty_primary(owner, first, state)? {
                    return Ok(done);
                }
                if let Some(id) = self.missing_node(owner, second)? {
                    return Ok(KernelProgress::NeedNode(id));
                }
                let first_reader = self.take_primary()?;
                let second_reader = self.pull_ready(owner, second, &self.run.frame_slots[1])?;
                if usize::from(second_reader.rows()) == 0 {
                    self.run.output = NodeTable::Empty;
                    return Ok(KernelProgress::Done);
                }
                let [left, right] =
                    self.order
                        .order_pair_readers(second, first_reader, second_reader);
                self.ordered_sets().run_paired(node, &left, &right)?;
                Ok(KernelProgress::Done)
            }
            KernelDispatch::Select(args) => self.step_select(node, step.as_ref(), args, state),
            KernelDispatch::Antijoin(args) => self.step_antijoin(node, args, state),
            KernelDispatch::RenderSyntax(args) => {
                if let Some(id) = self.ensure_primary(owner, 0.into(), state)? {
                    return Ok(KernelProgress::NeedNode(id));
                }
                let source = self.take_primary()?;
                let start = self.kit.enter(crate::kernels::constants::RENDER.into());
                let answer = self.run_render(node, args, &source);
                self.kit.leave(start, &[]);
                answer?;
                Ok(KernelProgress::Done)
            }
            KernelDispatch::Union => self.step_union(node, step, state),
            KernelDispatch::Standard(primary_ordinal) => {
                if let Some(prim) = primary_ordinal
                    && let Some(id) = self.ensure_primary(owner, prim, state)?
                {
                    return Ok(KernelProgress::NeedNode(id));
                }
                if let Some(id) = self.missing_standard_node(node)? {
                    return Ok(KernelProgress::NeedNode(id));
                }
                let primary = std::mem::take(&mut self.run.primary_reader);
                let slots = [const { OnceCell::new() }; 3];
                let mut extras: [Option<Store::Reader<'_>>; 3] = [None, None, None];
                while let Some(req) = self.next_pull(node, primary.as_ref(), &extras)? {
                    if req.kind == PullKind::Standard {
                        if let Some(id) = self.missing_node(owner, req.ordinal)? {
                            self.run.primary_reader = primary;
                            return Ok(KernelProgress::NeedNode(id));
                        }
                        let (slot, extra) = slots
                            .iter()
                            .zip(&mut extras)
                            .find(|(_, reader)| reader.is_none())
                            .ok_or(OperatorFault::MissingInput)?;
                        *extra = Some(self.pull_ready(owner, req.ordinal, slot)?);
                    }
                }
                self.run_standard(node, step, primary.as_ref(), extras)?;
                Ok(KernelProgress::Done)
            }
        }
    }

    /// Release pending antijoin resources and close any open probe span on error.
    fn abort_kernel(&mut self, mut state: KernelState<'_, Store, I::Start>)
    where
        Store: Tables,
    {
        if let Some(AntiPhase::Unwind {
            current: Some(owned),
        }) = state.anti_phase.take()
        {
            self.run.buffers.store.release(owned);
        }
        for frame in state.anti_stack.drain(..) {
            self.run.buffers.store.release(frame.left);
        }
        if let Some(mut probe) = state.pair_probe.take() {
            match probe.phase.take() {
                Some(PairProbePhase::Unwind {
                    current: Some(owned),
                }) => {
                    self.run.buffers.store.release(owned);
                }
                Some(PairProbePhase::RunSubgraph { subgraph_nodes, .. }) => {
                    let buffers = &mut *self.run.buffers;
                    buffers
                        .store
                        .clear_temporary_subgraph(&mut buffers.scratch, subgraph_nodes);
                }
                Some(PairProbePhase::Descend { .. } | PairProbePhase::Unwind { current: None })
                | None => {}
            }
            for frame in probe.stack.drain(..) {
                match frame {
                    PendingPairFrame::Select {
                        filtered_source, ..
                    } => self.run.buffers.store.release(filtered_source),
                    PendingPairFrame::Anti { filtered_left, .. } => {
                        self.run.buffers.store.release(filtered_left);
                    }
                }
            }
        }
        self.leave_probe(&mut state);
    }
}
impl<'scope, 'r, I, O, D, Store, P, R, Eval, Resolver, Native, Order>
    KernelExecutionServicePort<'scope, 'r>
    for KernelExecutionService<'scope, 'r, I, O, D, Store, P, R, Eval, Resolver, Native, Order>
where
    Eval: EvaluateServicePort,
    Resolver: InputsServicePort,
    Native: NativeKeyedServicePort,
    Order: SelectOrderServicePort,
    I: Instruments,
    O: ObservationServicePort<Kit = I>
        + KernelPrepareServicePort
        + AxisBindingServicePort
        + ExecutionBindingServicePort
        + OrderedSetsBindingServicePort
        + PairedBindingServicePort
        + SelectionWorkerServicePort,
    Store: Tables + 'r,
    D: RunDriverServicePort<Store>,
    P: PlanInputsServicePort<Store>,
    R: FileResourcesServicePort,
{
    type Worker = O;
    type Store = Store;
    type Inputs = P;
    type File = R;
    type Driver = D;
    fn worker(&self) -> &'scope O {
        self.owner
    }
    fn frame(&mut self) -> &mut Evaluation<'r, D, Store, P, R> {
        self.run
    }
    fn ordered_sets<'active>(
        &'active mut self,
    ) -> impl OrderedSetsServicePort<'active, 'r, Self::Store>
    where
        'scope: 'active,
        'r: 'active,
    {
        self.owner.bind_sets(self.run)
    }
    fn execute(mut self, step: &PreparedStep) -> Result<(), OperatorFault> {
        self.kit
            .measure_result(concat!(module_path!(), stringify!(::kernel)).into(), || {
                let node = self.check_step_ready(step)?;
                let mut state = KernelState {
                    primary_counted: PrimaryCount::Pending,
                    primary_bucket: None,
                    probe_span: None,
                    anti_phase: None,
                    union_next: 0,
                    anti_stack: Vec::new(),
                    pair_probe: None,
                };
                loop {
                    match self.step_kernel(node, step, &mut state) {
                        Ok(KernelProgress::Done) => return Ok(()),
                        Ok(KernelProgress::NeedNode(producer)) => {
                            let result = D::Demand::from((
                                self.run.driver,
                                &mut *self.run.buffers,
                                &mut *self.run.inputs,
                                &mut *self.run.resources,
                            ))
                            .run(self.run.program, producer);
                            if let Err(fault) = result {
                                self.abort_kernel(state);
                                return Err(fault);
                            }
                        }
                        Err(fault) => {
                            self.abort_kernel(state);
                            return Err(fault);
                        }
                    }
                }
            })
    }
}

impl<Policies, Select, Uniqueness, C: EvaluationBindingServicePort, I, Binder, Ops, Fns>
    EvaluationBindingServicePort
    for KernelsService<C, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
{
    fn evaluation<'a>(
        &'a self,
        words: &'a mut impl ScalarWordsServicePort,
    ) -> impl ScalarEvaluationServicePort + 'a {
        self.compare.evaluation(words)
    }
}

impl<C, I, Binder, Select, Uniqueness, Policies: ExecutionPoliciesServicePort, Ops, Fns>
    GroupWorkerServicePort
    for KernelsService<C, I, Binder, Select, Uniqueness, Policies, Ops, Fns>
{
    fn row_groups(&self) -> &impl RowGroupsServicePort {
        self.policies.scans().single_source().row_groups()
    }
}
