//! Assemble the worker's syntax lookup and plan codec.
use crate::compare::concepts::binding::interface::BindingServicePort;
use crate::compare::concepts::binding_words::interface::BindingWordsServicePort as _;
use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use crate::compare::concepts::expression_binding::interface::ExpressionBindingServicePort;
use crate::compare::concepts::glob_compiler::interface::GlobCompilerServicePort;
use crate::compare::concepts::glob_matching::interface::GlobMatchingServicePort;
use crate::compare::concepts::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::compare::concepts::scalar_evaluation::interface::ScalarEvaluationServicePort;
use crate::compare::concepts::scalar_selection::interface::ScalarSelectionServicePort;
use crate::compare::concepts::scalar_words::interface::ScalarWordsServicePort;
use crate::compare::concepts::{glob_matching, glob_pattern};
use crate::compare::schema::ScalarCell;
use crate::compare::service::CompareService;
use crate::compare::types::Scalar;
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use crate::kernels::concepts::axis::interface::AxisServicePort;
use crate::kernels::concepts::axis_binding::interface::AxisBindingServicePort;
use crate::kernels::concepts::band::interface::BandServicePort;
use crate::kernels::concepts::band::schema::PairContext;
use crate::kernels::concepts::band_binding::interface::BandBindingServicePort;
use crate::kernels::concepts::execution_binding::interface::ExecutionBindingServicePort;
use crate::kernels::concepts::kernel_execution::interface::KernelExecutionServicePort;
use crate::kernels::concepts::ordered_sets::interface::OrderedSetsServicePort;
use crate::kernels::concepts::ordered_sets_binding::interface::OrderedSetsBindingServicePort;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::kernels::concepts::projection_writer::interface::ProjectionWriterServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::kernels::concepts::selection_scan::interface::SelectionScanServicePort;
use crate::kernels::concepts::unary::interface::UnaryServicePort;
use crate::kernels::concepts::unary_binding::interface::UnaryBindingServicePort;
use crate::kernels::schema::SelectScratch;
use crate::kernels::service::KernelsService;
use crate::kernels::types::Evaluation;
use crate::match_binding::interface::MatchBindingServicePort;
use crate::operator_catalog::concepts::columns::interface::{
    ColumnsServicePort, RowWriteServicePort,
};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::ordered_match_groups::interface::OrderedMatchGroupsServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::concepts::prefix_compilation::interface::PrefixCompilationServicePort;
use crate::prepare::concepts::{
    prefix_compilation, prefix_expand, prefix_joins, prefix_probes, prefix_semijoins,
};
use crate::prepare::concepts::{prefix_pattern_snapshot, prefix_snapshot, snapshot, step_snapshot};
use crate::prepare::service::PrepareService;
use crate::run::concepts::run_driver::interface::RunDriverServicePort;
use crate::run::concepts::{
    prefix_eval, prefix_match, prefix_materialize, prefix_pattern_eval, prefix_pattern_walk,
    prefix_union,
};
use crate::run::interface::{PlanInputs, Resources};
use crate::scalar_match::interface::ScalarMatchServicePort;
use crate::worker::interface::WorkerServicePort;
use instrumentation::Instruments;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::table::types::RowNumber;
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;

/// Bind all dependencies before the worker can create a plan codec or a syntax scan.
///
/// ```compile_fail,E0061
/// let _ = ryo_operators::factory::new(instrumentation::Off);
/// ```
#[must_use = "select the worker operation"]
pub fn new<I, L>(recorder: I, lookup: L) -> impl WorkerServicePort
where
    I: Instruments,
    L: TreeLookupServicePort,
{
    let codec = move |instruments: I| {
        let steps = step_snapshot::factory::new(instruments.clone());
        let patterns = prefix_pattern_snapshot::factory::new(instruments.clone());
        let prefixes = prefix_snapshot::factory::new(steps.clone(), patterns, instruments.clone());
        snapshot::factory::new(steps, prefixes, instruments)
    };

    let prefix = move |kit: I| {
        let pass = prefix_match::factory::new(kit.clone(), lookup);
        let walk = prefix_pattern_walk::factory::new(kit.clone(), pass.clone());
        let patterns = prefix_pattern_eval::factory::new(kit.clone(), pass.clone(), walk);
        let scan = prefix_eval::factory::new(kit.clone(), pass.clone(), patterns.clone());
        let tables = prefix_materialize::factory::new(kit.clone(), pass, patterns.clone());
        let unions = prefix_union::factory::new(kit.clone(), patterns.clone(), tables.clone());
        crate::prefix::factory::new(kit, scan, patterns, tables, unions)
    };
    crate::worker::factory::new(recorder, codec, prefix)
}

impl<Owner: ObservationServicePort> GlobCompilerServicePort for Owner {
    /// Borrow this worker's observer for both glob compilation stages.
    fn glob_compiler(&self) -> impl GlobMatchingServicePort {
        let kit = self.operation_observer();
        let patterns = glob_pattern::factory::new(kit);
        glob_matching::factory::new(kit, patterns)
    }
}

impl<
    Select,
    Uniqueness,
    C,
    I: Instruments,
    Words: InternServicePort,
    Ops,
    Fns: ScalarSelectionServicePort,
> KernelsService<C, I, Words, Select, Uniqueness, Ops, Fns>
{
    /// Bind the worker's column resolver and recorder for an entire selection.
    pub(crate) fn select_resolver(&self) -> impl BindingServicePort {
        crate::compare::concepts::binding::factory::new(self.operation_observer(), self)
    }
}

