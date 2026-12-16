//! Evaluate demanded producers in dependency order.
use super::interface::RunDriverServicePort;
use crate::active_kernel;
use crate::active_kernel::interface::ActiveKernelServicePort as _;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::file_run::interface::FileRunServicePort;
use crate::kernels::interface::KernelsServicePort;
use crate::kernels::types::KernelRun;
use crate::operator_catalog::errors::OperatorFault;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prefix::interface::PrefixServicePort as _;
use crate::prepare::types::StepScope;
use crate::prepare::types::{Consumers, EmissionMode, PreparedProgram};
use crate::run::concepts::evaluate::interface::EvaluateServicePort;
use crate::run::concepts::evaluate::service as evaluate;
use crate::run::concepts::frame_accounting::interface::FrameAccountingServicePort as _;
use crate::run::concepts::inputs::service as inputs;
use crate::run::concepts::inputs::service::{
    fill_and_read_fact, lent_relation, read_filled_fact, read_held,
};
use crate::run::concepts::worker_recipe::interface::WorkerRecipeServicePort as _;
use crate::run::types::Publication;
use crate::run::types::RunPhase;
use crate::run::types::{FileBuffers, NodeRows, NodeTable, TableHandle};
use crate::steps::types::NodeAddress;
use crate::steps::types::PlanNodeId;
use crate::stops::concepts::decision::interface::DecisionServicePort as _;
use crate::stops::interface::StopsServicePort;
use crate::stops::types::StopAnswer;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use instrumentation::Instruments;
use instrumentation::MeasurementCount;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::types::Count;
use ryo_table::table::types::{CellWord, RowCount};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::types::Presence;
/// Immutable collaborators shared by every demanded node.
pub(super) struct RunDriverService<K, T, E, I> {
    /// Bind and execute prepared operations.
    kernels: K,
    /// Detect empty results before demanding upstream inputs.
    stops: T,
    /// Publish node results into the active worker frame.
    evaluator: E,
    /// Record nested producer calls and their row counts.
    instruments: I,
}

impl<K, T, E: EvaluateServicePort, I: Instruments> RunDriverService<K, T, E, I> {
    /// Retain the selected collaborators for recursive producer calls.
    pub(super) fn new(kernels: K, stops: T, evaluator: E, instruments: I) -> Self {
        Self {
            kernels,
            stops,
            evaluator,
            instruments,
        }
    }
}

/// Build the single `ROWS_OUT` instrumentation count payload.
fn rows_out_count(count: RowCount) -> [MeasurementCount; 1] {
    [MeasurementCount {
        name: crate::run::constants::ROWS_OUT.into(),
        value: u64::try_from(usize::from(count)).unwrap_or(u64::MAX).into(),
    }]
}

/// Maximum cell count (`rows * width.max(1)`) retained until `request_ended` for cross-file
/// single-consumer intermediates so caller-side small-node reuse memos can still inspect them.
const CROSS_FILE_RELEASE_MIN_CELLS: usize = 128;

