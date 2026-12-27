//! Dictionary identifiers, byte views and shared storage.

use hashbrown::HashTable;
use std::sync::atomic::AtomicU8;
use std::sync::{Arc, OnceLock};

/// Native storage of an exclusive symbol count.
type TextCountStorage = u64;

/// Dense slot in one dictionary.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TextId(u32);

impl From<u32> for TextId {
    fn from(id: u32) -> Self {
        Self(id)
    }
}

impl From<TextId> for u32 {
    fn from(id: TextId) -> Self {
        id.0
    }
}

/// Eight bytes of an encoded exclusive symbol count.
pub(super) type EncodedTextCount = [u8; 8];

/// Exclusive end of the addressable slots, including reserved entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TextCount(TextCountStorage);

impl From<EncodedTextCount> for TextCount {
    fn from(bytes: EncodedTextCount) -> Self {
        Self(u64::from_le_bytes(bytes))
    }
}

impl From<u64> for TextCount {
    fn from(count: u64) -> Self {
        Self(count)
    }
}

impl From<TextCount> for u64 {
    fn from(count: TextCount) -> Self {
        count.0
    }
}

/// Borrowed spelling, which may contain arbitrary bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextBytes<'a>(&'a [u8]);

impl<'a> From<&'a [u8]> for TextBytes<'a> {
    fn from(text: &'a [u8]) -> Self {
        Self(text)
    }
}

impl<'a> From<TextBytes<'a>> for &'a [u8] {
    fn from(text: TextBytes<'a>) -> Self {
        text.0
    }
}

/// Result of an ordinary spelling lookup.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextLookup {
    /// Existing ordinary ID.
    Found(TextId),
    /// This spelling has no ordinary ID.
    Missing,
}

/// Whether two frozen handles reference the same body.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BodyMatch {
    /// Different bodies, possibly with equal contents.
    Separate,
    /// The handles share a body.
    Shared,
}

/// Stable per-snapshot backing identity distinguishing separate freezes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SnapshotId(pub u128);

/// Stable per-continuation writer family identity for lock-free leaf appends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WriterFamily(pub u128);

/// Immutable dictionary. Cloning shares its backing storage.
///
/// `the_layout_cannot_be_reached`
///
/// ```compile_fail,E0616
/// use ryo_symbols::lookup::types::FrozenDictionary;
/// let _ = FrozenDictionary::empty().0;
/// ```
#[derive(Debug, Clone)]
pub struct FrozenDictionary(pub(crate) Arc<SymbolSnapshot>, pub(crate) SnapshotId);

impl FrozenDictionary {
    /// Create an empty immutable dictionary with no assigned slots.
    #[must_use]
    pub fn empty() -> Self {
        Self(Arc::new(SymbolSnapshot::Empty), SnapshotId::fresh())
    }
}

/// A single immutable packed dictionary or a lookup index over shared packed segments.
#[derive(Debug)]
pub(crate) enum SymbolSnapshot {
    /// A dictionary with no assigned slots.
    Empty,
    /// A single packed spelling segment and its ordinary index.
    Packed(Arc<SymbolSlots>),
    /// Initial read prefix and the first bulk suffix both retain their original indexes.
    Paired {
        /// Slots preceding the second segment.
        first: Arc<SymbolSlots>,
        /// Second segment and its global starting ID.
        second: Arc<SymbolSlots>,
        /// Exclusive end, including reservations.
        count: TextCount,
    },
    /// Keep the original packed seed, immutable fragmented history, and newest packed suffix.
    Persistent {
        /// Retain a shared index once sealing this tail needs more than one ordinary insertion.
        publication: TailPublication,
        /// Untouched spelling block common to all workers in this family.
        seed: FrozenDictionary,
        /// Readable spelling and identifier indexes predating the tail.
        history: FragmentHistory,
        /// Unaltered last spelling segment.
        tail: Arc<SymbolSlots>,
        /// Exclusive end of valid IDs, including reservations.
        count: TextCount,
    },
}

/// Publication cost and sharing strategy for the immutable final spelling segment.
#[derive(Debug)]
pub(crate) enum TailPublication {
    /// An empty or singleton ordinary tail has one continuing writer.
    Direct(OnceLock<()>),
    /// Build the membership of a multiword tail on its first child publication.
    Shared(OnceLock<Box<FragmentHistory>>),
}

/// Byte position in packed spelling storage.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SpellingOffset(pub usize);

/// Contiguous bytes in one mutable or frozen spelling buffer.
#[derive(Clone, Debug)]
pub(crate) struct PackedSpellings(pub Vec<u8>);

