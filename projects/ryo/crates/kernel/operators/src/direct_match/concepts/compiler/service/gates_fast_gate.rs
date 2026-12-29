//! Compact per-clause pre-matcher fast gate derivation (`ClauseFastGate`).

use super::super::types::{
    ByteSliceRef, CompilerByte, CostBucket, DraftClause, KindCodeKey, NeedleBytes,
    NeedlePairChoice, NeedlePairRank,
};
use super::classify;
use crate::direct_match::concepts::vm_ir::schema::{
    CapturePattern, ClauseFastGate, CompiledNeedle, CompiledRegex, RequiredNeedle,
};
use crate::direct_match::schema::FG_HAS_SCOPED_GUARDS;
use crate::direct_match::schema::internal::{
    CompiledEdge, CompiledShape, FG_HAS_FIRST_BYTE, FG_HAS_MAX_END, FG_HAS_NEEDLES,
    FG_NEEDLE_TWICE, FG_NEEDS_NEXT, FG_NEEDS_PREV, MaxByteOffset,
};
use ryo_language::Flag;
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, MatchElement, MatchProperty, MatchValue, Navigation,
};
use ryo_table::table::types::Count;

/// Retained scratch capacity cap for reusable needle-pair picker buffers.
const MAX_PICKER_CAP: usize = 64;

/// Picks the rarest nonzero byte from `bytes`, or zero if none exists.
fn pick_rarest_byte(bytes: ByteSliceRef<'_>) -> CompilerByte {
    bytes
        .0
        .iter()
        .copied()
        .filter(|&byte| byte != 0)
        .max_by_key(|&byte| classify::byte_rarity(CompilerByte(byte)))
        .map_or(CompilerByte(0), CompilerByte)
}

/// Reusable scratch state for picking the highest-rarity 1- or 2-byte cover of a needle group.
struct NeedlePairPicker {
    /// Per-alternative 256-bit byte membership masks.
    alt_masks: Vec<[u64; 4]>,
    /// Deduplicated candidate cover bytes.
    cands: Vec<u8>,
    /// 256-bit deduplication mask for `cands`.
    seen: [u64; 4],
}

/// Outcome of the fast single-byte cover pass before searching 2-byte covers.
enum SingleCoverOutcome {
    /// Exact single-byte cover or impossible empty needle group already decided.
    Decided(NeedlePairChoice),
    /// No single byte covers all alternatives; `alt_masks` is populated for 2-byte cover search.
    NeedsPair,
}

impl NeedlePairPicker {
    /// Creates a reusable picker with preallocated scratch buffers.
    fn with_capacity() -> Self {
        Self {
            alt_masks: Vec::with_capacity(16),
            cands: Vec::with_capacity(32),
            seen: [0_u64; 4],
        }
    }

    /// Adds `byte` to `self.cands` if nonzero and not yet marked in `self.seen`.
    #[inline]
    fn add_cand(&mut self, byte: u8) {
        if byte == 0 {
            return;
        }
        let word_idx = usize::from(byte >> 6_u8);
        let bit = 1_u64 << (byte & 63_u8);
        if let Some(word) = self.seen.get_mut(word_idx)
            && (*word & bit) == 0
        {
            *word |= bit;
            self.cands.push(byte);
        }
    }

