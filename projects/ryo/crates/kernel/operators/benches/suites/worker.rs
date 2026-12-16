//! Time graph selection and verify the resulting codec and matcher against captured rows.
//! Policy replays verify calls at the injected boundaries. Accessors count
//! dispatches. Parent timings include their callees and tracing overhead.

use super::operator_catalog::PrefixInput;
use super::prefix;
use super::run_driver::WorkerCase;
use crate::fixtures::Oracle;
use crate::tables::TestTable;
use instrumentation::Instruments;
use ryo_operators::file_resources::interface::FileResourcesServicePort;
use ryo_operators::frame_owner::types::FrameLoan;
use ryo_operators::kernels::concepts::axis::interface::AxisServicePort;
use ryo_operators::kernels::concepts::axis::schema::{AxisPlan, TreeDomainCoverage};
use ryo_operators::kernels::concepts::axis_binding::interface::AxisBindingServicePort;
use ryo_operators::kernels::concepts::axis_binding::schema::AxisRows;
use ryo_operators::kernels::concepts::axis_plan::interface::AxisPlanServicePort;
use ryo_operators::kernels::concepts::band::interface::BandServicePort;
use ryo_operators::kernels::concepts::band::schema::{BandHandled, BandRequest};
use ryo_operators::kernels::concepts::band_binding::interface::BandBindingServicePort;
use ryo_operators::kernels::concepts::band_paths::interface::BandPathsServicePort;
use ryo_operators::kernels::concepts::composite_probe::types::CompositeProbeReader;
use ryo_operators::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use ryo_operators::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use ryo_operators::kernels::concepts::projection_writer::interface::ProjectionWriterServicePort;
use ryo_operators::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use ryo_operators::kernels::concepts::selection_paths::interface::SelectionPathsServicePort;
use ryo_operators::kernels::concepts::selection_scan::interface::SelectionScanServicePort;
use ryo_operators::kernels::concepts::selection_scan::types::{ScanReadiness, SelectSpec};
use ryo_operators::kernels::concepts::unary_binding::interface::UnaryBindingServicePort;
use ryo_operators::kernels::concepts::unary_binding::types::{
    UnaryContext, UnaryScratch, UnaryStep,
};
use ryo_operators::kernels::concepts::unary_dispatch::interface::UnaryDispatchServicePort;
use ryo_operators::observation::interface::ObservationServicePort;
use ryo_operators::operands::types::NullKeyPolicy;
use ryo_operators::operands::types::OutputColumn;
use ryo_operators::operator_catalog::collections::operators::ordered_match::types::{
    FileScope, Input, Pairing,
};
use ryo_operators::operator_catalog::collections::operators::project::types::ProjectWriter;
use ryo_operators::operator_catalog::concepts::ordered_match_groups::interface::OrderedMatchGroupsServicePort;
use ryo_operators::operator_catalog::concepts::ordered_pair::interface::OrderedPairServicePort;
use ryo_operators::operator_catalog::concepts::paired_columns::interface::{
    PairIo, PairedColumnsServicePort,
};
use ryo_operators::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use ryo_operators::operator_catalog::concepts::row_write::schema::ProjectedRow;
use ryo_operators::operator_catalog::types::AxisArguments;
use ryo_operators::operator_catalog::types::{OperatorName, RenderSyntaxArguments};
use ryo_operators::plan_inputs::interface::PlanInputsServicePort;
use ryo_operators::prepare::types::{BoundNode, PreparedProgram};
use ryo_operators::run::concepts::worker_output::interface::WorkerOutputServicePort;
use ryo_operators::run::concepts::worker_output::types::WrittenTable;
use ryo_operators::run::concepts::writers::interface::WriterSessionServicePort;
use ryo_operators::run::concepts::writers::interface::WritersServicePort;
use ryo_operators::run::types::FileBuffers;
use ryo_operators::run::types::NativeExtent;
use ryo_operators::run::types::{PreparedShapeId, WriterSlot};
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::worker::interface::WorkerServicePort;
use ryo_operators::{
    operator_catalog::errors::OperatorFault, run::types::NodeTable,
    snapshot::interface::SnapshotServicePort as _, snapshot::types::PreparedRestoreFault,
};
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::RowHit;
use ryo_table::table::types::{CellKind, CellWord, RowCount};
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::table_read::interface::TableReadServicePort;
use ryo_table::table_write::interface::TableWriteServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::marker::PhantomData;