/// Release materialized single-consumer intermediate tables whose sole consumer is `node` (and
/// which are not protected) once `node` has completed and dropped its frame readers.
///
/// In `RunPhase::File(_)` only file-local intermediates (`StepScope::PerFile`) are released from
/// `state.frame`; request-wide constants stay alive across files. In `RunPhase::AfterLastFile(_)`
/// all evaluated nodes reside in `state.constants`, so unprotected owned single-consumer
/// intermediates larger than `CROSS_FILE_RELEASE_MIN_CELLS` are released promptly instead of
/// accumulating until `request_ended`, while tiny tables (`<= 128` cells) remain available for
/// request-end reuse memoization.
fn release_single_consumers<S>(
    program: &PreparedProgram,
    node: PlanNodeId,
    phase: &RunPhase<'_>,
    buffers: &mut FileBuffers<S>,
) where
    S: Tables,
{
    if program.as_ref().emission != EmissionMode::Declared {
        return;
    }
    let Ok(bound) = evaluate::bound_node(program, node) else {
        return;
    };
    let cross_file = matches!(phase, RunPhase::AfterLastFile(_));
    let state = &mut buffers.scratch;
    for &input in &bound.inputs {
        if input == node || state.protected.contains(&input) {
            continue;
        }
        let ordinal = NodeAddress::from(input).0;
        let Some(producer) = program.as_ref().nodes.get(ordinal) else {
            continue;
        };
        if producer.consumers != Consumers::Single {
            continue;
        }
        if cross_file {
            let should_release = match state.constants.get(&input) {
                Some(NodeTable::Materialized(TableHandle::Owned(table))) => {
                    let reader = buffers.store.read(table);
                    usize::from(reader.rows()).saturating_mul(usize::from(reader.width()).max(1))
                        > CROSS_FILE_RELEASE_MIN_CELLS
                }
                _ => false,
            };
            if should_release
                && let Some(NodeTable::Materialized(TableHandle::Owned(table))) =
                    state.constants.remove(&input)
            {
                buffers.store.release(table);
            }
            continue;
        }
        if producer.lifetime != StepScope::PerFile {
            continue;
        }
        let slot_idx = usize::try_from(
            crate::run::concepts::inputs::service::frame_slot_of(
                &state.coloring,
                &state.protected,
                input,
            )
            .0,
        )
        .unwrap_or(usize::MAX);
        if let Some(entry) = state.frame.get_mut(slot_idx)
            && entry.owner == input
            && matches!(entry.value, NodeTable::Materialized(_))
            && let NodeTable::Materialized(handle) =
                std::mem::replace(&mut entry.value, NodeTable::Absent)
        {
            entry.owner = PlanNodeId::from(u32::MAX);
            if let TableHandle::Owned(table) = handle {
                buffers.store.release(table);
            }
        }
    }
}

/// Count materialized output rows after an evaluation attempt for run-level instrumentation.
fn published_rows<S>(
    buffers: &FileBuffers<S>,
    node: PlanNodeId,
    outcome: &Result<(), OperatorFault>,
) -> RowCount
where
    S: Tables,
{
    match (outcome.is_ok(), buffers.rows(node)) {
        (true, NodeRows::Materialized(reader)) => reader.rows(),
        _ => 0.into(),
    }
}