    /// Checks for a single covering byte across `alts` and populates `self.alt_masks`.
    fn try_pick_single(&mut self, alts: &[CompiledNeedle]) -> SingleCoverOutcome {
        if let [only] = alts {
            let rarest = pick_rarest_byte(ByteSliceRef(only.as_ref()));
            return SingleCoverOutcome::Decided(if rarest.0 != 0 {
                NeedlePairChoice::Pair {
                    bytes: NeedleBytes {
                        first: rarest,
                        second: CompilerByte(0),
                    },
                    rank: NeedlePairRank {
                        kind: CostBucket(2),
                        score: KindCodeKey(u16::from(classify::byte_rarity(rarest).0)),
                    },
                }
            } else {
                NeedlePairChoice::Absent
            });
        }
        let Some((first, rest)) = alts.split_first() else {
            return SingleCoverOutcome::Decided(NeedlePairChoice::Absent);
        };
        if rest.is_empty() {
            return SingleCoverOutcome::Decided(NeedlePairChoice::Absent);
        }
        self.alt_masks.clear();
        self.alt_masks.shrink_to(MAX_PICKER_CAP);
        let mut common_mask = [u64::MAX; 4];
        for alt in alts {
            let raw = alt.as_ref();
            if raw.is_empty() {
                return SingleCoverOutcome::Decided(NeedlePairChoice::Absent);
            }
            let mask = slice_byte_mask(raw);
            common_mask[0] &= mask[0];
            common_mask[1] &= mask[1];
            common_mask[2] &= mask[2];
            common_mask[3] &= mask[3];
            self.alt_masks.push(mask);
        }
        let common = first
            .as_ref()
            .iter()
            .copied()
            .filter(|&byte| {
                byte != 0
                    && common_mask
                        .get(usize::from(byte >> 6_u8))
                        .is_some_and(|&word| (word & (1_u64 << (byte & 63_u8))) != 0)
            })
            .max_by_key(|&byte| classify::byte_rarity(CompilerByte(byte)));
        if let Some(byte) = common {
            return SingleCoverOutcome::Decided(NeedlePairChoice::Pair {
                bytes: NeedleBytes {
                    first: CompilerByte(byte),
                    second: CompilerByte(0),
                },
                rank: NeedlePairRank {
                    kind: CostBucket(2),
                    score: KindCodeKey(u16::from(classify::byte_rarity(CompilerByte(byte)).0)),
                },
            });
        }
        SingleCoverOutcome::NeedsPair
    }

    /// Searches for the highest-rarity 2-byte cover across `alts` using populated `self.alt_masks`.
    fn pick_pair_cover(&mut self, alts: &[CompiledNeedle]) -> NeedlePairChoice {
        self.cands.clear();
        self.cands.shrink_to(MAX_PICKER_CAP);
        self.seen = [0_u64; 4];
        if let Some(shortest) = alts.iter().min_by_key(|alt| alt.as_ref().len()) {
            for &byte in shortest.as_ref() {
                self.add_cand(byte);
            }
        }
        for alt in alts {
            let rarest = pick_rarest_byte(ByteSliceRef(alt.as_ref())).0;
            self.add_cand(rarest);
            if let Some(&lead) = alt.as_ref().first() {
                self.add_cand(lead);
            }
        }
        let mut cover = NeedleBytes {
            first: CompilerByte(0),
            second: CompilerByte(0),
        };
        let mut best_sc = 0_u16;
        for (idx, &first_byte) in self.cands.iter().enumerate() {
            let rem_common = intersect_uncovered_masks(&self.alt_masks, first_byte);
            let rest_cands = match self.cands.get(idx + 1..) {
                Some(slice) => slice,
                None => &[],
            };
            let second = pick_best_second_cand(rest_cands, rem_common);
            if second.0 != 0 {
                let score = u16::from(classify::byte_rarity(CompilerByte(first_byte)).0)
                    + u16::from(classify::byte_rarity(second).0);
                if score > best_sc {
                    best_sc = score;
                    cover = NeedleBytes {
                        first: CompilerByte(first_byte),
                        second,
                    };
                }
            }
        }
        if cover.first.0 != 0 {
            NeedlePairChoice::Pair {
                bytes: cover,
                rank: NeedlePairRank {
                    kind: CostBucket(1),
                    score: KindCodeKey(best_sc),
                },
            }
        } else {
            NeedlePairChoice::Absent
        }
    }
}

/// Builds a 256-bit byte membership mask for `bytes`.
fn slice_byte_mask(bytes: &[u8]) -> [u64; 4] {
    let mut mask = [0_u64; 4];
    for &byte in bytes {
        if let Some(word) = mask.get_mut(usize::from(byte >> 6_u8)) {
            *word |= 1_u64 << (byte & 63_u8);
        }
    }
    mask
}

