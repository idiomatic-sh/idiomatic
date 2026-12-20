//! Join worker populations and resolve operator inputs.
use super::types::InventoryPresence;
use super::types::JoinedFrontierTables;
use super::types::JoinedHandovers;
use super::types::PhaseInputs;
use super::types::PhaseResources;
use super::types::ShardPaths;
use crate::cross_file::concepts::framing::types::MissingFiles;
use crate::cross_file::concepts::last_reader::interface::HandoverRetentionServicePort;
use crate::cross_file::types::CollectedPopulation;
use crate::scan::errors::FileRefusal;
use crate::scan::types::BindingPlace;
use crate::scan::types::RequestPlace;
use instrumentation::Instruments;
use ryo_operators::file_resources::interface::FileResourcesServicePort as Resources;
use ryo_operators::plan_inputs::interface::PlanInputsServicePort as PlanInputs;
use ryo_operators::run::interface::RunServicePort;
use ryo_plan::partition::types::Cut;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::TextId;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;

/// Selected joining behavior for worker frames.
pub trait JoinedServicePort: Send + Sync {
    /// Recorder used for materialization.
    type Kit: Instruments;
    /// Borrow the selected recorder.
    fn observer(&self) -> &Self::Kit;
    /// Bind one worker for table synthesis and closed project materialization.
    type Session<'a, S, W>: From<(&'a Self, &'a mut W)> + JoinedSessionServicePort<S>
    where
        Self: 'a,
        S: Tables + 'a,
        W: RunServicePort<S> + 'a;
    /// Bind one worker and live handover retention for joining cut frontiers.
    type Frontiers<'a, S, W, R>: From<(&'a Self, &'a mut W, &'a R)> + JoinedFrontiersServicePort<S>
    where
        Self: 'a,
        S: Tables + 'a,
        W: RunServicePort<S> + 'a,
        R: HandoverRetentionServicePort<S> + 'a;
    /// Resolve file and frontier inputs in a worker frame.
    type Inputs<'a, S, T>: From<(&'a Self, PhaseInputs<'a, S, T>)> + PlanInputs<S>
    where
        Self: 'a,
        S: Tables + 'a,
        T: TreeLookupServicePort + 'a;
    /// Access a worker's file paths and words during a joined run.
    type Resources<'a, D>: From<(&'a Self, PhaseResources<'a, D>)> + Resources
    where
        Self: 'a,
        D: InternServicePort + 'a;
}

/// Join cut frontier blocks on a bound worker using live handover retention.
pub trait JoinedFrontiersServicePort<S: Tables> {
    /// Joins each crossing's packed pieces in `files` order into store-backed populations using
    /// `FileBuffers::population` without copying carried cells.
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal::Project`] when a frontier is missing/incomplete or [`FileRefusal::Table`]
    /// on provider/step shape mismatch or row-count overflow.
    fn build_joined_frontiers(
        self,
        cut: &Cut,
        files: &[FileId],
        binding: BindingPlace,
        request: RequestPlace,
        joined: &JoinedHandovers<S>,
    ) -> Result<JoinedFrontierTables<S::Table>, FileRefusal>;
}

/// Join one request's rows on the bound worker.
pub trait JoinedSessionServicePort<S: Tables> {
    /// Synthesizes the `filesystem.file` inventory table for a cross-file request, excluding absent
    /// files and refusing when all partitions were excluded over a nonempty inventory.
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal::Project`] when `admitted` is empty while `inventory_state` is `NonEmpty`.
    fn build_inventory_table(
        self,
        admitted: &[FileId],
        missing: &MissingFiles,
        inventory_state: InventoryPresence,
    ) -> Result<S::Table, FileRefusal>;
    /// Re-numbers a packed closed project relation into the active worker's file and word numbering
    /// and wraps it as a store-backed `S::Table`.
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal`] if interning a project path exceeds `u32::MAX`.
    fn materialize_project_table(
        self,
        relation: Relation,
        collected: &CollectedPopulation<S::Packed>,
        packed: &S::Packed,
        shard_paths: &mut ShardPaths<'_>,
        words: &mut Dictionary,
        absent: TextId,
    ) -> Result<S::Table, FileRefusal>;
}