/// Evaluate one demanded node inside `FileRunServicePort::run` or `FileRunServicePort::as_of_excluding`.
macro_rules! evaluate_demanded {
    ($self:expr, $program:expr, $node:expr, $buffers:expr, $inputs:expr, $resources:expr, $excluded:expr) => {{
        let excluded: Option<&[CellWord]> = $excluded;
        let start = $self.instruments.enter(crate::run::constants::RUN.into());
        let mark = Count::from($buffers.scratch.temporaries.len());
        let mut evaluated = false;
        let outcome = (|| -> Result<(), OperatorFault> {
            if excluded.is_none()
                && !matches!(inputs::stored(&$buffers.scratch, $node), NodeTable::Absent)
            {
                return Ok(());
            }
            evaluated = true;
            let bound =
                evaluate::bound_node($program, $node).map_err(|_err| OperatorFault::NotRun)?;
            let lifetime = evaluate::node_lifetime(bound, &$inputs.phase());
            if let Some(fault) = &bound.fault {
                return Err(fault.clone());
            }
            if $self
                .stops
                .for_file($buffers, $inputs, $resources)
                .stopped($program, $node)
                == StopAnswer::Empty
            {
                $self
                    .evaluator
                    .install($buffers, $node, Publication(NodeTable::Empty), lifetime);
                return Ok(());
            }
            if excluded.is_none()
                && let Some(output) = $self
                    .stops
                    .prefix()
                    .try_materialize($program, $node, $buffers, $inputs, $resources)?
            {
                let output = match output {
                    NodeTable::Materialized(table) => {
                        NodeTable::Materialized(TableHandle::Owned(table))
                    }
                    NodeTable::Empty => NodeTable::Empty,
                    NodeTable::Absent => NodeTable::Absent,
                };
                $self
                    .evaluator
                    .install($buffers, $node, Publication(output), lifetime);
                $buffers.store.count_run(&mut $buffers.scratch, $node);
                return Ok(());
            }
            let frame_slots = [const { std::cell::OnceCell::new() }; 2];
            let primary_reader = if let Some(&crate::prepare::types::Producer::Node(producer)) =
                crate::prepare::concepts::stop_meta::service::frame_gate_producer($program, bound)
            {
                let reader = if let Some(source) =
                    lent_relation($program, producer, &$buffers.scratch, &$inputs.phase())
                {
                    if $buffers.scratch.fills.contains(&source.relation) {
                        read_filled_fact($buffers, $inputs, source, &frame_slots[0])?
                    } else {
                        let fill = $self.instruments.enter(crate::run::constants::FILL.into());
                        let filled = fill_and_read_fact(
                            $buffers,
                            $inputs,
                            $resources,
                            source,
                            &frame_slots[0],
                        );
                        let rows_filled = filled.as_ref().map_or(
                            RowCount::from(0),
                            ryo_table::stored_read::interface::StoredReadServicePort::rows,
                        );
                        $self.instruments.leave(fill, &rows_out_count(rows_filled));
                        filled?
                    }
                } else {
                    DemandService::from(($self, &mut *$buffers, &mut *$inputs, &mut *$resources))
                        .run($program, producer)?;
                    match $buffers.table(producer) {
                        NodeTable::Empty => {
                            $self.evaluator.install(
                                $buffers,
                                $node,
                                Publication(NodeTable::Empty),
                                lifetime,
                            );
                            $buffers.store.count_run(&mut $buffers.scratch, $node);
                            return Ok(());
                        }
                        NodeTable::Absent => return Err(OperatorFault::NotRun),
                        NodeTable::Materialized(tbl) => {
                            read_held(&$buffers.store, &frame_slots[0], tbl)?
                        }
                    }
                };
                if usize::from(reader.rows()) == 0 {
                    $self.evaluator.install(
                        $buffers,
                        $node,
                        Publication(NodeTable::Empty),
                        lifetime,
                    );
                    $buffers.store.count_run(&mut $buffers.scratch, $node);
                    return Ok(());
                }
                Some(reader)
            } else {
                None
            };
            let step = if let Some(found) =
                $buffers
                    .store
                    .cached_recipe(&mut $buffers.scratch, $node, bound)
            {
                found
            } else {
                let shapes = bound.source_shapes.iter().collect::<Vec<_>>();
                let built = $self.kernels.prepare(
                    $program,
                    $node,
                    &shapes,
                    $inputs.kind_words(),
                    $resources.symbols(),
                )?;
                $buffers
                    .store
                    .store_recipe(&mut $buffers.scratch, $node, bound, built)?
            };
            let kernel_start = $self.instruments.enter(
                crate::run::types::OperatorsPoint::Kernel(step.as_ref().as_ref().name).into(),
            );
            let run = KernelRun {
                program: $program,
                node: $node,
                buffers: $buffers,
                excluded,
                frame_slots: &frame_slots,
                primary_reader,
                rows_in: 0_u64.into(),
                output: NodeTable::Absent,
            };
            let result = active_kernel::factory::new(&$self.kernels, $self, $inputs, $resources)
                .kernel(&step, run);
            let rows_out = $buffers.store.output_rows(&result.output);
            $self.instruments.leave(
                kernel_start,
                &[
                    MeasurementCount {
                        name: crate::run::constants::ROWS_IN.into(),
                        value: result.rows_in,
                    },
                    rows_out_count(rows_out)[0],
                ],
            );
            if let Err(fault) = result.answer {
                if let NodeTable::Materialized(TableHandle::Owned(table)) = result.output {
                    $buffers.store.release(table);
                }
                return Err(fault);
            }
            if matches!(result.output, NodeTable::Absent) {
                return Err(OperatorFault::NotRun);
            }
            $self
                .evaluator
                .install($buffers, $node, Publication(result.output), lifetime);
            $buffers.store.count_run(&mut $buffers.scratch, $node);
            Ok(())
        })();
        $buffers
            .store
            .release_temporaries(&mut $buffers.scratch, mark);
        if evaluated && excluded.is_none() && outcome.is_ok() {
            let phase = $inputs.phase();
            release_single_consumers($program, $node, &phase, $buffers);
        }
        let count = published_rows($buffers, $node, &outcome);
        $self.instruments.leave(start, &rows_out_count(count));
        outcome
    }};
}