impl<Owner> EvaluationBindingServicePort for Owner
where
    Owner: ScalarBindingsServicePort + ObservationServicePort + ExpressionBindingServicePort,
    Owner::Selection: ScalarSelectionServicePort,
{
    fn evaluation<'a>(
        &'a self,
        words: &'a mut impl ScalarWordsServicePort,
    ) -> impl ScalarEvaluationServicePort + 'a {
        crate::compare::concepts::scalar_evaluation::factory::new(
            self.operation_observer(),
            self.selected_functions(),
            self,
            words,
        )
    }
}

impl<I: Instruments, F: ScalarSelectionServicePort> MatchBindingServicePort
    for CompareService<I, F>
{
    fn matcher<'a>(&'a self, file: &'a mut impl Resources) -> impl ScalarMatchServicePort + 'a {
        self.evaluation(file)
    }
}

impl<Select, Uniqueness, C, I, Words, Ops, Fns> UnaryBindingServicePort
    for KernelsService<C, I, Words, Select, Uniqueness, Ops, Fns>
where
    I: Instruments,
    Words: InternServicePort,
    Fns: ScalarSelectionServicePort,
{
    fn unary<'scan, Source, File, Writer>(
        &'scan self,
        source: &'scan Source,
        file: &'scan mut File,
        writer: &'scan mut Writer,
    ) -> impl UnaryServicePort<'scan, Writer = Writer> + 'scan
    where
        Source: TableRead,
        File: Resources,
        Writer: RowWriteServicePort,
    {
        crate::kernels::concepts::unary::factory::new(self, source, file, writer)
    }
}

impl<Owner> PairedBindingServicePort for Owner
where
    Owner: OrderedMatchGroupsServicePort + ObservationServicePort,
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
        crate::operator_catalog::concepts::columns::factory::new(self, left, right, related, writer)
    }
}

impl<Owner: ObservationServicePort> BandBindingServicePort for Owner {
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
        crate::kernels::concepts::band::factory::new(
            self.operation_observer(),
            inputs,
            ctx,
            eval,
            emit,
        )
    }
}

impl<Owner: ObservationServicePort> AxisBindingServicePort for Owner {
    fn axis<'scan, 'src, 'extra, S, P, W>(
        &'scan self,
        input: &'scan S::Reader<'src>,
        domain: Option<&'scan S::Reader<'extra>>,
        edges: Option<S::Reader<'extra>>,
        inputs: &'scan P,
        writer: &'scan mut W,
    ) -> impl AxisServicePort<'scan> + 'scan
    where
        'src: 'scan,
        'extra: 'scan,
        S: Tables + 'src + 'extra,
        P: PlanInputs<S>,
        W: RowWriteServicePort,
    {
        crate::kernels::concepts::axis::factory::new::<_, S, _, _>(
            self.operation_observer(),
            input,
            domain,
            edges,
            inputs,
            writer,
        )
    }
}

impl<Owner: ObservationServicePort + EvaluationBindingServicePort> SelectionBindingServicePort
    for Owner
{
    fn selection<'scan, S, W, R>(
        &'scan self,
        inputs: &'scan [S],
        resources: &'scan mut R,
        writer: &'scan mut W,
        scratch: SelectScratch<'scan>,
    ) -> impl SelectionScanServicePort<'scan> + 'scan
    where
        S: TableRead,
        W: ProjectionWriterServicePort,
        R: Resources,
    {
        crate::kernels::concepts::selection_scan::factory::new(
            self, inputs, resources, writer, scratch,
        )
    }
}

impl<O> ExecutionBindingServicePort for O
where
    O: ObservationServicePort
        + KernelPrepareServicePort
        + UnaryBindingServicePort
        + PairedBindingServicePort
        + SelectionBindingServicePort,
{
    fn execution<'scope, 'r, D, Store, P, R>(
        &'scope self,
        run: &'scope mut Evaluation<'r, D, Store, P, R>,
    ) -> impl KernelExecutionServicePort<'scope, 'r, Store = Store> + 'scope
    where
        Store: Tables + 'r,
        D: RunDriverServicePort<Store>,
        P: PlanInputs<Store>,
        R: Resources,
    {
        let kit = self.operation_observer();
        let evaluator = crate::run::concepts::evaluate::factory::new(kit.clone());
        let resolver = crate::run::concepts::inputs::factory::new(kit);
        let native = crate::run::concepts::native_keyed::factory::new(kit);
        let order = crate::kernels::concepts::select_order::factory::new(kit);
        crate::kernels::concepts::execution_binding::factory::new(
            self, evaluator, resolver, native, order, run,
        )
    }
}

impl<K, I: Instruments, Words: InternServicePort, C> PrepareService<K, I, Words, C> {
    /// Share the planner's dictionaries and recorder across all prefix compilation stages.
    pub(crate) fn prefix_compiler(&self) -> impl PrefixCompilationServicePort {
        let kit = self.operation_observer();
        let probes = prefix_probes::factory::new(kit);
        let semijoins = prefix_semijoins::factory::new(kit, self, probes.clone());
        let joins = prefix_joins::factory::new(kit, self, semijoins.clone());
        let expand = prefix_expand::factory::new(kit, self.literals(), self, self);
        prefix_compilation::factory::new(kit, self, self, probes, semijoins, joins, expand)
    }
}

impl<'scope, 'frame, S, T> OrderedSetsBindingServicePort<'scope, 'frame, S> for T
where
    S: Tables + 'frame,
    T: KernelExecutionServicePort<'scope, 'frame, Store = S>,
{
    fn ordered_sets(&mut self) -> impl OrderedSetsServicePort<'scope, 'frame, S> {
        crate::kernels::concepts::ordered_sets::factory::new(self)
    }
}