impl PackedSpellings {
    /// Create an empty spelling buffer.
    pub(crate) const fn empty() -> Self {
        Self(Vec::new())
    }
}

/// Hash a spelling once and reuse the result for probing and insertion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpellingHash(pub(crate) u64);

impl SpellingHash {
    /// Zero-valued spelling hash used before slot zero is populated.
    pub const ZERO: Self = Self(0);
}

impl From<SpellingHash> for u64 {
    fn from(value: SpellingHash) -> Self {
        value.0
    }
}

/// Number of ordinary spellings in one local membership index, excluding reservations.
#[derive(Clone, Copy, Debug)]
pub(crate) struct OrdinaryCount(pub usize);

/// Exact spelling length in a wide bucket, saturated for exceptionally long spellings.
#[derive(Clone, Copy, Debug)]
pub(crate) struct WideLength(pub u32);

/// Complete short spelling bits or its long spelling's packed byte address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SpellingBits(pub u64);

/// Whether a spelling fits directly in an inline `SpellingBits` key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InlineSpelling {
    /// Spelling up to eight bytes encoded directly in its bit key.
    Inline(SpellingBits),
    /// Spelling longer than eight bytes; compare against packed storage instead.
    Overflow,
}

/// Local ID in a compact membership table.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CompactSlot(pub u8);

/// Spelling byte count in a compact membership table.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CompactLength(pub u8);

/// Byte address in a packed segment or membership entry that fits sixteen bits.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CompactOffset(pub u16);

/// An ordinary membership bucket supporting the entire dictionary.
#[derive(Clone, Copy, Debug)]
pub(crate) struct OrdinaryEntry {
    /// Local ID of this ordinary spelling.
    pub slot: TextId,
    /// Distinguishes key encodings of different lengths.
    pub length: WideLength,
    /// Exact key up to eight bytes, otherwise the start of the original spelling.
    pub key_or_offset: SpellingBits,
}

/// An ordinary local ID and direct byte range in a four-byte membership bucket.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CompactEntry {
    /// First byte of the stored spelling.
    pub offset: CompactOffset,
    /// Number of bytes to compare.
    pub length: CompactLength,
    /// Local ID returned on a match.
    pub slot: CompactSlot,
}

/// Membership promotes on the first out-of-range entry and reuses its allocation across clear.
#[derive(Debug, Clone)]
pub(crate) enum OrdinaryIndex {
    /// Four bytes per bucket when all ordinary entries fit.
    Compact(HashTable<CompactEntry>),
    /// Used once an ordinary ID, byte address or spelling length exceeds the compact range.
    Wide(HashTable<OrdinaryEntry>),
}

/// Number of stored byte boundaries including the leading zero in a nonempty segment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BoundaryCount(pub usize);

/// Width of the original byte-address boundaries, selected by the actual segment extent.
#[derive(Debug, Clone)]
pub(crate) enum SlotBounds {
    /// Every spelling boundary still fits a sixteen-bit address.
    Small(Vec<CompactOffset>),
    /// At least one spelling ended beyond the compact address space.
    Full(Vec<SpellingOffset>),
}

/// One packed buffer, its slot ranges and its ordinary membership index.
#[derive(Debug, Clone)]
pub(crate) struct SymbolSlots {
    /// Global ID of the first local spelling, ordinary or reserved.
    pub(crate) first: TextId,
    /// All spellings appended in local ID order.
    pub(crate) bytes: PackedSpellings,
    /// One start per slot plus its terminal byte offset, initially zero.
    pub(crate) boundaries: SlotBounds,
    /// IDs visible to find by spelling.
    pub(crate) ordinary: OrdinaryIndex,
    /// Fingerprint of local ordinary slot zero when that slot is indexed.
    pub(crate) first_hash: SpellingHash,
}

/// Membership representation of a frozen history, retained across worker changes.
#[derive(Clone, Copy, Debug)]
pub(crate) enum HistoryCoverage {
    /// Every published ordinary spelling has a corresponding membership entry.
    Indexed,
    /// A publisher retained the segments without building membership pages.
    Segments,
}

/// Protected membership root inherited from an earlier writer family.
#[derive(Clone, Debug)]
pub(crate) enum InheritedMembers {
    /// No inherited common root precedes the local directory.
    None,
    /// Shared membership root from an earlier writer lineage.
    Inherited(MembershipEdge),
}