/// Both selections must cooperate on the same real program. Each replay records one construction.
pub(crate) struct WorkerReplay<const PREFIX: bool>;

/// Bind the syntax lookup before either selected graph is constructed.
pub(crate) fn bind<Tree>(kit: ComponentKit, tree: &Tree) -> impl WorkerServicePort + use<Tree>
where
    Tree: TreeReadServicePort,
{
    crate::builder::worker(kit, tree.lookup().clone())
}

impl<
    Tree: TreeReadServicePort,
    Words: InternServicePort,
    Worker: WorkerServicePort + 'static,
    Bind: Fn(ComponentKit, &Tree) -> Worker,
    const PREFIX: bool,
> ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))> for WorkerReplay<PREFIX>
{
    const OPERATION: OperationId = if PREFIX {
        OperationId::new("worker.prefix")
    } else {
        OperationId::new("worker.snapshots")
    };
    type Prepared = (
        PrefixInput,
        ComponentKit,
        Words,
        Option<(Tree, Worker, Worker)>,
    );
    type Expected = Oracle;
    type Output<'a> = Result<Result<NodeTable<TestTable>, OperatorFault>, PreparedRestoreFault>;

    fn prepare(
        capture: &Capture,
        (kit, words, (mut tree, bind)): (RecordingKit, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (input, expected) = prefix::prefix_fixture(
            capture,
            <Self as ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))>>::OPERATION,
        )?;
        input.populate(&mut tree);
        let observer = kit.at_point(if PREFIX {
            "ryo_operators::worker::service::prefix"
        } else {
            "ryo_operators::worker::service::snapshots"
        });
        let scanner = bind(observer.clone(), &tree);
        let codec = bind(observer.clone(), &tree);
        Ok(Preparation {
            prepared: (input, observer, words, Some((tree, scanner, codec))),
            expected,
        })
    }

    fn run((input, kit, words, slot): &mut Self::Prepared) -> Self::Output<'_> {
        let Some((tree, scanner, codec)) = slot.take() else {
            return Ok(Err(OperatorFault::NotRun));
        };
        let prefix = scanner.prefix();
        let snapshots = codec.snapshots();
        let services = crate::fixtures::with_prefix(kit.clone(), prefix, words.clone());
        let mut work =
            match prefix::compile_prefix((tree, services), words.clone(), input, kit.clone()) {
                Ok(work) => work,
                Err(fault) => return Ok(Err(fault)),
            };
        let saved = snapshots.snapshot_prepared(&work.plan);
        work.plan = snapshots.restore_prepared(saved)?;
        prefix::activate_prefix(&mut work);
        Ok(crate::builder::execute(&mut work))
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => crate::fixtures::verify(expected, rows, checks),
            Err(fault) => checks.check("restore", Err(crate::fixtures::err(format!("{fault:?}")))),
        }
    }
}

/// Inclusive workflow spans around the actual bound worker and the paths it chooses.
#[derive(Clone)]
pub(super) struct Scan<T>(pub(super) T, pub(super) RecordingKit);
/// Retain a selection's exclusive loan while observing its dispatch.
pub(super) struct Selection<T>(T, RecordingKit);
/// Retain a band worker's exclusive loan across both attempts.
pub(super) struct Pair<T>(T, RecordingKit);

