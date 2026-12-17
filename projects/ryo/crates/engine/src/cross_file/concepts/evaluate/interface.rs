//! The `evaluate` contract.

use super::types::PublishRequest;
use crate::cross_file::concepts::framing::types::ShardData;
use crate::cross_file::concepts::readiness::types::LocateCache;
use crate::cross_file::concepts::repeats::types::EvaluatedMemo;
use crate::cross_file::errors::CrossFileError;
use crate::cross_file::types::ShardCount;
use crate::cross_file::types::ShardOrdinal;
use crate::host_tables::interface::HostTablesServicePort as HostTables;
use crate::scan::types::RuleAnswer;
use crate::source_read::interface::SourceReadServicePort;
use crate::spread::types::JobAnswers;
use ryo_tree::locate::interface::LocateServicePort;

use crate::scan::errors::FileRefusal;
use instrumentation::Instruments;
use ryo_operators::run::interface::RunServicePort;

use ryo_table::tables::interface::TablesServicePort as StoreFactory;

/// Operations available to the cross-file coordinator.
pub trait EvaluateServicePort<F: StoreFactory>: Send + Sync {
    /// Selected locator.
    type Locate: LocateServicePort + Clone;
    /// Selected recorder.
    type Kit: Instruments;

    /// Instrumentation for execution and publication.
    fn observer(&self) -> &Self::Kit;
    /// Bind a complete shard request before scheduling.
    type Shard<'a, H, O>: From<(&'a Self, &'a ShardData<'a, F::Store, H, O>)> + ShardServicePort<F>
    where
        F::Store: 'a,
        Self: 'a,
        H: HostTables + 'a,
        O: SourceReadServicePort + 'a;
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
    ) -> Result<JobAnswers<F::Store>, CrossFileError>;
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
        req: &PublishRequest<'_, F::Store>,
        evaluated_memo: &mut EvaluatedMemo<F::Store>,
    ) -> Result<RuleAnswer<F::Store>, FileRefusal>;
}
