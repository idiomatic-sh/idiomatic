//! Types for cross-file carry streams, cut frontiers, project table reads, and crossing numbering.

use crate::scan::concepts::answers::types::AbsentWord;
use crate::scan::concepts::outcomes::types::{BindingPlace, PartialRead};
use crate::scan::errors::FileRefusal;
use crate::scan::types::{FileLanguage, RequestPlace};
use core::fmt;
use rustc_hash::FxHashMap;
use ryo_language::{Bytes, LanguageNumber, ManifestText, SourcePath};
use ryo_operators::{FileBuffers, PlanNodeId};
use ryo_plan::{BindingNumber, KeyBytes};
use ryo_relations::{FileId, NodeExtent, Relation};
use ryo_symbols::{Dictionary, TextId};
use ryo_table::{ColumnNumber, Count, TableError, Tables};

/// Whether a stored project part can decide a pre-screen witness.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum WitnessAvailability {
    /// All rows are available, including a known empty part.
    Known,
    /// Part needs the later visit; discard any tentative rows.
    Unavailable,
}

/// Outcome of consulting one selected project layout during a file visit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectFileRead {
    /// Partial reads attributed to this layout.
    pub partial: Vec<PartialRead>,
    /// One for an actual successful in-visit layout read; zero for a slice-only read.
    pub visit_projects: Count,
}

/// Borrowed per-file inputs and output fills passed to [`super::interface::ProjectTables::file_tables`].
pub struct FileTablesRequest<'a, O, W, K> {
    /// File identifier within the current run.
    pub file: FileId,
    /// Relative source path for the file.
    pub path: SourcePath<'a>,
    /// Live project entry observer.
    pub observe: &'a O,
    /// Per-file project notes extracted during the walk (or empty).
    pub notes: &'a Bytes,
    /// Claimed or unclaimed language status for this file.
    pub language: FileLanguage,
    /// Ordered list of layout relations to fill.
    pub wanted: &'a [Relation],
    /// Worker symbol dictionary for interning filled text cells.
    pub words: &'a mut Dictionary<K>,
    /// Output table fills matching `wanted` in length and order.
    pub fills: &'a mut [W],
}

impl<O, W, K> fmt::Debug for FileTablesRequest<'_, O, W, K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(FileTablesRequest))
            .field(stringify!(file), &self.file)
            .field(stringify!(path), &self.path)
            .field(stringify!(language), &self.language)
            .field(stringify!(wanted), &self.wanted.len())
            .field(stringify!(fills), &self.fills.len())
            .finish_non_exhaustive()
    }
}

/// Source identities borrowed for the duration of one `CrossFileSink::carry` call.
pub struct CarrySource<'a, K> {
    /// Run-wide paths for decoding source file numbers.
    pub paths: &'a [SourcePath<'a>],
    /// Dictionary that produced the carried blocks.
    pub symbols: &'a Dictionary<K>,
    /// Reserved reason word IDs in canonical order for the source language.
    pub reserved: &'a [TextId],
    /// Source absent word identity before spelling lookup.
    pub absent: AbsentWord,
    /// Source language selecting destination reason vocabulary.
    pub language: FileLanguage,
}

impl<K> Copy for CarrySource<'_, K> {}
impl<K> Clone for CarrySource<'_, K> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<K> fmt::Debug for CarrySource<'_, K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(CarrySource))
            .field(stringify!(paths), &self.paths)
            .field(stringify!(reserved), &self.reserved)
            .field(stringify!(absent), &self.absent)
            .field(stringify!(language), &self.language)
            .finish_non_exhaustive()
    }
}

/// One distinct carried crossing table and its retained column ordinals.
#[derive(Debug)]
pub struct CarryTable<'t, T> {
    /// Block number assigned within this file's handover.
    pub block: CarriedBlock,
    /// Borrowed materialized table for this crossing.
    pub table: &'t T,
    /// Retained column ordinals read by cross-file consumers.
    pub retained: &'t [ColumnNumber],
}

impl<T> Clone for CarryTable<'_, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for CarryTable<'_, T> {}

/// A carried block's dense number within one file's handover.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CarriedBlock(u32);

impl From<u32> for CarriedBlock {
    #[inline]
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<CarriedBlock> for u32 {
    #[inline]
    fn from(value: CarriedBlock) -> Self {
        value.0
    }
}

/// What one crossing input of a cut rule carries from one file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CarriedInput {
    /// Packed block sent with this handover number.
    Block(CarriedBlock),
    /// No rows carried for this crossing in this file.
    Empty,
}

