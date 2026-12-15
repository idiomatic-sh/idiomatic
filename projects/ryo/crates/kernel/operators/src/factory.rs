//! Assemble the worker's syntax lookup and plan codec.
use crate::kernels::concepts::kernel_execution::interface::KernelExecutionServicePort;
use crate::kernels::types::Evaluation;
use crate::prepare::concepts::{prefix_pattern_snapshot, prefix_snapshot, snapshot, step_snapshot};
use crate::run::concepts::{
    prefix_eval, prefix_match, prefix_materialize, prefix_pattern_eval, prefix_pattern_walk,
    prefix_union,
};
use crate::worker::interface::WorkerServicePort;
use instrumentation::Instruments;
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

use crate::compare::concepts::glob_compiler::interface::GlobCompilerServicePort;
use crate::compare::concepts::glob_matching::interface::GlobMatchingServicePort;
use crate::compare::concepts::{glob_matching, glob_pattern};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;

impl<Owner: crate::operator_catalog::concepts::observation::interface::ObservationServicePort>
    GlobCompilerServicePort for Owner
{
    /// Borrow this worker's observer for both glob compilation stages.
    fn glob_compiler(&self) -> impl GlobMatchingServicePort {
        let kit = self.operation_observer();
        let patterns = glob_pattern::factory::new(kit);
        glob_matching::factory::new(kit, patterns)
    }
}

impl<
    C,
    I: Instruments,
    Words: ryo_symbols::intern::interface::InternServicePort,
    Ops,
    Fns: crate::compare::concepts::scalar_selection::interface::ScalarSelectionServicePort,
> crate::kernels::service::KernelsService<C, I, Words, Ops, Fns>
{
    /// Bind the worker's column resolver and recorder for an entire selection.
    pub(crate) fn select_resolver(
        &self,
    ) -> impl crate::compare::concepts::binding::interface::BindingServicePort {
        crate::compare::concepts::binding::factory::new(self.operation_observer(), self)
    }
}

use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use crate::compare::concepts::scalar_evaluation::interface::ScalarEvaluationServicePort;
use crate::compare::concepts::scalar_words::interface::ScalarWordsServicePort;

impl<Owner> EvaluationBindingServicePort for Owner
where
    Owner: crate::compare::concepts::scalar_bindings::interface::ScalarBindingsServicePort
        + crate::operator_catalog::concepts::observation::interface::ObservationServicePort
        + crate::compare::concepts::expression_binding::interface::ExpressionBindingServicePort,
    Owner::Selection:
        crate::compare::concepts::scalar_selection::interface::ScalarSelectionServicePort,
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

impl<
    I: Instruments,
    F: crate::compare::concepts::scalar_selection::interface::ScalarSelectionServicePort,
> crate::match_binding::interface::MatchBindingServicePort
    for crate::compare::service::CompareService<I, F>
{
    fn matcher<'a>(
        &'a self,
        file: &'a mut impl crate::run::interface::Resources,
    ) -> impl crate::scalar_match::interface::ScalarMatchServicePort + 'a {
        self.evaluation(file)
    }
}

impl<C, I, Words, Ops, Fns>
    crate::kernels::concepts::unary_binding::interface::UnaryBindingServicePort
    for crate::kernels::service::KernelsService<C, I, Words, Ops, Fns>
where
    I: Instruments,
    Words: ryo_symbols::intern::interface::InternServicePort,
    Fns: crate::compare::concepts::scalar_selection::interface::ScalarSelectionServicePort,
{
    fn unary<'scan, Source, File, Writer>(
        &'scan self,
        source: &'scan Source,
        file: &'scan mut File,
        writer: &'scan mut Writer,
    ) -> impl crate::kernels::concepts::unary::interface::UnaryServicePort<'scan, Writer = Writer> + 'scan
    where
        Source: ryo_table::table_read::interface::TableReadServicePort,
        File: crate::run::concepts::resources::interface::Resources,
        Writer: crate::operator_catalog::concepts::columns::interface::RowWriteServicePort,
    {
        crate::kernels::concepts::unary::factory::new(self, source, file, writer)
    }
}