impl<Store, K, T, E, I> RunDriverServicePort<Store> for RunDriverService<K, T, E, I>
where
    Store: Tables,
    K: KernelsServicePort<Store>,
    T: StopsServicePort<Store>,
    E: EvaluateServicePort + Sync,
    I: Instruments,
{
    type Prefix = T::Prefix;
    fn prefix(&self) -> &Self::Prefix {
        self.stops.prefix()
    }
    type Demand<'a, P, R>
        = DemandService<'a, Self, Store, P, R>
    where
        Self: 'a,
        Store: 'a,
        P: PlanInputsServicePort<Store> + 'a,
        R: FileResourcesServicePort + 'a;
}

/// The active driver holds the exclusive worker frame for a complete demand chain.
pub(super) struct DemandService<'a, D, S: Tables, P, R> {
    /// Policies shared by recursive requests.
    driver: &'a D,
    /// Output slots and reusable kernel scratch.
    buffers: &'a mut FileBuffers<S>,
    /// Relations for the current file.
    inputs: &'a mut P,
    /// Symbols and other file resources.
    resources: &'a mut R,
}
impl<'a, D, S: Tables, P, R> From<(&'a D, &'a mut FileBuffers<S>, &'a mut P, &'a mut R)>
    for DemandService<'a, D, S, P, R>
{
    fn from(
        (driver, buffers, inputs, resources): (&'a D, &'a mut FileBuffers<S>, &'a mut P, &'a mut R),
    ) -> Self {
        Self {
            driver,
            buffers,
            inputs,
            resources,
        }
    }
}
impl<Store, K, T, E, I, P, R> FileRunServicePort
    for DemandService<'_, RunDriverService<K, T, E, I>, Store, P, R>
where
    Store: Tables,
    K: KernelsServicePort<Store>,
    T: StopsServicePort<Store>,
    E: EvaluateServicePort + Sync,
    I: Instruments,
    P: PlanInputsServicePort<Store>,
    R: FileResourcesServicePort,
{
    type Table = Store::Table;
    fn run(&mut self, program: &PreparedProgram, node: PlanNodeId) -> Result<(), OperatorFault> {
        let (driver, buffers, inputs, resources) = (
            self.driver,
            &mut *self.buffers,
            &mut *self.inputs,
            &mut *self.resources,
        );
        evaluate_demanded!(driver, program, node, buffers, inputs, resources, None)
    }
    fn as_of_excluding(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
        excluded_files: &[CellWord],
    ) -> Result<(), OperatorFault> {
        if !matches!(
            evaluate::bound_node(program, node)
                .map_err(|_err| OperatorFault::NotRun)?
                .call,
            crate::operator_catalog::types::OperatorCall::AsOf(_)
        ) {
            return Err(OperatorFault::WrongOperation);
        }
        let (driver, buffers, inputs, resources) = (
            self.driver,
            &mut *self.buffers,
            &mut *self.inputs,
            &mut *self.resources,
        );
        evaluate_demanded!(
            driver,
            program,
            node,
            buffers,
            inputs,
            resources,
            Some(excluded_files)
        )
    }
    fn stopped(&mut self, program: &PreparedProgram, node: PlanNodeId) -> StopAnswer {
        self.driver
            .stops
            .for_file(self.buffers, self.inputs, self.resources)
            .stopped(program, node)
    }

    fn is_known_empty(&mut self, program: &PreparedProgram, node: PlanNodeId) -> Presence {
        self.driver.stops.prefix().is_known_empty(
            program,
            node,
            &mut self.buffers.scratch,
            self.inputs,
            self.resources,
        )
    }
    fn try_materialize(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
    ) -> Result<NodeTable<Self::Table>, OperatorFault> {
        Ok(self
            .driver
            .stops
            .prefix()
            .try_materialize(program, node, self.buffers, self.inputs, self.resources)?
            .unwrap_or(NodeTable::Absent))
    }
}
