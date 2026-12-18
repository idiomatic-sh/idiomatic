//! Primary cross-file evaluation contract (`CrossFileServicePort`).

use super::types::ProjectReach;
use crate::cross_file::types::{ClosedPopulations, Handover, TransferVocabulary};

use super::errors::CrossFileError;
use super::types::{CrossFileAnswers, CrossFileRun, Handovers, ProjectInputs};
use crate::answers::types::AbsentWord;
use crate::source_read::interface::SourceReadServicePort;

use crate::host_tables::interface::HostTablesServicePort as HostTables;
use crate::project_tables::interface::ProjectTablesServicePort;
use crate::scan::interface::CrossFileSinkServicePort;
use instrumentation::Instruments;
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_programs::load::types::Programs;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::tables::interface::TablesServicePort as StoreFactory;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Owns the cross-file phase and the transfer to it from each worker.
pub trait CrossFileServicePort: Send + Sync {
    /// Project population owned for the duration of a scan.
    type Population: ProjectTablesServicePort<Self::Instruments> + PopulationReachServicePort;
    /// One worker's table implementation.
    type Store: Tables;
    /// Source of the worker's table storage.
    type Stores: StoreFactory<Store = Self::Store> + Send + Sync;
    /// Recorder chosen by the edge.
    type Instruments: Instruments;
    /// Worker symbol policy.
    type Dictionaries: InternServicePort<Instruments = Self::Instruments>;
    /// Bind live entry observation before building the population.
    type Project<'a, O>: From<(&'a Self, &'a O)> + ProjectSessionServicePort<Self::Population>
    where
        Self: 'a,
        O: FileProject + 'a;
    /// Bind each request's observer and host suppliers in request order.
    type Session<'a, H, O>: From<(&'a Self, CrossFileRun<'a, H, O>)>
        + CrossFileSessionServicePort<Self::Store>
    where
        Self: 'a,
        H: HostTables + 'a,
        O: FileProject + SourceReadServicePort + 'a;
    /// Opens one worker handover with the injected dictionary factory.
    fn handover(
        &self,
        prefix: &FrozenDictionary,
        absent: AbsentWord,
        vocabularies: &[TransferVocabulary<'_>],
    ) -> Handover<Self::Store>;

    /// Open the worker's per-file intake and borrow its handover until the sink drops.
    fn file<'a>(
        &'a self,
        handover: &'a mut Handover<Self::Store>,
    ) -> impl CrossFileSinkServicePort<Self::Store, Self::Instruments> + 'a;

    /// Finalizes one shard's transfer dictionary suffix after all file sink borrows have ended.
    fn receive(&self, handover: &mut Handover<Self::Store>);
}
/// Project layout preparation with the live entry observer bound.
pub trait ProjectSessionServicePort<P> {
    /// Resolve the selected rule layouts over this inventory.
    fn project_population(
        self,
        programs: &Programs,
        selected: &[RuleOrdinal],
        inputs: ProjectInputs<'_>,
    ) -> P;
}
/// One call’s cross-file evaluation.
pub trait CrossFileSessionServicePort<S: Tables> {
    /// Joins worker handovers in file order, collects or reuses closed project populations,
    /// spreads cross-file evaluation across shards, and releases carried tables inside the call.
    ///
    /// # Errors
    ///
    /// Returns [`CrossFileError::WorkersFailed`] when workers fail or [`CrossFileError::MemoryRead`]
    /// when a budget measurement read fails.
    fn cross_file(
        self,
        handed: Handovers<S>,
        retained: &mut ClosedPopulations<S::Packed>,
    ) -> Result<CrossFileAnswers<S::Answers>, CrossFileError>;
}

/// Routing decisions retained with each selected population.
pub trait PopulationReachServicePort {
    /// Check whether the rule can run on a single file.
    fn per_file(&self, rule: RuleOrdinal) -> ProjectReach;
}