use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::operator_catalog::concepts::ordered_match_groups::interface::OrderedMatchGroupsServicePort;

impl<Owner> PairedBindingServicePort for Owner
where
    Owner: OrderedMatchGroupsServicePort
        + crate::operator_catalog::concepts::observation::interface::ObservationServicePort,
{
    fn paired<'scan, L, R, W, const N: usize>(
        &'scan self,
        left: &'scan L,
        right: &'scan R,
        related: [&'scan R; N],
        writer: &'scan mut W,
    ) -> impl crate::operator_catalog::concepts::columns::interface::ColumnsServicePort<
        'scan,
        N,
        Left = L,
        Right = R,
        Writer = W,
        Matcher: OrderedMatchGroupsServicePort,
    > + 'scan
    where
        L: ryo_table::table_columns::interface::TableColumnsServicePort,
        R: ryo_table::table_columns::interface::TableColumnsServicePort,
        W: crate::operator_catalog::concepts::columns::interface::RowWriteServicePort,
    {
        crate::operator_catalog::concepts::columns::factory::new(self, left, right, related, writer)
    }
}

use crate::compare::schema::ScalarCell;
use crate::compare::types::Scalar;
use crate::kernels::concepts::band::{interface::BandServicePort, schema::PairContext};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::{
    table::types::RowNumber, table_read::interface::TableReadServicePort as TableRead,
};
impl<Owner: crate::operator_catalog::concepts::observation::interface::ObservationServicePort>
    crate::kernels::concepts::band_binding::interface::BandBindingServicePort for Owner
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
        crate::kernels::concepts::band::factory::new(
            self.operation_observer(),
            inputs,
            ctx,
            eval,
            emit,
        )
    }
}

use crate::kernels::concepts::axis::interface::AxisServicePort;
use crate::run::interface::PlanInputs;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
impl<Owner: crate::operator_catalog::concepts::observation::interface::ObservationServicePort>
    crate::kernels::concepts::axis_binding::interface::AxisBindingServicePort for Owner
{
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
        W: crate::operator_catalog::concepts::columns::interface::RowWriteServicePort,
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

use crate::kernels::concepts::projection_writer::interface::ProjectionWriterServicePort;
use crate::kernels::concepts::selection_scan::interface::SelectionScanServicePort;
use crate::kernels::schema::SelectScratch;
impl<
    Owner: crate::operator_catalog::concepts::observation::interface::ObservationServicePort
        + EvaluationBindingServicePort,
> crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort for Owner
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
        R: crate::run::concepts::resources::interface::Resources,
    {
        crate::kernels::concepts::selection_scan::factory::new(
            self, inputs, resources, writer, scratch,
        )
    }
}

impl<O> crate::kernels::concepts::execution_binding::interface::ExecutionBindingServicePort for O
where
    O: crate::operator_catalog::concepts::observation::interface::ObservationServicePort
        + crate::kernels::concepts::binding::interface::KernelPrepare
        + crate::kernels::concepts::unary_binding::interface::UnaryBindingServicePort
        + PairedBindingServicePort
        + crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort,
{
    fn execution<'scope, 'r, D, Store, P, R>(
        &'scope self,
        run: &'scope mut Evaluation<'r, D, Store, P, R>,
    ) -> impl KernelExecutionServicePort<'scope, 'r, Store = Store> + 'scope
    where
        Store: ryo_table::worker_tables::interface::WorkerTablesServicePort + 'r,
        D: crate::run::interface::Run<Store>,
        P: PlanInputs<Store>,
        R: crate::run::concepts::resources::interface::Resources,
    {
        crate::kernels::factory::new(self, run)
    }
}
