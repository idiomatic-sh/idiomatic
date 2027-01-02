//! Pure data shapes for pack-wide screening catalogs, admission tables, and scoped guards.

use super::types::{RegexScreenSpec, ScopedGuardBit, ScopedGuardKey};
use crate::direct_match::concepts::binding_root::schema::BindingRootClause;
use crate::direct_match::concepts::compiler_shape::types::{
    ByteBox, CompilerString, CompilerText, WordList,
};
use crate::direct_match::concepts::program_ir::schema::{
    BaseAdmitState, ClauseScopedGuards, CompiledEdge, CompiledShape, FileGuardGroup,
};
use crate::direct_match::concepts::screen_ir::schema::ScreenId;
use crate::direct_match::concepts::vm_ir::schema::{
    BitWord, ClauseId, DescendBits, KindFlagBits, KindTokCount, RequiredNeedle,
};
use crate::direct_match::concepts::vm_trie::schema::ClauseSet;
use crate::direct_match::schema::{CompiledClause, ScopedAncestorGuard};
use regex_syntax::hir::{Capture, Hir, Repetition};
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{Count, Flag, KindBits};
use ryo_plan::pattern_plan::types::MatchCondition;
use std::collections::BTreeSet;

/// Borrowed slice of byte slices pushed into `LiteralScreenBuf` without boxing.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub(crate) struct BorrowedByteSlices<'a>(
    /// Underlying borrowed literal slices.
    pub(crate) &'a [&'a [u8]],
);

/// Static slice of escape-sentinel byte slices for `StringDecoded` literal screening.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub(crate) struct SentinelSlice(
    /// Underlying static escape-sentinel slices.
    pub(crate) &'static [&'static [u8]],
);

/// Outcome of classifying a single byte or Unicode class range for `RegexByteGuard`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClassGuardKind {
    /// Class allows printable ASCII or common whitespace (`\t`, `\n`, `\r`).
    CommonAscii,
    /// Class contains only non-ASCII bytes (`>= 0x80`).
    NonAsciiOnly,
    /// Class contains rare control bytes (`< 0x20` excluding `\t`/`\n`/`\r`), possibly plus non-ASCII.
    RareControl,
}

/// Optional `<= 3`-byte ASCII class lowered directly to literal bytes.
pub(crate) enum SmallAsciiSet {
    /// Not a small pure-ASCII class.
    None,
    /// Extracted 1..=3 ASCII bytes.
    Bytes(WordList),
}

/// Borrowed hashable tag element describing a clause's file guards and file-OR groups.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum FileGuardTag<'a> {
    /// One borrowed file guard condition.
    Cond(&'a MatchCondition),
    /// Boundary opening a new file-OR group.
    OrGroup,
    /// Boundary opening a new branch inside a file-OR group.
    OrBranch,
}

/// Borrowed hashable slice of [`FileGuardTag`] identifying one file-guard equivalence class.
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct FileGuardSlice<'a>(
    /// Slice of tags describing a clause's complete file guards.
    pub(crate) &'a [FileGuardTag<'a>],
);

/// Span of one clause's serialized file-guard signature inside the flat tag arena.
#[derive(Clone, Copy)]
pub(crate) struct FileGuardSpan {
    /// Assigned deduplicated file-guard equivalence group ordinal.
    pub(crate) group: Count,
    /// Clause ordinal owning this span.
    pub(crate) clause: ClauseId,
    /// Inclusive start offset into the flat tag arena.
    pub(crate) start: Count,
    /// Exclusive end offset into the flat tag arena.
    pub(crate) end: Count,
}

/// Stack storage for up to 4 single-byte `CompiledNeedle::Byte` values during HIR decoding.
#[derive(Clone, Copy)]
pub(crate) struct AltByteStorage {
    /// Stored single-byte needle values.
    pub(crate) bytes: [[u8; 1]; 4],
}

/// Stack slice list for up to 4 borrowed needle alternatives during HIR decoding.
#[derive(Clone, Copy)]
pub(crate) struct AltSliceList<'a> {
    /// Borrowed alternative byte slices.
    pub(crate) items: [&'a [u8]; 4],
    /// Number of valid entries in `items` (`0` means rejected/empty).
    pub(crate) len: Count,
}