/// Continuation ownership token for lock-free writes to the active leaf family.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ActiveFamily {
    /// Snapshot is forked or sealed; subsequent writes must start a new family.
    Sealed,
    /// Active continuing writer family allowed to fill empty leaf cells.
    Owned(WriterFamily),
}

/// Link to an ungrouped recent spelling segment in the pending list.
#[derive(Clone, Debug)]
pub(crate) enum PendingLink {
    /// No pending ungrouped segment.
    Empty,
    /// Next ungrouped segment in descending ID order.
    Segment(Arc<PendingSegment>),
}

/// Link to a completed ID tree in the segment forest.
#[derive(Clone, Debug)]
pub(crate) enum SegmentForest {
    /// No further completed ID trees.
    Empty,
    /// Head of the remaining ID forest in descending first-ID order.
    Tree(Arc<SegmentList>),
}

/// Subtree links beneath a merged segment tree node.
#[derive(Debug)]
pub(crate) enum SegmentBranches {
    /// Rank-0 leaf segment group with no child trees.
    Leaf,
    /// Merged pair of equally ranked left and right subtrees.
    Merged(SegmentChildren),
}

/// Target page beneath a membership edge.
#[derive(Clone, Debug)]
pub(crate) enum EdgeTarget {
    /// Empty subtree containing no ordinary entries.
    Empty,
    /// Shared radix page node reachable under the edge's visibility ceiling.
    Node(Arc<PageNode>),
}

/// Older entry link in an immutable full-hash collision chain.
pub(crate) enum CollisionLink {
    /// Oldest entry in this collision chain.
    End,
    /// Preceding collision entry shared with earlier views.
    Older(Arc<CollisionId>),
}

/// Borrowed writable suffix attached to a dictionary view.
#[derive(Clone, Copy, Debug)]
pub(crate) enum BorrowedSuffix<'a> {
    /// View reads only the immutable prefix.
    None,
    /// View includes a live writable suffix.
    Live(&'a SymbolSlots),
}

/// Exclusive ID count carried by a live dictionary view.
#[derive(Clone, Copy, Debug)]
pub(crate) enum ViewCount {
    /// Derive count from the immutable prefix snapshot.
    FromPrefix,
    /// Live writable dictionary count.
    Live(TextCount),
}

/// A snapshot's bounded membership roots and addressable spelling segments.
#[derive(Clone, Debug)]
pub struct FragmentHistory {
    /// A worker may read a snapshot published with a different index policy.
    pub(crate) coverage: HistoryCoverage,
    /// Local index; descendants share fully written nodes.
    pub(crate) members: MembershipEdge,
    /// Protected membership index inherited from another writer family.
    pub(crate) common: InheritedMembers,
    /// Identity shared only by the unique continuing writer.
    pub(crate) family: ActiveFamily,
    /// Up to seven most recent parts waiting to form an ID tree.
    pub(crate) pending: PendingLink,
    /// Completed ID trees in descending order of their first slot.
    pub(crate) segments: SegmentForest,
}

impl FragmentHistory {
    /// Create an empty indexed history with no retained segments.
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            coverage: HistoryCoverage::Indexed,
            members: MembershipEdge::empty(),
            common: InheritedMembers::None,
            family: ActiveFamily::Sealed,
            pending: PendingLink::Empty,
            segments: SegmentForest::Empty,
        }
    }
}

/// A tree and the preceding disjoint trees in the retained ID forest.
#[derive(Debug)]
pub(crate) struct SegmentList {
    /// Newest combined ID range in the list.
    pub tree: Arc<SegmentTree>,
    /// Older disjoint ranges.
    pub next: SegmentForest,
}

/// Number of levels in a complete tree of packed segment groups.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) struct SegmentRank(pub u32);

/// The older and newer subranges of a joined tree.
#[derive(Debug)]
pub(crate) struct SegmentChildren {
    /// Subtree with the smaller IDs.
    pub left: Arc<SegmentTree>,
    /// Subtree immediately following the left range.
    pub right: Arc<SegmentTree>,
}

/// Leaf segment group and any older, equally ranked inputs.
#[derive(Debug)]
pub(crate) struct SegmentTree {
    /// First global ID reachable by this tree.
    pub first: TextId,
    /// Youngest group of parts, sorted by ID.
    pub newest: Box<[Arc<SymbolSlots>]>,
    /// Number of joined levels below the group.
    pub rank: SegmentRank,
    /// Paired subtrees when a leaf group completed a merge.
    pub children: SegmentBranches,
}