/// One cut rule's complete frontier contribution for one file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CutFrontier<'a> {
    /// Rule ran: one input per crossing in cut order, plus dependent partial reads.
    Rows {
        /// Ordered crossing inputs matching the cut's crossings.
        inputs: &'a [CarriedInput],
        /// Partial reads affecting this rule's contribution.
        partial: &'a [PartialRead],
    },
    /// Proved empty in this file, carrying any dependent partial reads.
    Empty {
        /// Partial reads affecting this empty contribution.
        partial: &'a [PartialRead],
    },
    /// Rule required accepted syntax and the file's syntax was rejected.
    SyntaxRejected,
    /// Rule could not run in this file.
    Refused(&'a FileRefusal),
}

/// Deduplicated crossing projection number assigned within one worker and target.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CrossingOutput(pub u32);

/// Erased source-level cross-file sink event forwarded inside `WorkerFile`.
pub(crate) enum SinkEvent<'a, 't, S, K>
where
    S: Tables,
{
    /// Stream all staged carried blocks in one call.
    Carry {
        /// Borrowed source identities.
        source: CarrySource<'a, K>,
        /// Worker buffers for packing.
        buffers: &'a mut FileBuffers<S>,
        /// File identifier.
        file: FileId,
        /// Staged carried tables.
        tables: &'a [CarryTable<'t, S::Table>],
    },
    /// Emit one cut rule's frontier.
    Frontier {
        /// File identifier.
        file: FileId,
        /// Canonical binding place.
        binding: BindingPlace,
        /// Request ordinal.
        request: RequestPlace,
        /// Frontier payload.
        part: CutFrontier<'a>,
    },
    /// Emit per-file project notes.
    Notes {
        /// File identifier.
        file: FileId,
        /// Language ordinal that produced notes.
        language: LanguageNumber,
        /// Notes bytes.
        notes: Bytes,
    },
    /// Emit manifest file text.
    Manifest {
        /// File identifier.
        file: FileId,
        /// Manifest text.
        text: ManifestText,
    },
}

/// Erased cross-file sink callback type used inside `WorkerFile`.
// ignore: idiomatic.arch/no-dyn-trait - opaque WorkerFile<'a, 's, S, L, H, P, O> erases CrossFileSink under forbid(unsafe_code)
pub(crate) type SinkCallback<'a, S, K> =
    &'a mut dyn FnMut(SinkEvent<'_, '_, S, K>) -> Result<(), TableError>;

/// Whether a carried crossing may reuse a registered unrestricted [`CrossingOutput`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CarryRestriction {
    /// Local coverage is complete: shared output deduplication is permitted.
    Unrestricted,
    /// Local coverage has partial reads: stage an independent block.
    Restricted,
}

/// Whether a per-file [`CarryBatch`] has staged any non-empty blocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BatchPopulation {
    /// No non-empty carried blocks staged.
    Empty,
    /// At least one carried block awaits `CrossFileSink::carry`.
    NonEmpty,
}

/// Key addressing one crossing slot within a prepared target group.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct CrossingSlot {
    /// Per-group binding ordinal.
    pub binding: BindingNumber,
    /// Crossing ordinal within `RuleCut::Split`.
    pub index: Count,
}

/// Role of a node-valued column looked up in a crossing or domain table shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NodeColumnRole {
    /// Primary node identity column (`id`).
    Id,
    /// Child endpoint column of an edge relation (`child`).
    Child,
}

/// One conjunctive literal equality test on a demand driver column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct KeyWordTest {
    /// Column ordinal tested.
    pub column: ColumnNumber,
    /// Expected dictionary word cell.
    pub word: ryo_table::CellWord,
}

/// Optional sorted node-position filter applied to one column of a crossing table.
#[derive(Clone, Copy, Debug)]
pub(crate) struct NodeKeyFilter<'a> {
    /// Crossing column carrying node positions.
    pub column: ColumnNumber,
    /// Sorted distinct allowed node positions.
    pub allowed: &'a [ryo_table::Position],
}

/// Canonical literal equality filter key in a reusable crossing signature.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct KeySignature {
    /// Column ordinal tested by the equality.
    pub(super) column: ColumnNumber,
    /// Literal bytes matched against the column.
    pub(super) text: KeyBytes,
}

