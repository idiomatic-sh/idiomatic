//! Typed `RowWriter` collector staging emitted rows and partials, digest types, and collection
//! request descriptors.
use crate::cross_file::concepts::joined::types::JoinedHandovers;
use crate::cross_file::types::{
    ClosedPopulations, CollectedPopulation, ProjectInputs, RequestFile,
};
use crate::scan::errors::PartialCause;
use ryo_language::author::types::ObservedEntries;
use ryo_language::connection::concepts::language_port::types::FileNote;
use ryo_language::connection::concepts::language_port::types::ProjectAnswer;
use ryo_language::connection::concepts::manifest::types::ManifestFile;
use ryo_language::connection::concepts::manifest::types::Refused;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::row_writer::types::Missing;
use ryo_table::table::types::CellKind;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::sync::Arc;

/// Internal 128-bit digest accumulator for closed project input fingerprinting.
pub(crate) struct DigestState(pub [u64; 2]);

/// Domain-separating tag mixed before each field of an inventory inputs digest.
#[derive(Clone, Copy)]
pub(crate) enum DigestTag {
    /// Repository-relative path in `ProjectInputs.inventory`.
    InventoryPath,
    /// Slot read successfully.
    Read,
    /// Language number claiming a file's notes.
    NoteLanguage,
    /// Opaque file note bytes.
    NoteBytes,
    /// File had no recorded notes.
    NoteAbsent,
    /// Recorded manifest text.
    ManifestText,
    /// File had no recorded manifest.
    ManifestAbsent,
    /// Path of an unread file refusal.
    UnreadPath,
    /// Reason text of an unread file refusal.
    UnreadReason,
    /// Path of an absent inventory slot.
    AbsentPath,
    /// Missing inventory file entry past `inventory_files.len()`.
    MissingSlot,
}

/// Whether a cached closed population's recorded entry observations still match live state.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ObservationFreshness {
    /// Live entry observations match the cached population verbatim.
    Fresh,
    /// At least one observed entry changed since the population was cached.
    Stale,
}

/// Outcome of comparing an observation receipt against the observed entry batch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReceiptCheck {
    /// Receipt matches observed entries in exact order.
    Matches,
    /// Receipt differs from the observed entry batch.
    Mismatched,
}

/// Open store writer paired with its catalog column kinds.
#[derive(Debug)]
pub struct OpenRelation<W> {
    /// Column cell kinds in declared catalog order.
    pub(crate) kinds: &'static [CellKind],
    /// Active table writer receiving staged rows.
    pub(crate) writer: W,
}

/// Uninterpreted 64-bit payload staged from `RowWriter` before translation to store cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RawWord(pub u64);

/// Column width of one staged row stored in [`ProjectRowCollector::words`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RowWidth(pub usize);

/// Descriptor for one staged row stored sequentially in [`ProjectRowCollector::words`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StagedRowSpan {
    /// Target catalog relation.
    pub relation: Relation,
    /// Number of consecutive [`RawWord`] cells owned by this row in [`ProjectRowCollector::words`].
    pub width: RowWidth,
}

/// Raw partial report buffered by [`ProjectRowCollector`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StagedPartial {
    /// Target catalog relation.
    pub relation: Relation,
    /// File ordinal (`None` for repository scope).
    pub file: Option<FileId>,
    /// Explanatory sentence.
    pub cause: PartialCause,
    /// Missing scope.
    pub missing: Missing,
}

/// Implements `RowWriter` across all catalog relations via `each_relation!` and `RelationsItem`.
#[derive(Default, Debug)]
pub struct ProjectRowCollector {
    /// Emitted row headers in call order.
    pub(crate) rows: Vec<StagedRowSpan>,
    /// Flat contiguous cell buffer backing all rows in [`Self::rows`].
    pub(crate) words: Vec<RawWord>,
    /// Emitted partial reports in call order.
    pub(crate) partials: Vec<StagedPartial>,
}

/// Inputs describing one closed project population collection or cache lookup.
pub struct ClosedCollectRequest<'a, S>
where
    S: Tables,
{
    /// Project authority, root check, inventory, scope, and observer.
    pub(crate) inputs: &'a ProjectInputs<'a>,
    /// Independent read outcome for each full inventory slot.
    pub(crate) inventory_files: &'a [RequestFile<'a>],
    /// Coordinator-joined handovers holding per-file notes and manifests.
    pub(crate) joined: &'a JoinedHandovers<S>,
    /// Requested project-scope catalog relations.
    pub(crate) wanted: &'a [Relation],
}

/// Per-file notes, manifests, and missing-file refusals assembled for a closed project read.
pub(crate) struct InventoryInputs {
    /// Notes in inventory order.
    pub notes: Vec<FileNote>,
    /// Collected manifest texts.
    pub manifests: Vec<ManifestFile>,
    /// Refused files from unread or absent inventory slots.
    pub extra_refused: Vec<Refused>,
}

/// The provider's answer and the rows staged after its observation receipt matched.
pub(super) struct ValidatedProject {
    /// Provider metadata for the checked inventory.
    pub answer: ProjectAnswer,
    /// Rows and partial reports in their original emission order.
    pub collector: ProjectRowCollector,
}

/// Active population kept live even after an eviction from the retained collection.
#[derive(Debug)]
pub struct ActivePopulation<K: Send + Sync + 'static>(pub(crate) Arc<CollectedPopulation<K>>);

/// Staging destination bound to the selected relation projector during a live visit.
pub(super) struct StagedProjectRows<P>(pub(super) P, pub(super) ProjectRowCollector);

/// A speculative per-file projection was not possible and requires whole-project execution.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum SliceFailure {
    /// A requested relation has no open writer.
    MissingWriter,
    /// Could not construct a valid per-file table.
    Unpackable,
}

/// Observation receipt for the sorted, unique entry paths.
pub(crate) struct ObservedBatch(pub(crate) ObservedEntries);

/// A read-only cache hit. A mutable lookup additionally promotes the hit to the newest slot.
pub(super) struct CacheEntry<'a, K: Send + Sync + 'static>(
    pub(super) Option<&'a Arc<CollectedPopulation<K>>>,
);

/// Mutable view for retaining collected populations with LRU eviction.
pub(super) struct RetainedPopulation<'a, K: Send + Sync + 'static>(
    pub(super) &'a mut ClosedPopulations<K>,
);