/// Number of buffered spelling segments behind the current tail.
#[derive(Copy, Clone, Debug)]
pub(crate) struct PendingCount(pub usize);

/// One of the bounded ungrouped parts at the front of a snapshot.
#[derive(Debug)]
pub(crate) struct PendingSegment {
    /// Original spelling bytes and starting slot.
    pub part: Arc<SymbolSlots>,
    /// Number of parts reachable from here.
    pub count: PendingCount,
    /// Next older ungrouped part.
    pub older: PendingLink,
}

/// Exclusive visibility limit for IDs in a shared page. Empty edges contain no IDs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct VisibleSlots(pub(crate) u64);

impl VisibleSlots {
    /// Visibility limit permitting zero IDs.
    pub const ZERO: Self = Self(0);
}

impl From<TextCount> for VisibleSlots {
    fn from(count: TextCount) -> Self {
        Self(count.0)
    }
}

impl From<VisibleSlots> for u64 {
    fn from(value: VisibleSlots) -> Self {
        value.0
    }
}

/// A page and the exclusive membership bound visible through this snapshot.
#[derive(Debug, Clone)]
pub(crate) struct MembershipEdge {
    /// Restrict descendants to IDs below this exclusive bound.
    pub ceiling: VisibleSlots,
    /// A missing node is an empty subtree.
    pub node: EdgeTarget,
}

impl MembershipEdge {
    /// Create an empty edge with zero visibility ceiling.
    pub(crate) const fn empty() -> Self {
        Self {
            ceiling: VisibleSlots::ZERO,
            node: EdgeTarget::Empty,
        }
    }
}

/// Ordinary dictionary membership, including the cached complete hash.
#[derive(Clone, Copy, Debug)]
pub(crate) struct HashedSlot {
    /// Hash used to locate an entry; collisions still compare spelling bytes.
    pub hash: SpellingHash,
    /// Global ID whose spelling storage remains in the separate ID index.
    pub id: TextId,
}

/// A bounded-write leaf, a radix branch, or an exact-hash collision set.
#[derive(Debug)]
pub(crate) enum PageNode {
    /// At most sixteen write-once entries.
    Bucket(Box<HashPage>),
    /// Four-bit directory for the next hash digit.
    Branch(Box<[MembershipEdge; 16]>),
    /// Distinct byte spellings that have the same full hash.
    Collision {
        /// Complete spelling hash shared by all these ordinary IDs.
        hash: SpellingHash,
        /// Newest visible entry in the immutable collision group.
        ids: Arc<CollisionId>,
    },
}

/// A family-owned, write-once page with lock-free readers.
#[derive(Debug)]
pub(crate) struct HashPage {
    /// Only snapshots on this writer continuation may fill unused slots.
    pub writer: WriterFamily,
    /// Publishing a cell never changes a previously initialized entry.
    pub words: [OnceLock<WordMeta>; 8],
    /// The last eight cells are shared by all views and acquired on the ninth insertion.
    pub overflow: OnceLock<Box<[OnceLock<WordMeta>; 8]>>,
    /// One-based head of each high-nibble collision chain, zero when empty.
    pub buckets: [AtomicU8; 16],
    /// Number of cells already published.
    pub used: AtomicU8,
}

/// One-based link in a page's collision chain; zero terminates it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct BucketLink(pub u8);

/// An immutable page cell does not retain the spelling bytes of future views.
#[derive(Clone, Copy, Debug)]
pub(crate) struct WordMeta {
    /// Full spelling fingerprint used before the byte comparison.
    pub hash: SpellingHash,
    /// Original ordinary ID in the frozen view.
    pub id: TextId,
    /// Previous cell in the same collision chain.
    pub older: BucketLink,
}

/// One ordinary ID in a persistent chain of spellings with exactly the same full hash.
pub(crate) struct CollisionId {
    /// Newest inserted ID. Packed segments can contribute IDs in any order.
    pub id: TextId,
    /// Older IDs shared with views that preceded this insertion.
    pub older: CollisionLink,
    /// Only IDs below this exclusive end may be read through the older link.
    pub older_limit: VisibleSlots,
}

/// Borrowed readable range of a frozen or writable dictionary.
#[derive(Clone, Copy, Debug)]
pub struct DictionaryView<'a> {
    /// Immutable prefix, including a worker seed when present.
    pub(crate) prefix: &'a FrozenDictionary,
    /// Packed, writable suffix if any.
    pub(crate) own: BorrowedSuffix<'a>,
    /// Exclusive ID limit when reading a live dictionary.
    pub(crate) next: ViewCount,
}