/// Verify that a specialized path handles or declines the request as expected.
fn attempt(
    kit: &RecordingKit,
    name: &'static str,
    call: impl FnOnce() -> Result<BandHandled, OperatorFault>,
) -> Result<BandHandled, OperatorFault> {
    let point = name.into();
    kit.measure(point, || {
        let result = call();
        let status = match &result {
            Ok(BandHandled::Handled) => "Handled",
            Ok(BandHandled::Fallback) => "Fallback",
            Err(_) => "Failed",
        };
        kit.outcome(point, status.into());
        result
    })
}
impl<B: SelectionBindingServicePort> SelectionBindingServicePort for Scan<B> {
    type Band = B::Band;
    fn bands(&self) -> &B::Band {
        self.1
            .measure("operators.scan.bands".into(), || self.0.bands())
    }
    type PairPaths = B::PairPaths;
    fn pair_paths(&self) -> &Self::PairPaths {
        self.1
            .measure("operators.scan.pair_paths".into(), || self.0.pair_paths())
    }
    type Candidates = B::Candidates;
    fn candidates(&self) -> &Self::Candidates {
        self.0.candidates()
    }
    type Flat = B::Flat;
    fn flat(&self) -> &Self::Flat {
        self.0.flat()
    }
    type Scan<'a, P>
        = Selection<B::Scan<'a, Scan<P>>>
    where
        Self: 'a,
        P: SelectionPathsServicePort + 'a;
}
impl<'a, B: SelectionBindingServicePort, P: SelectionPathsServicePort + 'a> From<(&'a Scan<B>, P)>
    for Selection<B::Scan<'a, Scan<P>>>
{
    fn from((worker, paths): (&'a Scan<B>, P)) -> Self {
        Self(
            (&worker.0, Scan(paths, worker.1.clone())).into(),
            worker.1.clone(),
        )
    }
}
impl<'a, T: SelectionScanServicePort<'a>> SelectionScanServicePort<'a> for Selection<T> {
    type Kit = T::Kit;
    fn observer(&self) -> &'a Self::Kit {
        self.0.observer()
    }
    fn empty_input(&self) -> ScanReadiness {
        self.1
            .measure("operators.scan.empty_input".into(), || self.0.empty_input())
    }
    fn scan(self, spec: SelectSpec<'_>) -> Result<(), OperatorFault> {
        self.1
            .measure_result("operators.scan.scan".into(), || self.0.scan(spec))
    }
}
impl<T: SelectionPathsServicePort> SelectionPathsServicePort for Scan<T> {
    fn empty_input(&self) -> ScanReadiness {
        self.0.empty_input()
    }
    fn run_select_pair(&mut self, spec: SelectSpec<'_>) -> Result<BandHandled, OperatorFault> {
        attempt(&self.1, "operators.scan.select_pair", || {
            self.0.run_select_pair(spec)
        })
    }
    fn run_select_general(&mut self, spec: SelectSpec<'_>) -> Result<(), OperatorFault> {
        self.1.measure_result("operators.scan.general".into(), || {
            self.0.run_select_general(spec)
        })
    }
}
impl<B: BandBindingServicePort> BandBindingServicePort for Scan<B> {
    type Kit = B::Kit;
    fn observer(&self) -> &Self::Kit {
        self.0.observer()
    }
    type Pair<'a, P>
        = Pair<B::Pair<'a, Scan<P>>>
    where
        Self: 'a,
        P: BandPathsServicePort + 'a;
}
impl<'a, B: BandBindingServicePort, P: BandPathsServicePort + 'a> From<(&'a Scan<B>, P)>
    for Pair<B::Pair<'a, Scan<P>>>
{
    fn from((worker, paths): (&'a Scan<B>, P)) -> Self {
        Self(
            (&worker.0, Scan(paths, worker.1.clone())).into(),
            worker.1.clone(),
        )
    }
}
impl<T: BandServicePort> BandServicePort for Pair<T> {
    fn run_pair(&mut self, request: BandRequest<'_>) -> Result<BandHandled, OperatorFault> {
        attempt(&self.1, "operators.scan.run_pair", || {
            self.0.run_pair(request)
        })
    }
}
impl<T: BandPathsServicePort> BandPathsServicePort for Scan<T> {
    fn sorted(&mut self, request: BandRequest<'_>) -> Result<BandHandled, OperatorFault> {
        attempt(&self.1, "operators.scan.sorted", || self.0.sorted(request))
    }
    fn pushed(&mut self, request: BandRequest<'_>) -> Result<BandHandled, OperatorFault> {
        attempt(&self.1, "operators.scan.pushed", || self.0.pushed(request))
    }
}
/// Keep the selected store explicit for the input planner's generic loan.
pub(super) struct Plan<S, T>(T, RecordingKit, PhantomData<S>);
/// Track both input lifetimes and their common store through the hierarchy walk.
pub(super) struct Walk<'s, 'e, S, T>(T, RecordingKit, PhantomData<(&'s S, &'e S)>);
impl<B: AxisBindingServicePort> AxisBindingServicePort for Scan<B> {
    type Kit = B::Kit;
    fn observer(&self) -> &Self::Kit {
        self.0.observer()
    }
    type Plan<'a, S, P>
        = Plan<S, B::Plan<'a, S, P>>
    where
        Self: 'a,
        S: Tables + 'a,
        P: PlanInputsServicePort<S> + 'a;
    type Walk<'a, 's, 'e, S, P, W>
        = Walk<'s, 'e, S, B::Walk<'a, 's, 'e, S, P, W>>
    where
        Self: 'a,
        's: 'a,
        'e: 'a,
        S: Tables + 's + 'e,
        P: PlanInputsServicePort<S> + 'a,
        W: RowWriteServicePort + 'a;
}
impl<'a, S: Tables + 'a, B: AxisBindingServicePort, P: PlanInputsServicePort<S> + 'a>
    From<(&'a Scan<B>, &'a P)> for Plan<S, B::Plan<'a, S, P>>
{
    fn from((worker, inputs): (&'a Scan<B>, &'a P)) -> Self {
        Self((&worker.0, inputs).into(), worker.1.clone(), PhantomData)
    }
}
impl<S: Tables, T: AxisPlanServicePort<S>> AxisPlanServicePort<S> for Plan<S, T> {
    fn coverage(
        &self,
        program: &PreparedProgram,
        node: &BoundNode,
        args: &AxisArguments,
        extent: NativeExtent,
    ) -> TreeDomainCoverage {
        let point = "operators.axis.coverage".into();
        self.1.measure(point, || {
            let coverage = self.0.coverage(program, node, args, extent);
            let status = match coverage {
                TreeDomainCoverage::Universal => "Universal",
                TreeDomainCoverage::Filtered => "Filtered",
            };
            self.1.outcome(point, status.into());
            coverage
        })
    }
    fn extent(
        &self,
        program: &PreparedProgram,
        node: &BoundNode,
    ) -> Result<NativeExtent, OperatorFault> {
        let point = "operators.axis.extent".into();
        self.1.measure(point, || {
            let extent = self.0.extent(program, node);
            let status = match &extent {
                Ok(NativeExtent::Filled) => "Filled",
                Ok(NativeExtent::Own) => "Own",
                Ok(NativeExtent::Whole) => "Whole",
                Err(_) => "Failed",
            };
            self.1.outcome(point, status.into());
            extent
        })
    }
}
/// All readers remain borrowed from the same store for the duration of this call.
type AxisLoan<'a, 's, 'e, B, S, P, W> = (
    &'a Scan<B>,
    &'a <S as Tables>::Reader<'s>,
    AxisRows<&'a <S as Tables>::Reader<'e>>,
    AxisRows<<S as Tables>::Reader<'e>>,
    &'a P,
    &'a mut W,
);
impl<
    'a,
    's: 'a,
    'e: 'a,
    B: AxisBindingServicePort,
    S: Tables + 's + 'e,
    P: PlanInputsServicePort<S> + 'a,
    W: RowWriteServicePort + 'a,
> From<AxisLoan<'a, 's, 'e, B, S, P, W>> for Walk<'s, 'e, S, B::Walk<'a, 's, 'e, S, P, W>>
{
    fn from(
        (worker, reader, domain, edges, inputs, writer): AxisLoan<'a, 's, 'e, B, S, P, W>,
    ) -> Self {
        Self(
            (&worker.0, reader, domain, edges, inputs, writer).into(),
            worker.1.clone(),
            PhantomData,
        )
    }
}
impl<'a, S, T: AxisServicePort<'a>> AxisServicePort<'a> for Walk<'_, '_, S, T> {
    type Kit = T::Kit;
    fn observer(&self) -> &'a Self::Kit {
        self.0.observer()
    }
    fn walk(
        self,
        plan: AxisPlan,
        node: &BoundNode,
        args: &AxisArguments,
    ) -> Result<(), OperatorFault> {
        self.1.measure_result("operators.axis.walk".into(), || {
            self.0.walk(plan, node, args)
        })
    }
    fn run_filled(self, args: &AxisArguments, shapes: &[Shape]) -> Result<(), OperatorFault> {
        // Direct calls are distinct from the fallback inside the native walk.
        self.1
            .measure_result("operators.axis.run_filled".into(), || {
                self.0.run_filled(args, shapes)
            })
    }
}