/// Intersects the byte masks of all alternatives not already covered by `covered_byte`.
fn intersect_uncovered_masks(alt_masks: &[[u64; 4]], covered_byte: u8) -> [u64; 4] {
    let word_idx = usize::from(covered_byte >> 6_u8);
    let bit = 1_u64 << (covered_byte & 63_u8);
    let mut rem_common = [u64::MAX; 4];
    for &alt_mask in alt_masks {
        if alt_mask
            .get(word_idx)
            .is_some_and(|&word| (word & bit) == 0)
        {
            rem_common[0] &= alt_mask[0];
            rem_common[1] &= alt_mask[1];
            rem_common[2] &= alt_mask[2];
            rem_common[3] &= alt_mask[3];
        }
    }
    rem_common
}

/// Picks the candidate in `rest_cands` present in `rem_common` with highest rarity.
fn pick_best_second_cand(rest_cands: &[u8], rem_common: [u64; 4]) -> CompilerByte {
    let mut best_byte = 0_u8;
    let mut best_rar = 0_u8;
    for &second_byte in rest_cands {
        if rem_common
            .get(usize::from(second_byte >> 6_u8))
            .is_some_and(|&word| (word & (1_u64 << (second_byte & 63_u8))) != 0)
        {
            let rar = classify::byte_rarity(CompilerByte(second_byte)).0;
            if rar > best_rar {
                best_rar = rar;
                best_byte = second_byte;
            }
        }
    }
    CompilerByte(best_byte)
}

