//! Evaluate demanded producers in dependency order.
use super::concepts::demand::interface::DemandServicePort;
use super::concepts::demand::types::GateReader;
use super::interface::RunDriverServicePort;
use crate::active_kernel::interface::ActiveKernelSessionServicePort as _;
use crate::fact_reader::interface::FactReaderServicePort as _;
use crate::fact_selection::interface::FactSelectionServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::file_run::interface::FileSessionServicePort;
use crate::frame_owner::types::FrameLoan;
use crate::kernels::interface::KernelsServicePort;
use crate::kernels::types::KernelRun;
use crate::observation::interface::ObservationServicePort;
use crate::operator_catalog::collections::operators::ordered_match::types::FileScope;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prefix::interface::PrefixServicePort;
use crate::prefix::types::PrefixResolution;
use crate::prefix_file::interface::PrefixFileServicePort as _;
use crate::prepare::schema::FrameGate;
use crate::prepare::types::BoundNode;
use crate::prepare::types::Producer;
use crate::prepare::types::StepScope;
use crate::prepare::types::{Consumers, EmissionMode, PreparedProgram};
use crate::run::concepts::frame_access::interface::FrameAccessServicePort;
use crate::run::concepts::frame_accounting::interface::FrameAccountingServicePort as _;
use crate::run::concepts::input_store::interface::InputStoreServicePort as _;
use crate::run::concepts::inputs::schema::ProducerLoan;
use crate::run::concepts::inputs::schema::StorageTable;
use crate::run::concepts::node_publication::interface::NodePublicationServicePort;
use crate::run::concepts::publication_session::interface::PublicationSessionServicePort as _;
use crate::run::concepts::recipe_session::interface::RecipeSessionServicePort as _;
use crate::run::concepts::recipe_session::schema::RecipeLookup;
use crate::run::concepts::worker_recipe::interface::WorkerRecipeServicePort;
use crate::run::schema::NodePhase;
use crate::run::schema::PhaseScope;
use crate::run::schema::ProgramNode;
use crate::run::types::FrameSlot;
use crate::run::types::OperatorsPoint;
use crate::run::types::Publication;
use crate::run::types::RunPhase;
use crate::run::types::{FileBuffers, NodeRows, NodeTable, TableHandle};
use crate::steps::schema::NodeAddress;
use crate::steps::types::PlanNodeId;
use crate::stop_file::interface::StopFileServicePort as _;
use crate::stops::interface::StopsServicePort;
use crate::stops::types::StopAnswer;
use instrumentation::Instruments;
use instrumentation::MeasurementCount;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::types::Count;
use ryo_table::table::types::{CellWord, RowCount};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::types::Presence;
use std::cell::OnceCell;

/// Immutable collaborators shared by every demanded node.
pub(super) struct RunDriverService<K, T, E, F, I> {
    /// Bind and execute prepared operations.
    kernels: K,
    /// Detect empty results before demanding upstream inputs.
    stops: T,
    /// Publish node results into the active worker frame.
    evaluator: E,
    /// Reader selected for direct and gated demands.
    facts: F,
    /// Record nested producer calls and their row counts.
    instruments: I,
}