/// Follow the paired worker into membership and ordered group dispatch.
pub(super) fn paired(
    services: impl Instruments,
    kit: RecordingKit,
) -> impl PairedBindingServicePort + Clone + Send + Sync {
    let matcher = ryo_operators::operator_catalog::concepts::ordered_match_groups::factory::new(
        services.clone(),
        ryo_operators::operator_catalog::concepts::ordered_match_keys::factory::new(
            services.clone(),
        ),
    );
    Scan(
        ryo_operators::operator_catalog::concepts::paired_columns::factory::new(
            services.clone(),
            Scan(matcher, kit.clone()),
            ryo_operators::run::concepts::row_groups::factory::new(
                services,
                ProjectWriter::default(),
            ),
            CompositeProbeReader::default(),
        ),
        kit,
    )
}
impl<B: PairedBindingServicePort> PairedBindingServicePort for Scan<B> {
    type Matcher = B::Matcher;
    type PairKit = B::PairKit;
    type Policy = Self;
    fn pair_policy(&self) -> &Self {
        self
    }
    type Pair<'a, L, R, W, const N: usize>
        = Scan<B::Pair<'a, L, R, W, N>>
    where
        Self: 'a,
        L: TableColumnsServicePort + 'a,
        R: TableColumnsServicePort + 'a,
        W: RowWriteServicePort + 'a;
}
impl<
    'a,
    B: PairedBindingServicePort,
    L: TableColumnsServicePort + 'a,
    R: TableColumnsServicePort + 'a,
    W: RowWriteServicePort + 'a,
    const N: usize,
