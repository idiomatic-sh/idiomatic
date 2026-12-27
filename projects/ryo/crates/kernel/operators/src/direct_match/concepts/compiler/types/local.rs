//! Compiler-local intermediate data types used by clause, shape, edge, and pushdown passes.

use crate::direct_match::concepts::vm_ir::schema::{CompiledFactConst, JoinAffix};
use crate::direct_match::schema::CompiledOrGroup;
use crate::direct_match::schema::internal::{CompiledEdge, CompiledShape};
use ryo_language::{Count, SyntaxProperty};
use ryo_plan::pattern_plan::types::{Comparison, MatchProperty};

use super::{CostBucket, RarityScore};

/// Owned UTF-8 string wrapper used internally by condition/glob compilation.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in super::super) struct CompilerString(
    /// Underlying owned string.
    pub(in super::super) String,
);

/// Boxed slice of owned byte-string literals.
#[repr(transparent)]
#[derive(Clone, Debug)]
pub(in super::super) struct WordList(
    /// Underlying list of byte words.
    pub(in super::super) Box<[Box<[u8]>]>,
);

/// Partition of compiled OR-groups into file-only guards and node-level groups.
pub(in super::super) struct OrGroupSplit {
    /// OR-groups whose predicates depend solely on file-level properties.
    pub(in super::super) file_or_groups: Vec<CompiledOrGroup>,
    /// OR-groups evaluated against matched syntax nodes.
    pub(in super::super) or_groups: Vec<CompiledOrGroup>,
}

/// Static cost tier used to hoist cheap structural edges ahead of expensive scans.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(in super::super) enum EdgeCostTier {
    /// Pure node-only structural guard with no captures or joins.
    PureNodeGuard = 0,
    /// Node/field edge carrying a selective local or nested filter.
    SelectiveNodeField = 1,
    /// Sibling edge constrained by an equality key.
    KeyedSibling = 2,
    /// General node/field/declaration edge.
    GeneralNodeField = 3,
    /// Non-streaming ancestor guard edge.
    AncestorGuard = 4,
    /// Unkeyed sibling scan edge.
    UnkeyedSibling = 5,
    /// Token-axis navigation or non-node target scan.
    TokenScan = 6,
    /// Descendant scan carrying a positive value filter.
    SelectiveDescendantScan = 7,
    /// Unfiltered positive descendant scan.
    DescendantScan = 8,
    /// Capturing ancestor traversal with nested edges.
    StreamingAncestor = 9,
    /// Negated or zero-count descendant guard.
    AbsentDescendantGuard = 10,
}

/// Sort key for topological cost-based edge hoisting.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(in super::super) struct EdgeOrderKey {
    /// Capture ordering bucket preserving window-sensitive capture order.
    pub(in super::super) cap_bucket: CostBucket,
    /// Static cost tier of the edge.
    pub(in super::super) tier: EdgeCostTier,
    /// Original edge index used as deterministic tie-breaker.
    pub(in super::super) original: Count,
}

/// Temporary slot holding a boxed edge while applying an ordering permutation.
pub(in super::super) enum EdgeSlot {
    /// Edge has already been moved out into the reordered vector.
    Empty,
    /// Boxed edge waiting to be placed at its target position.
    Edge(Box<CompiledEdge>),
}

/// Sort key for dependency-preserving edge ordering during shape validation.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(in super::super) struct ValidateEdgeKey {
    /// Capture preservation priority bucket.
    pub(in super::super) cap: Count,
    /// Navigation axis priority rank.
    pub(in super::super) axis: Count,
    /// Original edge index used as deterministic tie-breaker.
    pub(in super::super) original: Count,
}

/// Evaluation rank of a bound slot during join pushdown.
#[derive(Clone, Copy)]
pub(in super::super) enum EdgeRank {
    /// Slot is not uniquely bound along an unkeyed exists path.
    Unranked,
    /// Slot is uniquely bound at the given pre-order visit rank.
    At(Count),
}