impl<K, T, E: NodePublicationServicePort, F, I: Instruments> RunDriverService<K, T, E, F, I> {
    /// Retain the selected collaborators for recursive producer calls.
    pub(super) fn new(kernels: K, stops: T, evaluator: E, facts: F, instruments: I) -> Self {
        Self {
            kernels,
            stops,
            evaluator,
            facts,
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

impl<K, T, E, F, I: Instruments> ObservationServicePort for RunDriverService<K, T, E, F, I> {
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.instruments
    }
}
impl<Store, K, T, E, F: FactSelectionServicePort, I> RunDriverServicePort<Store>
    for RunDriverService<K, T, E, F, I>
where
    Store: Tables,
    K: KernelsServicePort<Store>,
    T: StopsServicePort<Store>,
    E: NodePublicationServicePort + Sync,
    I: Instruments,
{
    type Facts = F;
    fn fact_reader(&self) -> &Self::Facts {
        &self.facts
    }
    type Prefix = T::Prefix;
    fn prefix(&self) -> &Self::Prefix {
        self.stops.prefix()
    }
    type Demand<'a, P, R>
        = DemandChainService<'a, Self, Store, P, R>
    where
        Self: 'a,
        Store: 'a,
        P: PlanInputsServicePort<Store> + 'a,
        R: FileResourcesServicePort + 'a;
}

/// The active driver holds the exclusive worker frame for a complete demand chain.
pub(super) struct DemandChainService<'a, D: ObservationServicePort, S: Tables, P, R> {
    /// Policies shared by recursive requests.
    driver: &'a D,
    /// Recorder borrowed from this driver for the entire demand chain.
    instruments: &'a D::Kit,
    /// Output slots and reusable kernel scratch.
    frame: FrameLoan<&'a mut FileBuffers<S>>,
    /// Relations for the current file.
    inputs: &'a mut P,
    /// Symbols and other file resources.
    resources: &'a mut R,
}
impl<
    'a,
    D: RunDriverServicePort<S> + ObservationServicePort,
    S: Tables,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
> DemandChainService<'a, D, S, P, R>
{
    /// Retain the worker's observer and file borrows for this demand chain.
    pub(super) fn new<I>(
        instruments: &'a I,
        driver: &'a D,
        frame: FrameLoan<&'a mut FileBuffers<S>>,
        inputs: &'a mut P,
        resources: &'a mut R,
    ) -> Self
    where
        D: ObservationServicePort<Kit = I>,
        I: Instruments,
    {
        Self {
            driver,
            instruments,
            frame,
            inputs,
            resources,
        }
    }
}
impl<
    'a,
    D: RunDriverServicePort<S> + ObservationServicePort,
    S: Tables,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
>
    From<(
        &'a D,
        FrameLoan<&'a mut FileBuffers<S>>,
        &'a mut P,
        &'a mut R,
    )> for DemandChainService<'a, D, S, P, R>
{
    fn from(
        (driver, frame, inputs, resources): (
            &'a D,
            FrameLoan<&'a mut FileBuffers<S>>,
            &'a mut P,
            &'a mut R,
        ),
    ) -> Self {
        Self::new(
            driver.operation_observer(),
            driver,
            frame,
            inputs,
            resources,
        )
    }
}
impl<Store, K, T, E, F: FactSelectionServicePort, I, P, R> FileSessionServicePort
    for DemandChainService<'_, RunDriverService<K, T, E, F, I>, Store, P, R>
where
    Store: Tables,
    K: KernelsServicePort<Store>,
    T: StopsServicePort<Store>,
    E: NodePublicationServicePort + Sync,
    I: Instruments,
    P: PlanInputsServicePort<Store>,
    R: FileResourcesServicePort,
{
    type Table = Store::Table;
    fn run(&mut self, program: &PreparedProgram, node: PlanNodeId) -> Result<(), OperatorFault> {
        self.demand(program, node, FileScope::All)
    }
    fn as_of_excluding(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
        excluded_files: &[CellWord],
    ) -> Result<(), OperatorFault> {
        if !matches!(
            ProgramNode::try_from((program, NodeAddress::from(node)))
                .map(|bound| bound.0)
                .map_err(|_err| OperatorFault::NotRun)?
                .call,
            OperatorCall::AsOf(_)
        ) {
            return Err(OperatorFault::WrongOperation);
        }
        self.demand(program, node, FileScope::Excluding(excluded_files))
    }
    fn stopped(&mut self, program: &PreparedProgram, node: PlanNodeId) -> StopAnswer {
        T::File::from((
            self.driver.stops.decision(),
            self.driver.stops.prefix(),
            FrameLoan::from(&mut self.frame),
            &*self.inputs,
            &mut *self.resources,
        ))
        .stopped(program, node)
    }

    fn is_known_empty(&mut self, program: &PreparedProgram, node: PlanNodeId) -> Presence {
        <T::Prefix as PrefixServicePort>::File::from((
            self.driver.stops.prefix(),
            FrameLoan::from(&mut self.frame),
            &*self.inputs,
            &mut *self.resources,
        ))
        .probe_active_matcher(program, node)
    }
    fn try_materialize(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
    ) -> Result<PrefixResolution<NodeTable<Self::Table>>, OperatorFault> {
        <T::Prefix as PrefixServicePort>::File::from((
            self.driver.stops.prefix(),
            FrameLoan::from(&mut self.frame),
            &*self.inputs,
            &mut *self.resources,
        ))
        .materialize_active_matcher(program, node)
    }
}

impl<Store, K, T, E, F: FactSelectionServicePort, I, P, R> DemandServicePort<Store>
    for DemandChainService<'_, RunDriverService<K, T, E, F, I>, Store, P, R>
where
    Store: Tables,
    K: KernelsServicePort<Store>,
    T: StopsServicePort<Store>,
    E: NodePublicationServicePort + Sync,
    I: Instruments,
    P: PlanInputsServicePort<Store>,
    R: FileResourcesServicePort,
{
    /// Account for every demand, including a cache hit or a rejected node.
    fn demand(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
        excluded: FileScope<'_>,
    ) -> Result<(), OperatorFault> {
        let start = self.instruments.enter(crate::run::constants::RUN.into());
        let mark = Count::from(self.frame.0.scratch.temporaries.len());
        let unfiltered = matches!(excluded, FileScope::All);
        let cached = unfiltered
            && !matches!(
                StorageTable::from((&self.frame.0.scratch, node)).0,
                NodeTable::Absent
            );
        let outcome = if cached {
            Ok(())
        } else {
            self.compute(program, node, excluded)
        };
        <E::Recipes as WorkerRecipeServicePort>::Session::from((
            self.driver.evaluator.recipes(),
            FrameLoan::from(&mut self.frame),
        ))
        .release_temporaries(mark);
        if !cached && unfiltered && outcome.is_ok() {
            self.release_single_consumers(program, node);
        }
        let count = match (outcome.is_ok(), NodeRows::from((&*self.frame.0, node))) {
            (true, NodeRows::Materialized(reader)) => reader.rows(),
            _ => 0.into(),
        };
        self.instruments.leave(start, &rows_out_count(count));
        outcome
    }
    /// Reject invalid nodes before consulting file state or preparing the physical step.
    fn compute(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
        excluded: FileScope<'_>,
    ) -> Result<(), OperatorFault> {
        let bound = ProgramNode::try_from((program, NodeAddress::from(node)))
            .map(|bound| bound.0)
            .map_err(|_err| OperatorFault::NotRun)?;
        let lifetime = PhaseScope::from(NodePhase(bound, &self.inputs.phase())).0;
        if let Some(fault) = &bound.fault {
            return Err(fault.clone());
        }
        if self.stopped(program, node) == StopAnswer::Empty {
            E::Session::from((&self.driver.evaluator, FrameLoan::from(&mut self.frame))).install(
                node,
                Publication(NodeTable::Empty),
                lifetime,
            );
            return Ok(());
        }
        if matches!(excluded, FileScope::All)
            && let PrefixResolution::Ready(output) = self.try_materialize(program, node)?
        {
            let output = match output {
                NodeTable::Materialized(table) => {
                    NodeTable::Materialized(TableHandle::Owned(table))
                }
                NodeTable::Empty => NodeTable::Empty,
                NodeTable::Absent => NodeTable::Absent,
            };
            E::Session::from((&self.driver.evaluator, FrameLoan::from(&mut self.frame))).install(
                node,
                Publication(output),
                lifetime,
            );
            self.count_run(node);
            return Ok(());
        }

        self.execute_bound_node(program, node, bound, lifetime, excluded)
    }
    /// Open the producer in this node's local slot, evaluating it only when no fact can be borrowed.
    fn gate<'t>(
        &mut self,
        program: &PreparedProgram,
        producer: PlanNodeId,
        slot: &'t OnceCell<Store::Table>,
    ) -> Result<GateReader<Store::Reader<'t>>, OperatorFault>
    where
        Store: 't,
    {
        let reader = if let ProducerLoan::Lent(source) = ProducerLoan::from((
            program,
            producer,
            &self.frame.0.scratch,
            &self.inputs.phase(),
        )) {
            F::Session::from((
                self.driver.fact_reader(),
                FrameLoan::from(&mut self.frame),
                &mut *self.inputs,
                &mut *self.resources,
            ))
            .read_fact(source, slot)?
        } else {
            self.run(program, producer)?;
            match NodeTable::from((&*self.frame.0, producer)) {
                NodeTable::Empty => return Ok(GateReader::Empty),
                NodeTable::Absent => return Err(OperatorFault::NotRun),
                NodeTable::Materialized(tbl) => self.frame.0.store.read_held(slot, tbl)?,
            }
        };

        if usize::from(reader.rows()) != 0 {
            Ok(GateReader::Open(reader))
        } else {
            Ok(GateReader::Empty)
        }
    }
    /// Execute the physical step only if its gating input has rows.
    fn execute_bound_node(
        &mut self,
        program: &PreparedProgram,
        node: PlanNodeId,
        bound: &BoundNode,
        lifetime: StepScope,
        excluded: FileScope<'_>,
    ) -> Result<(), OperatorFault> {
        let frame_slots = [const { OnceCell::new() }; 2];
        let primary_reader = if let Some(&Producer::Node(producer)) =
            Option::<&Producer>::from(FrameGate(program, bound))
        {
            let GateReader::Open(reader) = self.gate(program, producer, &frame_slots[0])? else {
                E::Session::from((&self.driver.evaluator, FrameLoan::from(&mut self.frame)))
                    .install(node, Publication(NodeTable::Empty), lifetime);
                self.count_run(node);
                return Ok(());
            };
            Some(reader)
        } else {
            None
        };
        let step = {
            let mut recipes = <E::Recipes as WorkerRecipeServicePort>::Session::from((
                self.driver.evaluator.recipes(),
                FrameLoan::from(&mut self.frame),
            ));
            if let RecipeLookup::Hit(found) = recipes.cached_recipe(node, bound) {
                found
            } else {
                let built = self.driver.kernels.prepare_for_run(
                    program,
                    node,
                    self.inputs.kind_words(),
                    self.resources.symbols(),
                )?;
                recipes.store_recipe(node, bound, built)?
            }
        };
        let kernel_start = self
            .instruments
            .enter(OperatorsPoint::Kernel(step.as_ref().0.name).into());
        let run = KernelRun {
            program,
            node,
            excluded: match excluded {
                FileScope::All => None,
                FileScope::Excluding(files) => Some(files),
            },
            frame_slots: &frame_slots,
            rows_in: 0_u64.into(),
            output: NodeTable::Absent,
        };
        let result = K::Active::from((
            &self.driver.kernels,
            self.driver,
            &mut *self.inputs,
            &mut *self.resources,
            FrameLoan::from(&mut self.frame),
            primary_reader,
            run,
        ))
        .kernel(step.as_ref());
        let publication = Publication(result.output);
        let rows_out = <E::Recipes as WorkerRecipeServicePort>::Session::from((
            self.driver.evaluator.recipes(),
            FrameLoan::from(&mut self.frame),
        ))
        .output_rows(&publication);
        self.instruments.leave(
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
            if let NodeTable::Materialized(TableHandle::Owned(table)) = publication.0 {
                self.frame.0.store.release(table);
            }
            return Err(fault);
        }
        if matches!(publication.0, NodeTable::Absent) {
            return Err(OperatorFault::NotRun);
        }
        E::Session::from((&self.driver.evaluator, FrameLoan::from(&mut self.frame))).install(
            node,
            publication,
            lifetime,
        );
        self.count_run(node);
        Ok(())
    }
    /// Release materialized single-consumer intermediate tables whose sole consumer is `node` (and
    /// which are not protected) once `node` has completed and dropped its frame readers.
    ///
    /// In `RunPhase::File(_)` only file-local intermediates (`StepScope::PerFile`) are released from
    /// `state.frame`; request-wide constants stay alive across files. In `RunPhase::AfterLastFile(_)`
    /// all evaluated nodes reside in `state.constants`, so unprotected owned single-consumer
    /// intermediates larger than `CROSS_FILE_RELEASE_MIN_CELLS` are released promptly instead of
    /// accumulating until `request_ended`, while tiny tables (`<= 128` cells) remain available for
    /// request-end reuse memoization.
    fn release_single_consumers(&mut self, program: &PreparedProgram, node: PlanNodeId) {
        let buffers = &mut *self.frame.0;
        let phase = self.inputs.phase();
        if program.as_ref().emission != EmissionMode::Declared {
            return;
        }
        let Ok(bound) =
            ProgramNode::try_from((program, NodeAddress::from(node))).map(|bound| bound.0)
        else {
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
                        usize::from(reader.rows())
                            .saturating_mul(usize::from(reader.width()).max(1))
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
            let slot_idx =
                usize::try_from(FrameSlot::from((&state.coloring, &state.protected, input)).0)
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
}

impl<D: ObservationServicePort, S: Tables, P, R> FrameAccessServicePort
    for DemandChainService<'_, D, S, P, R>
{
    type Store = S;
    fn frame_state(&mut self) -> &mut FileBuffers<S> {
        self.frame.0
    }
}
