//! Typed `RowWriter` collector staging emitted rows and partials, digest types, and collection
//! request descriptors.

use crate::cross_file::concepts::joined::types::JoinedHandovers;
use crate::cross_file::types::{ProjectInputs, RequestFile};
use crate::scan::errors::PartialCause;
use ryo_relations::{FileId, Missing, Relation};
use ryo_table::{CellKind, Count, Tables};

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
pub(crate) struct RelationWriter<W> {
    /// Column cell kinds in declared catalog order.
    pub kinds: &'static [CellKind],
    /// Active table writer receiving staged rows.
    pub writer: W,
}

/// Uninterpreted 64-bit payload staged from `RowWriter` before translation to store cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RawWord(pub u64);

/// Buffered raw row emitted by `RowWriter` during closed or precollected project reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StagedRow {
    /// Target catalog relation.
    pub relation: Relation,
    /// Raw 64-bit cell payloads translated before reaching store writers.
    pub words: Box<[RawWord]>,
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
pub(crate) struct ProjectRowCollector {
    /// Emitted rows in call order.
    pub rows: Vec<StagedRow>,
    /// Emitted partial reports in call order.
    pub partials: Vec<StagedPartial>,
}

/// Inputs describing one closed project population collection or cache lookup.
pub(crate) struct ClosedCollectRequest<'a, S>
where
    S: Tables,
{
    /// Project authority, root check, inventory, scope, and observer.
    pub inputs: &'a ProjectInputs<'a>,
    /// Independent read outcome for each full inventory slot.
    pub inventory_files: &'a [RequestFile<'a>],
    /// Coordinator-joined handovers holding per-file notes and manifests.
    pub joined: &'a JoinedHandovers<S>,
    /// Requested project-scope catalog relations.
    pub wanted: &'a [Relation],
}

/// Target file and slot mapping for draining in-visit project rows into `TableFill` sinks.
pub(crate) struct VisitDrainTarget<'a> {
    /// File index in the project inventory.
    pub inventory_at: FileId,
    /// Target file identifier in the active scan.
    pub target_file: FileId,
    /// Requested in-visit relations in order.
    pub visit_rels: &'a [Relation],
    /// Destination fill indices parallel to `visit_rels`.
    pub visit_indices: &'a [Count],
}
