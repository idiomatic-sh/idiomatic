//! Foundation scalar newtypes and shared compiler value wrappers (zero inherent impls).

use crate::direct_match::concepts::program_ir::schema::CompiledShape;
use crate::direct_match::concepts::vm_trie::schema::TrieSpanBound;
use ryo_language::{Count, Flag, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::Comparison;

/// Boxed UTF-8 text wrapper used for compiler screening and comment directives.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CompilerText(
    /// Underlying boxed string slice.
    pub(crate) Box<str>,
);

/// Borrowed UTF-8 string slice wrapper passed between compiler helpers.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CompilerStr<'a>(
    /// Underlying string slice.
    pub(crate) &'a str,
);

/// Owned UTF-8 string wrapper used internally by condition and glob compilation.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CompilerString(
    /// Underlying owned string.
    pub(crate) String,
);

/// Single UTF-8 character wrapper used by regex and glob synthesizers.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CompilerChar(
    /// Underlying character value.
    pub(crate) char,
);

/// Borrowed byte slice wrapper passed between compiler helpers.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CompilerBytes<'a>(
    /// Underlying byte slice.
    pub(crate) &'a [u8],
);

/// Owned boxed byte slice wrapper for screening needles, words, and prefixes.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ByteBox(
    /// Underlying boxed byte slice.
    pub(crate) Box<[u8]>,
);

/// Borrowed slice of boxed byte words.
#[repr(transparent)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct WordSlice<'a>(
    /// Underlying slice of boxed byte words.
    pub(crate) &'a [Box<[u8]>],
);

/// Owned boxed slice of owned byte-string literals.
#[repr(transparent)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WordList(
    /// Underlying list of byte words.
    pub(crate) Box<[Box<[u8]>]>,
);

/// 128-bit ASCII first-byte acceptance mask stored as two 64-bit words.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FirstByteMask(
    /// Low (`0..64`) and high (`64..128`) ASCII bitmask words.
    pub(crate) [u64; 2],
);

/// First-byte allow-mask paired with whether non-ASCII or empty source slices remain possible.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FirstByteInfo {
    /// 128-bit ASCII first-byte allow mask.
    pub(crate) mask: FirstByteMask,
    /// Raised when restriction came only from negative ASCII prefixes.
    pub(crate) allows_non_ascii_or_empty: Flag,
}

/// Numeric key wrapping a syntax kind code or fast-gate score.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct KindCodeKey(
    /// Underlying 16-bit kind or score value.
    pub(crate) u16,
);

/// Single byte value wrapper used in rarity and trie-byte APIs.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CompilerByte(
    /// Underlying byte value.
    pub(crate) u8,
);

/// Heuristic rarity score for a byte (higher means rarer in source text).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct RarityScore(
    /// Underlying rarity rank.
    pub(crate) u8,
);

/// Small discrete cost or priority bucket.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CostBucket(
    /// Bucket ordinal.
    pub(crate) u8,
);

/// Primary clause ordering tier used when laying out compiled clauses.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct PrimaryTier(
    /// Tier ordinal.
    pub(crate) u8,
);

/// Compact 16-bit clause identifier stored in dispatch-trie entries.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ClauseU16(
    /// Underlying 16-bit clause index.
    pub(crate) u16,
);

/// 64-bit bitmask over capture slots (`0..64`).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct SlotBitMask(
    /// Raw 64-bit capture slot bitmask.
    pub(crate) u64,
);

/// 64-bit bitmask word used in admission, delta, and trigger tables.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct MaskWord(
    /// Raw 64-bit mask word.
    pub(crate) u64,
);

/// Capability domain of a bound capture slot for compile-time property validation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SlotCapabilityDomain {
    /// Bound strictly to AST nodes (or file/line); validated against `supported_properties`.
    Node,
    /// Bound strictly to lexical tokens; validated against `token_properties`.
    Token,
    /// Bound to mixed `MatchElement::Element`; validated against both masks.
    Mixed,
}

/// Controls whether a VM sub-emission exports captures or only probes existence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ExportCaps {
    /// Existence probe only; do not write capture slots.
    Probe,
    /// Export bound captures into the active row.
    Export,
}

/// Classification of allowed syntax kinds for a through-wrapped field edge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ThroughFieldKinds {
    /// No positive through-wrapped node-only edge exists for this field.
    Absent,
    /// A positive through-wrapped edge exists, but its allowed kind set is wide.
    Any,
    /// A positive through-wrapped edge restricts the immediate field child to these kinds.
    Narrow(Vec<KindBits>),
}

/// Key identifying a pushable comparison between a root fact and a span bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct FactSpanCmpKey {
    /// Root syntax fact property being compared.
    pub(crate) property: SyntaxProperty,
    /// Comparison operator.
    pub(crate) op: Comparison,
    /// Span bound compared against the fact.
    pub(crate) bound: TrieSpanBound,
}

/// Optional root fact-vs-span comparison extracted for trie splitting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RootFactSpanCmp {
    /// No eligible root fact-vs-span comparison was found.
    Absent,
    /// Extracted root fact-vs-span comparison key.
    Found(FactSpanCmpKey),
}

/// Root token requirement flag paired with the derived root first-byte mask.
#[derive(Clone, Copy, Debug)]
pub(crate) struct NeedlesAndMask {
    /// Whether the root shape itself requires token matching.
    pub(crate) root_needs_tokens: Flag,
    /// Derived ASCII first-byte mask for the root shape.
    pub(crate) first_byte: FirstByteMask,
}

/// Heuristic quality score used to prioritize retained required needles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct NeedleScore {
    /// Bonus weight favoring single-alternative needles over disjunctions.
    pub(crate) single: Count,
    /// Minimum byte length across alternatives in the needle.
    pub(crate) min_len: Count,
    /// Minimum per-alternative maximum byte rarity score.
    pub(crate) min_rarity: RarityScore,
    /// Inverted alternative count favoring smaller disjunctions.
    pub(crate) inv_count: Count,
}

/// Mutable lookup result for a uniquely bound exists-path shape.
pub(crate) enum ShapeSlotMut<'a> {
    /// Slot is missing, duplicated, or not on a pure exists path.
    Absent,
    /// Unique mutable reference to the shape binding the slot.
    Found(&'a mut CompiledShape),
}
