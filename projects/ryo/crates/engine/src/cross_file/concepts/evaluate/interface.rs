//! The `evaluate` contract.

use super::types::{PublishRequest, ReadyEntryInput};
use crate::completeness::interface::CompletenessServicePort;
use crate::cross_file::concepts::framing::interface::FramingServicePort;
use crate::cross_file::concepts::framing::types::{GroupMemos, WorkEntry};
use crate::cross_file::concepts::framing::types::{ShardData, ShardScratch};
use crate::cross_file::concepts::joined::types::JoinedHandovers;
use crate::cross_file::concepts::last_reader::interface::HandoverRetentionServicePort;
use crate::cross_file::concepts::readiness::interface::ReadinessServicePort;
use crate::cross_file::concepts::readiness::types::LocateCache;
use crate::cross_file::concepts::repeats::interface::RepeatsServicePort;
use crate::cross_file::concepts::repeats::types::EvaluatedMemo;
use crate::cross_file::errors::CrossFileError;
use crate::cross_file::types::CrossFileAnswer;
use crate::cross_file::types::ShardCount;
use crate::cross_file::types::ShardOrdinal;
use crate::host_tables::interface::HostTablesServicePort as HostTables;
use crate::rule_budget::types::BudgetCheck;
use crate::scan::types::RuleAnswer;
use crate::shard_spread::types::JobAnswers;
use crate::source_read::interface::SourceReadServicePort;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort as OperatorCatalog;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_tree::locate::interface::LocateServicePort;
use ryo_tree::trees::interface::TreesServicePort;

use crate::scan::errors::FileRefusal;
use instrumentation::Instruments;
use ryo_operators::run::interface::RunServicePort;
use ryo_table::tables::{interface::TablesServicePort as StoreFactory, types::WorkerShare};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Operations available to the cross-file coordinator.
pub trait EvaluateServicePort<F: StoreFactory>: Send + Sync {
    /// Selected locator.
    type Locate: LocateServicePort + Clone;
    /// Selected recorder.
    type Kit: Instruments;
    /// Selected cross-file framing collaborator.
    type Framing: FramingServicePort<Self::Kit>;
    /// Selected readiness collaborator validating request inputs before framing.
    type Readiness: ReadinessServicePort;
    /// Selected repeat memo and node reuse collaborator.
    type Repeats: RepeatsServicePort;
    /// Selected completeness and operator restriction collaborator.
    type Completeness: CompletenessServicePort + Send + Sync;
    /// Selected operator catalog.
    type Operators: OperatorCatalog;
    /// Selected tree lookup and empty-tree collaborator.
    type Trees: TreesServicePort;
    /// Selected dictionary collaborator.
    type Dictionaries: InternServicePort<Instruments = Self::Kit>;

    /// Borrow the selected framing collaborator.
    fn framing(&self) -> &Self::Framing;
    /// Borrow the selected readiness collaborator.
    fn readiness(&self) -> &Self::Readiness;
    /// Borrow the selected repeat memo collaborator.
    fn repeats(&self) -> &Self::Repeats;
    /// Borrow the selected completeness collaborator.
    fn classifier(&self) -> &Self::Completeness;
    /// Borrow the selected operator catalog.
    fn operators(&self) -> &Self::Operators;
    /// Borrow the selected tree collaborator.
    fn trees(&self) -> &Self::Trees;
    /// Borrow the selected dictionary collaborator.
    fn dictionaries(&self) -> &Self::Dictionaries;