/// Pre-merged static base state across emit clauses with zero pre-parse and zero post-parse screens.
pub(crate) struct AlwaysAdmitAcc {
    /// Pre-merged `DescendBits` across always-admitted emit clauses.
    pub(crate) file_descend: DescendBits,
    /// Pre-merged `SC_*` demand flags across always-admitted emit clauses.
    pub(crate) flags: u8,
    /// Pre-merged `trie_live` across always-admitted emit clauses.
    pub(crate) trie_live: Vec<BitWord>,
    /// Pre-merged `kind_flags` across always-admitted emit clauses.
    pub(crate) kind_flags: Vec<KindFlagBits>,
    /// Pre-merged `kind_tok_scratch` across always-admitted emit clauses.
    pub(crate) kind_tok_counts: Vec<KindTokCount>,
}

/// Non-zero 128-bit deterministic identity digest for a compiled program's cached tables.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ProgramDigest(
    /// Non-zero 128-bit digest (`lo | 1`).
    pub(crate) [u64; 2],
);

/// Hash-indexed literal screening needle catalog (passive data container).
pub(crate) struct NeedleCatalog {
    /// Interned needles in insertion order.
    pub(crate) items: Vec<ByteBox>,
    /// Lookup index mapping needle bytes to interned `ScreenId`.
    pub(crate) index: FxHashMap<ByteBox, ScreenId>,
}

/// Pack-wide deduplicated catalog of hoisted closed ancestor guards (`0..64`).
pub(crate) struct ScopedGuardCatalog {
    /// Compiled scoped ancestor guards indexed by dense bit position (`0..64`).
    pub(crate) guards: Vec<ScopedAncestorGuard>,
    /// Structural deduplication map from canonical key to guard bit ordinal.
    pub(crate) dedup: FxHashMap<ScopedGuardKey, ScopedGuardBit>,
}

/// Compiled file-guard groups and unified clause activation tables.
pub(crate) struct AdmitTables {
    /// Deduplicated file-level guard groups.
    pub(crate) file_guard_groups: Box<[FileGuardGroup]>,
    /// Unified per-clause admission, screening, and trie/kind activation tables.
    pub(crate) base_admit: BaseAdmitState,
}

/// Hash key over the 16 words of a `DescendBits` mask for O(1) deduplication.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct DescendKey(
    /// Raw 16-word descent bitmask.
    pub(crate) [u64; 16],
);

/// Deduplication key wrapping a normalized directory prefix path.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct DirPrefixKey(
    /// Slash-terminated directory prefix.
    pub(crate) Box<str>,
);

/// Compact 16-bit clause ordinal stored in flat screen headers.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ClauseSlotU16(
    /// Zero-based 16-bit clause slot.
    pub(crate) u16,
);

/// Compact 32-bit dispatch trie node ordinal.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TrieNodeId32(
    /// Zero-based trie node index.
    pub(crate) u32,
);

/// Zero-based 64-bit word index into a `ClauseSet` or bitset array.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WordIndexU16(
    /// Raw 16-bit word ordinal.
    pub(crate) u16,
);

/// Flattened `(start, len)` literal-group span buffer (`Vec<(u32, u16)>`).
#[repr(transparent)]
pub(crate) struct FlatLitSpans(
    /// Underlying `(group_start, group_len)` spans.
    pub(crate) Vec<(u32, u16)>,
);

/// Flattened 32-bit screen identifier buffer (`Vec<u32>`).
#[repr(transparent)]
pub(crate) struct FlatScreenIds(
    /// Underlying 32-bit screen IDs.
    pub(crate) Vec<u32>,
);

/// Per-kind bitmasks of hoisted scoped ancestor guards (`Box<[u64]>`).
#[repr(transparent)]
pub(crate) struct ScopedGuardKindMasks(
    /// Underlying boxed per-kind 64-bit guard masks.
    pub(crate) Box<[u64]>,
);

/// Mutable literal-screen buffer bundling pack needle catalog and clause literal groups.
pub(crate) struct LiteralScreenBuf<'a> {
    /// Pack-wide literal needle catalog.
    pub(crate) needles: &'a mut NeedleCatalog,
    /// Per-clause literal screen groups buffer.
    pub(crate) groups: &'a mut Vec<Box<[ScreenId]>>,
}