/// Canonical node-demand tree with step references resolved to merged [`PlanNodeId`]s.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum DemandSignature {
    /// Nodes read from a merged plan node's column after optional literal key filters.
    Column {
        /// Merged plan node producing the demanded column.
        node: PlanNodeId,
        /// Column carrying node positions.
        column: ColumnNumber,
        /// Conjunctive literal key filters on that step.
        keys: Box<[KeySignature]>,
    },
    /// Direct children within an extent.
    Children(Box<Self>, NodeExtent),
    /// Strict descendants within an extent.
    Below(Box<Self>, NodeExtent),
    /// Strict ancestors within an extent.
    Above(Box<Self>, NodeExtent),
    /// Union of multiple demanded node sets.
    Union(Box<[Self]>),
}

/// Canonical crossing row bound with step references resolved to merged [`PlanNodeId`]s.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum BoundSignature {
    /// Unbounded crossing.
    All,
    /// Rows keyed on `column` by nodes in `nodes`.
    KeyedBy {
        /// Crossing column carrying the key.
        column: ColumnNumber,
        /// Demanded key node set.
        nodes: DemandSignature,
    },
    /// Rows whose `"id"` node lies in `nodes`.
    Reachable(DemandSignature),
    /// Child edges strictly below an ancestor axis's domain node.
    BelowAncestorDomain(PlanNodeId),
}

/// Structural identity of a reusable unrestricted crossing projection.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct CrossingKeySignature {
    /// Merged plan node producing the crossing rows.
    pub(super) node: PlanNodeId,
    /// Ordered retained columns read by cross-file consumers.
    pub(super) retained: Box<[ColumnNumber]>,
    /// Canonical row bound applied to the crossing.
    pub(super) bound: BoundSignature,
    /// Canonical disjunctive literal key filters applied to the crossing.
    pub(super) keys: Box<[KeySignature]>,
}

/// Whether a staged carried table handle is borrowed from operator buffers or owned by `CarryBatch`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CarryTableOwnership {
    /// Borrowed from `FileBuffers` node cache; released by `run::service::ended`.
    Borrowed,
    /// Newly materialized filtered table; must be released back to `FileBuffers` after carry flush.
    Owned,
}

/// Parameters for staging one carried table into [`CarryBatch`].
pub(crate) struct StageCarry<'a, T> {
    /// Registered shared output key, if any.
    pub output: Option<CrossingOutput>,
    /// Whether local coverage allows sharing this carried block.
    pub restriction: CarryRestriction,
    /// Materialized table handle.
    pub table: T,
    /// Row count of `table`.
    pub row_count: ryo_table::RowCount,
    /// Retained column ordinals read across files.
    pub retained: &'a [ColumnNumber],
    /// Release ownership discipline for `table`.
    pub ownership: CarryTableOwnership,
}

/// Assigns deduplicated [`CrossingOutput`] numbers to unrestricted crossings within one prepared target.
#[derive(Clone, Debug, Default)]
pub(crate) struct CrossingRegistry {
    /// Map from structural projection key to canonical output number.
    pub(super) outputs: FxHashMap<CrossingKeySignature, CrossingOutput>,
    /// Per crossing slot registered output when eligible for sharing.
    pub(super) by_crossing: FxHashMap<CrossingSlot, CrossingOutput>,
}

/// One queued crossing table awaiting single-call handover through `CrossFileSink::carry`.
pub(crate) struct StagedCarry<T> {
    /// Dense block number assigned for this file.
    pub block: CarriedBlock,
    /// Shared store table handle (cheap clone, zero cell copies).
    pub table: T,
    /// Retained columns for packing.
    pub retained: Box<[ColumnNumber]>,
    /// Ownership discipline for post-flush table release.
    pub ownership: CarryTableOwnership,
}

/// Accumulates distinct carried blocks for one visited file before calling `CrossFileSink::carry`.
pub(crate) struct CarryBatch<S>
where
    S: Tables,
{
    /// Ordered blocks to stream to `CrossFileSink::carry`.
    pub(super) staged: Vec<StagedCarry<S::Table>>,
    /// Already-assigned block numbers for shared unrestricted [`CrossingOutput`]s.
    pub(super) shared: FxHashMap<CrossingOutput, CarriedInput>,
}

impl<S> Default for CarryBatch<S>
where
    S: Tables,
{
    fn default() -> Self {
        Self {
            staged: Vec::new(),
            shared: FxHashMap::default(),
        }
    }
}