/// Returns [`Flag::Raised`] if `set` is non-empty and every literal in `set` contains `byte`.
fn word_set_forces_byte(set: &[Box<[u8]>], byte: u8) -> Flag {
    if set.is_empty() {
        return Flag::Lowered;
    }
    for word in set {
        if memchr::memchr(byte, word.as_ref()).is_none() {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Action taken once a token shape's `source_one_of` sets prove it forces `byte`.
enum TwiceForceAction<'a> {
    /// Token is the first forced occurrence; inspect its positive sibling token edges next.
    InspectSiblings(&'a [CompiledEdge]),
    /// Token is a sibling of an already-forced token; immediately proves two distinct occurrences.
    ConfirmTwice,
}

/// Single unified worklist item for `requires_byte_twice`.
enum TwiceTask<'a> {
    /// Descend through positive child/field/descendant edges.
    Descend(&'a [CompiledEdge]),
    /// Check whether any positive sibling token edge forces `byte`.
    CheckSiblings(&'a [CompiledEdge]),
    /// Test whether any `source_one_of` word set forces `byte`, then execute `action`.
    CheckForceSets {
        /// Remaining `source_one_of` sets to check on the token shape.
        sets: &'a [Box<[Box<[u8]>]>],
        /// Follow-up action when a set forces `byte`.
        action: TwiceForceAction<'a>,
    },
}

/// Iteratively checks whether matching `root` forces at least two distinct occurrences of `byte`.
fn requires_byte_twice(root: &CompiledShape, byte: u8) -> Flag {
    let mut stack: Vec<TwiceTask<'_>> = Vec::with_capacity(16);
    if !root.edges.is_empty() {
        stack.push(TwiceTask::Descend(&root.edges));
        if root.element == MatchElement::Token && !root.source_one_of.is_empty() {
            stack.push(TwiceTask::CheckForceSets {
                sets: &root.source_one_of,
                action: TwiceForceAction::InspectSiblings(&root.edges),
            });
        }
    }
    while let Some(task) = stack.pop() {
        match task {
            TwiceTask::CheckForceSets { sets, action } => {
                let Some((set, rest)) = sets.split_first() else {
                    continue;
                };
                if word_set_forces_byte(set, byte) == Flag::Raised {
                    match action {
                        TwiceForceAction::ConfirmTwice => return Flag::Raised,
                        TwiceForceAction::InspectSiblings(edges) => {
                            stack.push(TwiceTask::CheckSiblings(edges));
                        }
                    }
                } else if !rest.is_empty() {
                    stack.push(TwiceTask::CheckForceSets { sets: rest, action });
                } else {
                    // Exhausted all sets on this shape without forcing `byte`.
                }
            }
            TwiceTask::CheckSiblings(edges) => {
                let Some((edge, rest)) = edges.split_first() else {
                    continue;
                };
                if !rest.is_empty() {
                    stack.push(TwiceTask::CheckSiblings(rest));
                }
                if classify::pos_seal(edge.seal) == Flag::Raised
                    && matches!(
                        edge.navigation,
                        Navigation::Prior
                            | Navigation::Prev
                            | Navigation::After
                            | Navigation::Before
                            | Navigation::Next
                    )
                    && edge.target.element == MatchElement::Token
                    && !edge.target.source_one_of.is_empty()
                {
                    stack.push(TwiceTask::CheckForceSets {
                        sets: &edge.target.source_one_of,
                        action: TwiceForceAction::ConfirmTwice,
                    });
                }
            }
            TwiceTask::Descend(edges) => {
                let Some((edge, rest)) = edges.split_first() else {
                    continue;
                };
                if !rest.is_empty() {
                    stack.push(TwiceTask::Descend(rest));
                }
                if classify::pos_seal(edge.seal) == Flag::Raised
                    && matches!(
                        edge.navigation,
                        Navigation::Child | Navigation::Field(_) | Navigation::Descendant
                    )
                    && !edge.target.edges.is_empty()
                {
                    stack.push(TwiceTask::Descend(&edge.target.edges));
                    if edge.target.element == MatchElement::Token
                        && !edge.target.source_one_of.is_empty()
                    {
                        stack.push(TwiceTask::CheckForceSets {
                            sets: &edge.target.source_one_of,
                            action: TwiceForceAction::InspectSiblings(&edge.target.edges),
                        });
                    }
                }
            }
        }
    }
    Flag::Lowered
}

/// Computes the minimum required UTF-8 byte length of a root match from all positive predicates.
fn compute_root_min_len(draft: &DraftClause) -> usize {
    let root = &draft.root;
    let mut min_len = 0_usize;
    for set in &root.source_one_of {
        if let Some(len) = set.iter().map(|bytes| bytes.len()).min() {
            min_len = min_len.max(len);
        }
    }
    for RequiredNeedle::AnyOf(alts) in &root.required_needles {
        if let Some(len) = alts.iter().map(|bytes| bytes.as_ref().len()).min() {
            min_len = min_len.max(len);
        }
    }
    if let CapturePattern::Group(re) = &root.capture_pattern
        && let Ok(hir) = regex_syntax::parse(re.as_str())
        && let Some(len) = hir.properties().minimum_len()
    {
        min_len = min_len.max(len);
    }
    for re in &root.matches {
        min_len = min_len.max(match re {
            CompiledRegex::StartsWith(prefix) => prefix.len(),
            CompiledRegex::EndsWith(suffix) => suffix.len(),
            CompiledRegex::ExactOneOf(set) => set.iter().map(|word| word.len()).min().unwrap_or(0),
            CompiledRegex::SingleByteClass(_) => 1,
            CompiledRegex::PrefixAsciiClass(data) => data.prefix.len() + usize::from(data.min_rep),
            CompiledRegex::AnyAsciiOrWords(data) => {
                if data.mask == [0, 0] {
                    data.words.iter().map(|word| word.len()).min().unwrap_or(0)
                } else {
                    1
                }
            }
            CompiledRegex::StartsWithOneOf(data) => data.min_len,
            CompiledRegex::Full(data) => data.min_len,
        });
    }
    if matches!(root.capture_pattern, CapturePattern::Whole) {
        let slot = match root.capture {
            CaptureMode::Project => Count(0),
            CaptureMode::Operand(operand) | CaptureMode::KeyOnly(operand) => operand,
            CaptureMode::Local => return min_len,
        };
        let is_root_text = |inner: &MatchValue| {
            matches!(
                inner,
                MatchValue::Read(read_slot, MatchProperty::Text) if *read_slot == slot
            )
        };
        for cond in &draft.clause.conditions {
            let bound = match (
                &cond.condition.left,
                cond.condition.comparison,
                &cond.condition.right,
            ) {
                (MatchValue::CharLen(inner), Comparison::Greater, MatchValue::Number(num))
                | (MatchValue::Number(num), Comparison::Less, MatchValue::CharLen(inner))
                    if is_root_text(inner) =>
                {
                    i64::from(*num)
                        .checked_add(1)
                        .and_then(|val| usize::try_from(val).ok())
                        .unwrap_or(0)
                }
                (
                    MatchValue::CharLen(inner),
                    Comparison::AtLeast | Comparison::Equal,
                    MatchValue::Number(num),
                )
                | (
                    MatchValue::Number(num),
                    Comparison::AtMost | Comparison::Equal,
                    MatchValue::CharLen(inner),
                ) if is_root_text(inner) => usize::try_from(i64::from(*num)).unwrap_or(0),
                _ => 0,
            };
            min_len = min_len.max(bound);
        }
    }
    min_len
}

/// Builds the common base fields of a `ClauseFastGate` before needle/first-byte gating.
fn compute_fast_gate_base(draft: &DraftClause) -> ClauseFastGate {
    let root = &draft.root;
    let max_end = match draft.max_end {
        MaxByteOffset::AtMost(offset) => offset.0,
        MaxByteOffset::Unbounded => u32::MAX,
    };
    let min_len = compute_root_min_len(draft);
    let mut flags = 0_u8;
    if max_end != u32::MAX {
        flags |= FG_HAS_MAX_END;
    }
    if root.requires_after == Flag::Raised {
        flags |= FG_NEEDS_PREV;
    }
    if root.requires_before == Flag::Raised {
        flags |= FG_NEEDS_NEXT;
    }
    if draft.clause.scoped_guards.req != 0 || draft.clause.scoped_guards.forbid != 0 {
        flags |= FG_HAS_SCOPED_GUARDS;
    }
    ClauseFastGate {
        min_len: u16::try_from(min_len).unwrap_or(u16::MAX),
        needle_a: 0,
        needle_b: 0,
        flags,
        max_end,
    }
}

/// Strips needle and first-byte gate fields when the clause is already fully text-indexed by the DAG.
pub(super) fn strip_text_indexed_fields(gate: &mut ClauseFastGate) {
    gate.needle_a = 0;
    gate.needle_b = 0;
    gate.flags &= !(FG_HAS_FIRST_BYTE | FG_HAS_NEEDLES | FG_NEEDLE_TWICE);
}

/// Strips `FG_HAS_SCOPED_GUARDS` when `DagAtom::ScopedGuards` is already proven by `DecisionDag`.
pub(super) fn strip_dag_proven_scoped_guards(gate: &mut ClauseFastGate) {
    gate.flags &= !FG_HAS_SCOPED_GUARDS;
}

/// Derives the compact pre-matcher `ClauseFastGate` for a non-text-indexed draft clause.
pub(super) fn compute_fast_gate_unindexed(draft: &DraftClause) -> ClauseFastGate {
    let root = &draft.root;
    let mut gate = compute_fast_gate_base(draft);
    let mut has_needles = Flag::Lowered;
    let mut best_rank = NeedlePairRank {
        kind: CostBucket(0),
        score: KindCodeKey(0),
    };
    let mut picker = NeedlePairPicker::with_capacity();
    for RequiredNeedle::AnyOf(alts) in &root.required_needles {
        has_needles = Flag::Raised;
        let choice = match picker.try_pick_single(alts) {
            SingleCoverOutcome::Decided(decided) => decided,
            SingleCoverOutcome::NeedsPair => picker.pick_pair_cover(alts),
        };
        if let NeedlePairChoice::Pair { bytes, rank } = choice
            && rank > best_rank
        {
            best_rank = rank;
            gate.needle_a = bytes.first.0;
            gate.needle_b = bytes.second.0;
        }
    }
    if draft.clause.first_byte != [u64::MAX; 2] {
        gate.flags |= FG_HAS_FIRST_BYTE;
    }
    if has_needles == Flag::Raised {
        gate.flags |= FG_HAS_NEEDLES;
    }
    if gate.needle_a != 0
        && gate.needle_b == 0
        && requires_byte_twice(root, gate.needle_a) == Flag::Raised
    {
        gate.flags |= FG_NEEDLE_TWICE;
    }
    gate
}