/// Unpacked operand on one side of a candidate join comparison.
pub(in super::super) enum JoinSide {
    /// Operand cannot be lowered into a direct join test.
    Absent,
    /// Operand reads a slot property with an optional affix transform.
    Side {
        /// Capture slot index read by the operand.
        slot: Count,
        /// Property read from the slot.
        prop: MatchProperty,
        /// Optional prefix/suffix/offset transform applied to the value.
        affix: JoinAffix,
    },
}

/// Pair identifying a specific property read of a capture slot.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in super::super) struct SlotProp {
    /// Capture slot index.
    pub(in super::super) slot: Count,
    /// Property read from the slot.
    pub(in super::super) prop: MatchProperty,
}

/// Undirected equality edge between two slot-property pairs.
#[derive(Clone, Copy)]
pub(in super::super) struct EqEdge {
    /// Left-hand slot-property endpoint.
    pub(in super::super) left: SlotProp,
    /// Right-hand slot-property endpoint.
    pub(in super::super) right: SlotProp,
}

/// Member of a transitive equality equivalence class sorted by bind rank.
#[derive(Clone, Copy)]
pub(in super::super) struct GroupMember {
    /// Pre-order bind rank of the slot.
    pub(in super::super) rank: Count,
    /// Capture slot index.
    pub(in super::super) slot: Count,
    /// Property participating in the equality class.
    pub(in super::super) prop: MatchProperty,
}

/// Mutable lookup result for a uniquely bound exists-path shape.
pub(in super::super) enum ShapeSlotMut<'a> {
    /// Slot is missing, duplicated, or not on a pure exists path.
    Absent,
    /// Unique mutable reference to the shape binding the slot.
    Found(&'a mut CompiledShape),
}

/// Optional compiled byte-set extracted for operator spelling intersection.
pub(in super::super) enum ByteSetChoice {
    /// Condition right-hand side is not a constant byte set.
    Absent,
    /// Extracted constant byte set.
    Set(WordList),
}

/// Extracted constant comparison against a slot's field index.
pub(in super::super) enum FieldIndexCmp {
    /// Condition is not a pushable field-index comparison.
    Absent,
    /// Pushable field-index comparison.
    Found {
        /// Capture slot whose field index is tested.
        slot: Count,
        /// Comparison operator normalized with the slot on the left.
        operator: Comparison,
        /// Expected constant field index.
        expected: Count,
    },
}

/// Extracted constant comparison against a slot's syntax fact property.
pub(in super::super) enum FactConstMatch {
    /// Condition is not a pushable constant fact comparison.
    Absent,
    /// Pushable constant fact comparison.
    Found {
        /// Capture slot whose syntax fact is tested.
        slot: Count,
        /// Syntax fact property being tested.
        property: SyntaxProperty,
        /// Comparison operator normalized with the slot on the left.
        operator: Comparison,
        /// Constant value or regex expected by the test.
        expected: CompiledFactConst,
    },
}

/// Tracks whether dispatch-trie construction has ascended above the root node via `TrieNode::Parent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum TrieAscent {
    /// Inspecting the root node itself or descending strictly below it.
    AtOrBelowRoot,
    /// Ascended to an enclosing parent/ancestor; downward multi-valued field and `ChildKind` scans are forbidden.
    AscendedParent,
}

/// Heuristic quality score used to prioritize retained required needles.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(in super::super) struct NeedleScore {
    /// Bonus weight favoring single-alternative needles over disjunctions.
    pub(in super::super) single: Count,
    /// Minimum byte length across alternatives in the needle.
    pub(in super::super) min_len: Count,
    /// Minimum per-alternative maximum byte rarity score.
    pub(in super::super) min_rarity: RarityScore,
    /// Inverted alternative count favoring smaller disjunctions.
    pub(in super::super) inv_count: Count,
}