/// Mutable literal-and-regex screen buffer bundling pack catalogs and clause ID buffers.
pub(crate) struct ShapeScreenBuf<'a> {
    /// Pack-wide literal needle catalog.
    pub(crate) needles: &'a mut NeedleCatalog,
    /// Per-clause literal screen groups buffer.
    pub(crate) groups: &'a mut Vec<Box<[ScreenId]>>,
    /// Pack-wide regex screen specification list.
    pub(crate) regexes: &'a mut Vec<RegexScreenSpec>,
    /// Per-clause regex screen IDs buffer.
    pub(crate) regex_ids: &'a mut Vec<ScreenId>,
}

/// Result of attempting to extract a mandatory directory prefix from a clause's file guards.
pub(crate) enum DirPrefix {
    /// Every file matching this clause lies under the given slash-terminated prefix.
    Prefix(CompilerText),
    /// No constant directory prefix can be proven for this clause.
    Unrestricted,
}

/// Result of parsing a positive regex's HIR for needle and screen extraction.
pub(crate) enum ParsedHir {
    /// Pattern parsed cleanly into an HIR tree.
    Parsed(Hir),
    /// Pattern could not be parsed by `regex_syntax`.
    Unparsed,
}

/// Extracted required byte needles paired with any parsed HIR tree for screening.
pub(crate) struct ExtractedRegexHir {
    /// Required byte needles extracted from the pattern HIR.
    pub(crate) needles: Vec<RequiredNeedle>,
    /// Parsed HIR when `regex_syntax::parse` succeeded.
    pub(crate) parsed: ParsedHir,
}

/// Worklist step for iterative anchor stripping over an HIR tree.
pub(crate) enum StripTask {
    /// Inspect an HIR node and queue its children.
    Visit(Hir),
    /// Reassemble a repetition node from the top of the result stack.
    BuildRepetition(Repetition),
    /// Reassemble a capture node from the top of the result stack.
    BuildCapture(Capture),
    /// Reassemble a concatenation of the top `Count` results.
    BuildConcat(Count),
    /// Reassemble an alternation of the top `Count` results.
    BuildAlternation(Count),
}

/// Inputs required to build unified per-clause admission and activation tables.
pub(crate) struct AdmitTableInputs<'a> {
    /// Total rule count in the compiled pack (for sizing `always_rule_has_emit`).
    pub(crate) rule_count: Count,
    /// All compiled clauses in ordinal order.
    pub(crate) clauses: &'a [CompiledClause],
    /// Live clause sets per dispatch trie node.
    pub(crate) node_live: &'a [ClauseSet],
    /// Emit clauses indexed by root syntax kind.
    pub(crate) emit_by_kind: &'a [Vec<ClauseId>],
    /// Exclude clauses indexed by root syntax kind.
    pub(crate) exclude_by_kind: &'a [Vec<ClauseId>],
    /// Emit clauses dispatched through the indexed `binding_nodes` axis.
    pub(crate) binding_root_clauses: &'a [BindingRootClause],
}

/// Result of attempting to intern a moved ancestor target shape into `ScopedGuardCatalog`.
pub(crate) enum InternGuardOutcome {
    /// Guard catalog reached the 64-guard cap or target had empty trigger kinds; returns the shape.
    Full(CompiledShape),
    /// Guard was interned at bit position `gid`; returns the compiled target shape.
    Assigned {
        /// Bit ordinal (`0..64`).
        gid: ScopedGuardBit,
        /// Raised when evaluating the guard clause requires active ancestor frames.
        needs_ancestors: Flag,
        /// Target shape after guard compilation.
        target: CompiledShape,
    },
}

/// Updated clause root shape paired with its hoisted scoped-guard outcome.
pub(crate) struct HoistedShape {
    /// Clause root shape with eligible closed ancestor edges detached.
    pub(crate) root: CompiledShape,
    /// Hoisted guard bitmasks, ancestor demand flag, and detached positive targets.
    pub(crate) outcome: HoistOutcome,
}

/// Result of hoisting closed ancestor guards out of a single clause's `CompiledShape`.
pub(crate) struct HoistOutcome {
    /// Positive (`req`) and negative (`forbid`) scoped-guard bitmasks for the clause.
    pub(crate) guards: ClauseScopedGuards,
    /// Raised when any hoisted guard requires `WalkPassReader` to maintain `ancestors`.
    pub(crate) needs_ancestors: Flag,
    /// Detached positive guard targets whose required syntax kinds must still feed tree screening.
    pub(crate) hoisted_positive_targets: Vec<CompiledShape>,
}