> From<(&'a Scan<B>, &'a L, &'a R, [&'a R; N], &'a mut W)> for Scan<B::Pair<'a, L, R, W, N>>
{
    fn from(
        (policy, left, right, related, writer): (&'a Scan<B>, &'a L, &'a R, [&'a R; N], &'a mut W),
    ) -> Self {
        Self(
            (policy.0.pair_policy(), left, right, related, writer).into(),
            policy.1.clone(),
        )
    }
}
impl<'a, T: PairedColumnsServicePort<'a, N>, const N: usize> PairedColumnsServicePort<'a, N>
    for Scan<T>
{
    type Kit = T::Kit;
    type Probes = T::Probes;
    fn probes(&self) -> &'a T::Probes {
        self.0.probes()
    }
    type Left = T::Left;
    type Right = T::Right;
    type Writer = T::Writer;
    type Matcher = T::Matcher;
    fn recorder(&self) -> &'a Self::Kit {
        self.1
            .measure("operators.columns.recorder".into(), || self.0.recorder())
    }
    fn matcher(&self) -> &'a Self::Matcher {
        self.0.matcher()
    }
    fn active_pair(&mut self) -> PairIo<'a, '_, Self::Left, Self::Right, Self::Writer, N> {
        self.1.measure("operators.columns.active_pair".into(), || {
            self.0.active_pair()
        })
    }
    fn copy_matching(
        &mut self,
        order: &[ColumnNumber],
        expected: RowHit,
    ) -> Result<(), OperatorFault> {
        self.1
            .measure_result("operators.columns.copy_matching".into(), || {
                self.0.copy_matching(order, expected)
            })
    }
}
impl<T: OrderedMatchGroupsServicePort> OrderedMatchGroupsServicePort for Scan<T> {
    type Policy = Self;
    fn group_policy(&self) -> &Self {
        self
    }
    type Pair<'a, 'scan, S>
        = Scan<T::Pair<'a, 'scan, S>>
    where
        Self: 'a,
        'scan: 'a,
        S: PairedColumnsServicePort<
                'scan,
                0,
                Right = <S as PairedColumnsServicePort<'scan, 0>>::Left,
            > + 'a;
}
impl<'a, 'scan, T: OrderedMatchGroupsServicePort + 'a, S> From<(&'a Scan<T>, &'a mut S)>
    for Scan<T::Pair<'a, 'scan, S>>
where
    'scan: 'a,
    S: PairedColumnsServicePort<'scan, 0, Right = <S as PairedColumnsServicePort<'scan, 0>>::Left>
        + 'a,
{
    fn from((policy, session): (&'a Scan<T>, &'a mut S)) -> Self {
        Self(
            T::Pair::from((policy.0.group_policy(), session)),
            policy.1.clone(),
        )
    }
}
impl<T: OrderedPairServicePort> OrderedPairServicePort for Scan<T> {
    fn pair_rows(
        &mut self,
        left: &Input<'_>,
        right: &Input<'_>,
        output: &[OutputColumn],
        pairing: Pairing<'_>,
        excluded: FileScope<'_>,
    ) -> Result<(), OperatorFault> {
        self.1
            .measure_result("operators.columns.pair_rows".into(), || {
                self.0.pair_rows(left, right, output, pairing, excluded)
            })
    }
}

