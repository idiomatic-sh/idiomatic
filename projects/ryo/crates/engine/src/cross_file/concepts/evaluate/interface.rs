//! The `evaluate` contract.

use super::types::PublishRequest;
use crate::cross_file::concepts::framing::types::ShardData;
use crate::cross_file::concepts::readiness::types::LocateCache;
use crate::cross_file::concepts::repeats::types::EvaluatedMemo;
use crate::cross_file::concepts::source_read::interface::CrossFileSource;
use crate::cross_file::concepts::spread::types::JobAnswers;
use crate::cross_file::errors::CrossFileError;
use crate::cross_file::types::ShardCount;
use crate::cross_file::types::ShardOrdinal;
use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::concepts::outcomes::types::RuleAnswer;
use crate::scan::errors::FileRefusal;
use instrumentation::Instruments;
use ryo_operators::FileBuffers;
use ryo_table::tables::interface::TablesServicePort as StoreFactory;

/// Operations available to the cross-file coordinator.
pub(crate) trait EvaluateServicePort<F: StoreFactory, L, I: Instruments>:
    Send + Sync
{
    /// Executes all program groups assigned to interleaved shard `(ordinal, width)`.
    ///
    /// # Errors
    ///
    /// Propagates [`CrossFileError::MemoryRead`] if any rule's budget check returns a read error.
    fn run_shard<H, O>(
        &self,
        data: &ShardData<'_, F::Store, H, O>,
        ordinal: ShardOrdinal,
        width: ShardCount,
    ) -> Result<JobAnswers<F::Store>, CrossFileError>
    where
        H: HostTables,
        O: CrossFileSource;
    /// Locates candidate emit rows, admits repeat memo entries when eligible, and publishes the
    /// deduplicated [`crate::scan::concepts::answers::types::AnswerTable`] through [`crate::scan::concepts::answers::types::AnswerTable::publish`].
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal`] if span validation or answer typing/publication fails.
    fn publish_emit_answer<O>(
        &self,
        buffers: &mut FileBuffers<F::Store>,
        req: &PublishRequest<'_, F::Store>,
        observe: &O,
        locate_cache: &mut LocateCache<L, I>,
        evaluated_memo: &mut EvaluatedMemo<F::Store>,
    ) -> Result<RuleAnswer<F::Store>, FileRefusal>
    where
        O: CrossFileSource;
}