/// Finalized pack-wide scoped ancestor guards paired with per-kind trigger bitmasks.
pub(crate) struct FinishedScopedGuards {
    /// Compiled scoped ancestor guards indexed by dense bit position (`0..64`).
    pub(crate) guards: Box<[ScopedAncestorGuard]>,
    /// Per-syntax-kind bitmask of guards triggered when entering a node of that kind.
    pub(crate) kind_masks: ScopedGuardKindMasks,
}

/// Immediate-parent and grandparent `KindMask` prefilters extracted from direct `Parent` edges.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ParentPrefilters {
    /// Required immediate-parent kind mask when `has_parent_mask` is raised.
    pub(crate) parent_mask: KindMask,
    /// Raised when `parent_mask` restricts the immediate parent kind.
    pub(crate) has_parent_mask: Flag,
    /// Required grandparent kind mask when `has_grandparent_mask` is raised.
    pub(crate) grandparent_mask: KindMask,
    /// Raised when `grandparent_mask` restricts the grandparent kind.
    pub(crate) has_grandparent_mask: Flag,
}

/// Direct `Parent` edge lookup result during guard prefilter extraction.
pub(crate) enum DirectParentEdge<'a> {
    /// No direct positive `Parent` edge with explicit target kinds exists.
    Absent,
    /// Matching direct positive `Parent` edge.
    Found(&'a CompiledEdge),
}

/// Worklist step for the single-pass read-only closed-ancestor candidate scan.
pub(crate) enum GuardScanStep<'a> {
    /// Queue positive direct children and ancestor edge scan for `shape`.
    Shape {
        /// Shape currently visited along the positive direct child chain.
        shape: &'a CompiledShape,
        /// Current chain depth below the clause root (`0..=MAX_HOIST_CHAIN_DEPTH`).
        depth: Count,
        /// Union of syntax kinds along intermediate shapes from the clause root to `shape`.
        chain_mask: KindMask,
    },
    /// Inspect remaining edges of a shape for candidate `Ancestor` guards.
    ScanAncestors {
        /// Remaining edges on the current shape.
        edges: &'a [CompiledEdge],
        /// Union of syntax kinds along intermediate shapes from the clause root to this shape.
        chain_mask: KindMask,
    },
    /// Verify remaining edges inside candidate `cand_idx`'s target shape are closed.
    CheckGuardEdges {
        /// Candidate ordinal in `closed_candidates`.
        cand_idx: Count,
        /// Remaining edges to validate inside the candidate target subtree.
        edges: &'a [CompiledEdge],
    },
}

/// Worklist frame for iterative closed-ancestor guard hoisting across positive direct child chains.
pub(crate) struct HoistFrame<'a> {
    /// Mutable shape currently being inspected for hoistable `Ancestor` edges.
    pub(crate) shape: &'a mut CompiledShape,
    /// Current chain depth below the clause root (`0..=MAX_HOIST_CHAIN_DEPTH`).
    pub(crate) depth: Count,
    /// Union of syntax kinds along intermediate shapes from the clause root to `shape`.
    pub(crate) chain_mask: KindMask,
}

/// Reusable state threaded through iterative closed-ancestor guard hoisting.
pub(crate) struct GuardHoistState<'a> {
    /// Pack-wide scoped ancestor guard catalog.
    pub(crate) catalog: &'a mut ScopedGuardCatalog,
    /// Language node-kind mask passed to VM compilation.
    pub(crate) node_kinds: KindMask,
    /// Precomputed closed-guard verdicts indexed by DFS candidate encounter order.
    pub(crate) closed_candidates: Vec<Flag>,
    /// Next candidate ordinal consumed from `closed_candidates`.
    pub(crate) next_cand: Count,
    /// Accumulated guard bitmasks and detached positive targets for the clause.
    pub(crate) out: HoistOutcome,
    /// Reusable sorted-unique trigger kind set avoiding per-guard sorting allocations.
    pub(crate) trigger_set: BTreeSet<KindBits>,
    /// Reusable canonical deduplication key scratch buffer.
    pub(crate) key_buf: CompilerString,
    /// Reusable edge retention buffer drained per visited shape.
    pub(crate) kept_edges: Vec<CompiledEdge>,
}
