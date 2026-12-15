//! Primary cross-file evaluation contract (`CrossFileServicePort`).
use super::concepts::carry::types::{Handover, TransferVocabulary};
use super::concepts::population::service::ProjectPopulation;
use super::concepts::population::types::ClosedPopulations;
use super::concepts::source_read::interface::CrossFileSource;
use super::errors::CrossFileError;
use super::types::{BudgetCheck, CrossFileAnswers, CrossFileRun, Handovers, ProjectInputs};
use crate::scan::concepts::answers::types::AbsentWord;
use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::interface::CrossFileSink;
use instrumentation::Instruments;
use ryo_language::{FileProject, SymbolTable, ToolMessage};
use ryo_operators::RuleOrdinal;
use ryo_programs::Programs;
use ryo_relations::form::interface::FormSessionsServicePort;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::pack_tables::interface::PackTablesServicePort as PackTables;
use ryo_table::tables::interface::TablesServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Per-file population bound to the services selected for one cross-file coordinator.
type PopulationFor<C> = ProjectPopulation<
    <C as CrossFileServicePort>::Stores,
    <C as CrossFileServicePort>::Instruments,
    <C as CrossFileServicePort>::Symbols,
    <C as CrossFileServicePort>::Projector,
    <C as CrossFileServicePort>::Dictionaries,
>;

/// Owns the cross-file phase of a call: pre-scan per-file project population, shard handover
/// suffix finalization, and coordinator cross-file evaluation.
pub trait CrossFileServicePort: Send + Sync {
    /// Worker table store fixed by the injected factory.
    type Store: Tables;
    /// Shared factory for borrowing packed populations on any worker.
    type Stores: TablesServicePort<Store = Self::Store> + Send + Sync;
    /// Host table provider fixed by the composing edge.
    type Host: HostTables;
    /// Measuring adapter retained by owned per-file project populations.
    type Instruments: Instruments;
    /// Project population word operations.
    type Dictionaries: InternServicePort<Instruments = Self::Instruments>;
    /// Language symbol table reader retained by owned per-file project populations.
    type Symbols: SymbolTable + Send + Sync;
    /// Selected projector for live typed project batches.
    type Projector: FormSessionsServicePort + Send + Sync + Clone;

    /// Builds an owned per-file project population for `selected` rules before files are scanned.
    fn project_population<O>(
        &self,
        programs: &Programs,
        selected: &[RuleOrdinal],
        inputs: ProjectInputs<'_, O>,
    ) -> PopulationFor<Self>
    where
        O: FileProject;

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
    ) -> impl CrossFileSink<Self::Store, Self::Instruments> + 'a;

    /// Finalizes one shard's transfer dictionary suffix after all file sink borrows have ended.
    fn receive(&self, handover: &mut Handover<Self::Store>);

    /// Joins worker handovers in file order, collects or reuses closed project populations,
    /// spreads cross-file evaluation across shards, and releases carried tables inside the call.
    ///
    /// # Errors
    ///
    /// Returns [`CrossFileError::WorkersFailed`] when workers fail or [`CrossFileError::MemoryRead`]
    /// when a budget measurement read fails.
    fn cross_file<O>(
        &self,
        run: CrossFileRun<'_, Self::Host, O>,
        handed: Handovers<Self::Store>,
        retained: &mut ClosedPopulations<<Self::Store as PackTables>::Packed>,
    ) -> Result<CrossFileAnswers<Self::Store>, CrossFileError>
    where
        O: FileProject + CrossFileSource;
}

/// The per-rule budget asked before each cross-file rule so pressure refuses a rule rather than
/// aborting the whole call.
pub trait RuleBudgetServicePort: Send + Sync {
    /// Answers whether `rule` fits the budget now; asked once per cross-file rule.
    ///
    /// # Errors
    ///
    /// Returns [`ToolMessage`] when reading the underlying budget measurement fails.
    fn check(&self, rule: RuleOrdinal) -> Result<BudgetCheck, ToolMessage>;
}