/// Exercise one render dispatch over six captured expression responses.
pub(crate) struct RenderPolicy;
impl WorkerCase for RenderPolicy {
    const KIND: OperatorName = OperatorName::RenderSyntax;
    const OPERATION: OperationId = OperationId::new("policy.render");
    type Observer = RecordingKit;
    fn observer(kit: RecordingKit) -> RecordingKit {
        kit
    }
}
/// Exercise the lazy writer on the rows selected by group minimum.
pub(crate) struct GatherPolicy;
impl WorkerCase for GatherPolicy {
    const KIND: OperatorName = OperatorName::GroupMin;
    const OPERATION: OperationId = OperationId::new("policy.gather");
    type Observer = RecordingKit;
    fn observer(kit: RecordingKit) -> RecordingKit {
        kit
    }
}
impl<B: GroupWorkerServicePort> GroupWorkerServicePort for Scan<B> {
    type Groups = B::Groups;
    fn row_groups(&self) -> &Self::Groups {
        self.0.row_groups()
    }
}
impl<B: UnaryBindingServicePort> ObservationServicePort for Scan<B> {
    type Kit = B::Kit;
    fn operation_observer(&self) -> &Self::Kit {
        self.0.operation_observer()
    }
}

impl<B: UnaryBindingServicePort> UnaryBindingServicePort for Scan<B> {
    type Dictionary = B::Dictionary;
    type Occurrences = B::Occurrences;
    fn capture_dictionary(&self) -> &Self::Dictionary {
        self.0.capture_dictionary()
    }
    fn occurrence_sink(&self) -> &Self::Occurrences {
        self.0.occurrence_sink()
    }
    type Graph = B::Graph;
    fn graph_reads(&self) -> &Self::Graph {
        self.0.graph_reads()
    }

    type Dispatch<'a, S, F, W>
        = Scan<B::Dispatch<'a, S, F, W>>
    where
        Self: 'a,
        S: TableReadServicePort + 'a,
        F: FileResourcesServicePort + 'a,
        W: RowWriteServicePort + 'a;
}
impl<
    'a,
    B: UnaryBindingServicePort,
    S: TableReadServicePort + 'a,
    F: FileResourcesServicePort + 'a,
    W: RowWriteServicePort + 'a,