    /// Allocates one shard worker's reusable execution buffers, word dictionary, and caches.
    fn open_scratch<'p>(
        &self,
        share: WorkerShare,
        joined: &'p JoinedHandovers<F::Store>,
        shared_words: &FrozenDictionary,
    ) -> ShardScratch<'p, F::Store, Self::Locate, Self::Kit, Self::Worker>;

    /// Checks the configured rule memory budget.
    ///
    /// # Errors
    ///
    /// Propagates [`CrossFileError::MemoryRead`] if budget sampling fails.
    fn check_budget(&self) -> Result<BudgetCheck, CrossFileError>;

    /// Instrumentation for execution and publication.
    fn observer(&self) -> &Self::Kit;
    /// Bind a complete shard request before scheduling.
    type Shard<'a, H, O, HRet>: From<(&'a Self, &'a ShardData<'a, F::Store, H, O>, &'a HRet)>
        + ShardServicePort<F>
    where
        F::Store: 'a,
        Self: 'a,
        H: HostTables + 'a,
        O: SourceReadServicePort + 'a,
        HRet: HandoverRetentionServicePort<F::Store> + 'a;
    /// Selected worker for each request group.
    type Worker: RunServicePort<F::Store>;
    /// Bind the active request group and worker for a single rule.
    type Work<'a, 's, H, O, HRet>: From<(
            &'a Self,
            (
                &'a ShardData<'a, F::Store, H, O>,
                &'a HRet,
                &'a mut ShardScratch<'s, F::Store, Self::Locate, Self::Kit, Self::Worker>,
            ),
        )> + WorkEntryServicePort<F>
    where
        's: 'a,
        Self: 'a,
        F::Store: 'a,
        Self::Locate: 'a,
        H: HostTables + 'a,
        O: SourceReadServicePort + 'a,
        HRet: HandoverRetentionServicePort<F::Store> + 'a,
        Self::Worker: 'a;
    /// Bind validated inputs after the request passes the readiness checks.
    type Ready<'a, 's, H, O, HRet>: From<(
            &'a Self,
            (
                &'a ReadyEntryInput<'a, F::Store, H, O>,
                &'a HRet,
                &'a mut ShardScratch<'s, F::Store, Self::Locate, Self::Kit, Self::Worker>,
            ),
        )> + ReadyEntryServicePort<F>
    where
        's: 'a,
        Self: 'a,
        F::Store: 'a,
        Self::Locate: 'a,
        H: HostTables + 'a,
        O: SourceReadServicePort + 'a,
        HRet: HandoverRetentionServicePort<F::Store> + 'a,
        Self::Worker: 'a;
    /// Bind a worker, its candidate cache and source reader.
    type Publish<'a, W, O>: From<(
            &'a Self,
            (
                &'a mut W,
                &'a O,
                &'a mut LocateCache<Self::Locate, Self::Kit>,
            ),
        )> + PublishServicePort<F>
    where
        Self::Locate: 'a,
        Self: 'a,
        W: RunServicePort<F::Store> + 'a,
        O: SourceReadServicePort + 'a;
}
/// Execute a bound shard.
pub trait ShardServicePort<F: StoreFactory> {
    /// Executes all program groups assigned to interleaved shard `(ordinal, width)`.
    ///
    /// # Errors
    ///
    /// Propagates [`CrossFileError::MemoryRead`] if any rule's budget check returns a read error.
    fn run_shard(
        self,
        ordinal: ShardOrdinal,
        width: ShardCount,
    ) -> Result<JobAnswers<<F::Store as Tables>::Answers>, CrossFileError>;
}
/// Publish one rule's measured answers.
pub trait PublishServicePort<F: StoreFactory> {
    /// Locates candidate emit rows, admits repeat memo entries when eligible, and publishes the
    /// deduplicated [`crate::answers::types::AnswerTable`] through [`crate::answers::types::AnswerTable::publish`].
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal`] if span validation or answer typing/publication fails.
    fn publish_emit_answer(
        self,
        req: &mut PublishRequest<'_, F::Store>,
        evaluated_memo: &mut EvaluatedMemo<F::Store>,
    ) -> Result<RuleAnswer<<F::Store as Tables>::Answers>, FileRefusal>;
}

/// Resolve one work item against the borrowed shard state.
pub trait WorkEntryServicePort<F: StoreFactory> {
    /// Evaluates one work entry inside a shard, always calling `request_ended` on every exit.
    ///
    /// # Errors
    /// Propagates cross-file failures for the selected entry.
    fn evaluate_work_entry(
        self,
        entry: &WorkEntry,
        memos: &mut GroupMemos<F::Store>,
    ) -> Result<CrossFileAnswer<<F::Store as Tables>::Answers>, CrossFileError>;
}

/// Evaluate a validated entry against its group memo tables.
pub trait ReadyEntryServicePort<F: StoreFactory> {
    /// Core evaluation of a ready entry; `evaluate_work_entry` ensures `request_ended` runs on all exits.
    ///
    /// # Errors
    /// Returns the refusal raised by the plan or its inputs.
    fn evaluate_ready_entry(
        self,
        memos: &mut GroupMemos<F::Store>,
    ) -> Result<RuleAnswer<<F::Store as Tables>::Answers>, FileRefusal>;
}