> From<(&'a Scan<B>, &'a S, &'a mut F, &'a mut W, UnaryScratch<'a>)>
    for Scan<B::Dispatch<'a, S, F, W>>
{
    fn from(
        (binding, source, file, writer, scratch): (
            &'a Scan<B>,
            &'a S,
            &'a mut F,
            &'a mut W,
            UnaryScratch<'a>,
        ),
    ) -> Self {
        Scan(
            B::Dispatch::from((&binding.0, source, file, writer, scratch)),
            binding.1.clone(),
        )
    }
}
impl<D: UnaryDispatchServicePort> UnaryDispatchServicePort for Scan<D> {
    type Writer = D::Writer;
    fn render(self, args: &RenderSyntaxArguments, shape: &Shape) -> Result<(), OperatorFault>
    where
        Self::Writer: TableWriteServicePort,
    {
        self.1.measure_result("operators.unary.render".into(), || {
            self.0.render(args, shape)
        })
    }
    fn columns(self, step: UnaryStep<'_>, shape: &Shape) -> Result<(), OperatorFault>
    where
        Self::Writer: TableWriteServicePort,
    {
        UnaryDispatchServicePort::columns(self.0, step, shape)
    }
    fn rows(self, step: UnaryStep<'_>, context: &UnaryContext<'_>) -> Result<(), OperatorFault> {
        UnaryDispatchServicePort::rows(self.0, step, context)
    }
}
impl<B: WritersServicePort> WritersServicePort for Scan<B> {
    type Kit = B::Kit;
    fn observer(&self) -> &Self::Kit {
        self.0.observer()
    }
    type Session<'a, S>
        = Scan<B::Session<'a, S>>
    where
        Self: 'a,
        S: Tables + 'a;
    type Writer<'a, S>
        = Scan<B::Writer<'a, S>>
    where
        Self: 'a,
        S: Tables + 'a;
}
impl<'a, W: WritersServicePort, S: Tables> From<(&'a Scan<W>, FrameLoan<&'a mut FileBuffers<S>>)>
    for Scan<W::Session<'a, S>>
{
    fn from((binding, frame): (&'a Scan<W>, FrameLoan<&'a mut FileBuffers<S>>)) -> Self {
        Self(W::Session::from((&binding.0, frame)), binding.1.clone())
    }
}
impl<S: Tables, T: WriterSessionServicePort<S>> WriterSessionServicePort<S> for Scan<T> {
    fn writer(self, node: PlanNodeId, room: RowCount) -> Result<S::Writer, OperatorFault> {
        self.0.writer(node, room)
    }
    fn temporary_writer(
        &mut self,
        slot: WriterSlot,
        shape: &Shape,
        room: RowCount,
    ) -> Result<S::Writer, OperatorFault> {
        self.0.temporary_writer(slot, shape, room)
    }
    fn empty_source(&mut self, node: PlanNodeId, shape: &Shape) -> Result<S::Table, OperatorFault> {
        self.0.empty_source(node, shape)
    }
    fn ensure_output_slot(&mut self, writer: WriterSlot, shape: &Shape) -> PreparedShapeId {
        self.0.ensure_output_slot(writer, shape)
    }
    fn gather_keys(
        &mut self,
        shape: &Shape,
        read: &S::Reader<'_>,
        column: ColumnNumber,
        keys: S::DistinctKeys,
    ) -> Result<S::Table, OperatorFault> {
        self.0.gather_keys(shape, read, column, keys)
    }
    fn gather_keys_ordered(
        &mut self,
        shape: &Shape,
        read: &S::Reader<'_>,
        column: ColumnNumber,
        keys: S::DistinctKeys,
        policy: NullKeyPolicy,
    ) -> Result<S::Table, OperatorFault> {
        self.0
            .gather_keys_ordered(shape, read, column, keys, policy)
    }
    fn prepared_shape(&self, node: PlanNodeId) -> Result<PreparedShapeId, OperatorFault> {
        self.0.prepared_shape(node)
    }
}
impl<'a, B: WritersServicePort, S: Tables + 'a>
    From<(&'a Scan<B>, &'a mut S, &'a S::Prepared, RowCount)> for Scan<B::Writer<'a, S>>
{
    fn from(
        (binding, store, shape, room): (&'a Scan<B>, &'a mut S, &'a S::Prepared, RowCount),
    ) -> Self {
        Scan(
            B::Writer::from((&binding.0, store, shape, room)),
            binding.1.clone(),
        )
    }
}
impl<W: WorkerOutputServicePort> WorkerOutputServicePort for Scan<W> {
    type Table = W::Table;
    fn finish_lazy(
        self,
        outcome: Result<(), OperatorFault>,
    ) -> Result<WrittenTable<Self::Table>, OperatorFault> {
        self.0.finish_lazy(outcome)
    }
    fn finish_lazy_table(
        self,
        outcome: Result<(), OperatorFault>,
    ) -> Result<Self::Table, OperatorFault> {
        self.0.finish_lazy_table(outcome)
    }
}
impl<W: ProjectionWriterServicePort> ProjectionWriterServicePort for Scan<W> {
    type Sink = W::Sink;
    fn projection(&mut self) -> &mut Self::Sink {
        self.0.projection()
    }
}
impl<W: RowWriteServicePort> RowWriteServicePort for Scan<W> {
    fn row(&mut self, cells: &[CellWord]) {
        self.0.row(cells);
    }
    fn project_row(
        &mut self,
        row: ProjectedRow<
            impl ExactSizeIterator<Item = CellKind>,
            impl ExactSizeIterator<Item = CellWord>,
        >,
    ) {
        self.0.project_row(row);
    }
    fn gather(
        &mut self,
        columns: impl ExactSizeIterator<Item = impl Iterator<Item = CellWord>>,
        rows: RowCount,
    ) {
        self.1.measure("operators.output.gather".into(), || {
            self.0.gather(columns, rows);
        });
    }
    fn append(
        &mut self,
        columns: impl ExactSizeIterator<Item = impl Iterator<Item = CellWord>>,
        rows: RowCount,
    ) {
        self.0.append(columns, rows);
    }
}
