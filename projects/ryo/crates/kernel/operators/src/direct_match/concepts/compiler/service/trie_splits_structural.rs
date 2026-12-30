//! Structural and byte-level `DispatchTrie` split planners (`FirstByte`, `HasByte`, `Parent`, `ChildKind`).

use super::super::types::RawClauseIds;
use super::ir_builders;
use super::{classify, gates, trie_select, trie_splits_drain};
use crate::direct_match::concepts::compiler_dag_ir::constants::{NO_CHILD_KIND_ATOM, NO_IR_NODE};
use crate::direct_match::concepts::compiler_dag_ir::schema::ClauseIr;
use crate::direct_match::concepts::compiler_dag_ir::types::{
    AtomBitMask, IrNodeIdx, RequiredByteMask,
};
use crate::direct_match::concepts::compiler_shape::constants::{
    ASCII_LIMIT, WORD_MASK, WORD_SHIFT,
};
use crate::direct_match::concepts::compiler_shape::types::{
    ClauseU16, CompilerByte, FirstByteInfo, RarityScore,
};
use crate::direct_match::concepts::compiler_trie::constants::{
    FIRST_BYTE_UNMAPPED, MAX_FIRST_BYTE_SLOTS, MAX_HAS_BYTE_DEPTH, MAX_TRIE_ARENA_NODES,
    MAX_USED_BYTES, MIN_CHILD_KIND_ENTRIES, NO_USED_FIELD, USED_CHILD_KIND, USED_FIRST_BYTE,
    USED_PARENT, USED_PARENT_ASCEND,
};
use crate::direct_match::concepts::compiler_trie::schema::{
    ActiveShapeIr, BinarySplitOp, Entry, FirstByteEntry, FirstByteSplitPlan, KindLutSplitPlan,
    RestrictedFirstByte, SplitBranch, SplitPlan,
};
use crate::direct_match::concepts::compiler_trie::types::{
    AsciiByteIdx, ByteCountTable, ByteMaskWord, ByteScore, ChildKindPick, EntrySpan, FirstByteLut,
    FirstByteLutSpans, FirstByteSlot, KeyClauseList, KindLutOp, OwnedBuildCtx, ParentAscendScore,
    ParentSteps, ParentTarget, SmallListLen, TrailSlot, TrieAscent, TrieByteFreq, TrieDepth,
    TrieMask, UsedByteList,
};
use crate::direct_match::concepts::program_ir::constants::MAX_VM_REGS;
use crate::direct_match::concepts::program_ir::schema::CompiledShape;
use crate::direct_match::concepts::vm_ir::schema::{CompiledNeedle, RequiredNeedle};
use rustc_hash::FxHashMap;
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::{EdgePath, MatchElement, Navigation};
use ryo_relations::description::types::MultiValuedFields;

/// Computes the 256-bit mask of bytes present in every non-empty alternative of `alts`.
fn needle_group_common_mask(alts: &[CompiledNeedle]) -> RequiredByteMask {
    if alts.is_empty() {
        return RequiredByteMask([0_u64; 4]);
    }
    let mut common = [u64::MAX; 4];
    for alt in alts {
        let bytes = alt.as_ref();
        if bytes.is_empty() {
            return RequiredByteMask([0_u64; 4]);
        }
        let alt_mask = bytes.iter().fold([0_u64; 4], |mut mask, &byte| {
            if let Some(word) = mask.get_mut(usize::from(byte >> WORD_SHIFT)) {
                *word |= 1_u64 << (byte & WORD_MASK);
            }
            mask
        });
        common[0] &= alt_mask[0];
        common[1] &= alt_mask[1];
        common[2] &= alt_mask[2];
        common[3] &= alt_mask[3];
        if common == [0_u64; 4] {
            return RequiredByteMask([0_u64; 4]);
        }
    }
    RequiredByteMask(common)
}

/// Computes the 256-bit mask of all bytes required by at least one needle disjunction on `entry`.
fn entry_required_byte_mask(entry: &Entry<'_>) -> RequiredByteMask {
    match trie_splits_drain::active_shape_ir(entry) {
        ActiveShapeIr::Ir(shape_ir) => shape_ir.hints.required_byte_mask,
        ActiveShapeIr::Raw(shape) => {
            let mut required = [0_u64; 4];
            for RequiredNeedle::AnyOf(alts) in &shape.required_needles {
                let common = needle_group_common_mask(alts);
                required[0] |= common.0[0];
                required[1] |= common.0[1];
                required[2] |= common.0[2];
                required[3] |= common.0[3];
            }
            RequiredByteMask(required)
        }
    }
}

/// Extract the ASCII first-byte mask hint for `entry`.
fn entry_first_byte_info(entry: &Entry<'_>) -> FirstByteInfo {
    match trie_splits_drain::active_shape_ir(entry) {
        ActiveShapeIr::Ir(shape_ir) => shape_ir.hints.first_byte,
        ActiveShapeIr::Raw(shape) => gates::shape_first_byte_info(shape),
    }
}

/// Inspect `entry` for a narrow direct positive `Child` edge eligible for `TrieNode::ChildKind`.
fn extract_entry_child_kinds<'a>(entry: &Entry<'a>, max_kind: Count) -> ChildKindPick<'a> {
    match trie_splits_drain::active_shape_ir(entry) {
        ActiveShapeIr::Ir(shape_ir) => {
            if shape_ir.hints.child_kind_hint.is_empty() {
                ChildKindPick::Absent
            } else {
                ChildKindPick::Found {
                    kinds: shape_ir.hints.child_kind_hint.as_ref(),
                    atom_bit: shape_ir.hints.child_kind_atom_idx,
                }
            }
        }
        ActiveShapeIr::Raw(shape) => {
            let mut best = ChildKindPick::Absent;
            let mut best_len = usize::MAX;
            for ed in &shape.edges {
                if classify::pos_seal(ed.seal) == Flag::Raised
                    && ed.navigation == Navigation::Child
                    && matches!(ed.through, EdgePath::Direct)
                    && ed.target.element == MatchElement::Node
                    && trie_select::is_narrow_kind_set(&ed.target, max_kind) == Flag::Raised
                    && ed.target.kinds.len() < best_len
                {
                    best_len = ed.target.kinds.len();
                    best = ChildKindPick::Found {
                        kinds: ed.target.kinds.as_ref(),
                        atom_bit: NO_CHILD_KIND_ATOM,
                    };
                }
            }
            best
        }
    }
}

/// Appends one `FirstByteEntry` per raised bit in `item.info.mask` into `out`.
pub(super) fn append_first_byte_entries<'a>(
    out: &mut Vec<FirstByteEntry<'a>>,
    item: RestrictedFirstByte<'a>,
) {
    let mut low = item.info.mask.0[0];
    while low != 0 {
        let Ok(bit) = u8::try_from(low.trailing_zeros()) else {
            break;
        };
        low &= low - 1;
        out.push(FirstByteEntry {
            byte: AsciiByteIdx(bit),
            entry: item.entry,
        });
    }
    let mut high = item.info.mask.0[1];
    while high != 0 {
        let Ok(bit) = u8::try_from(high.trailing_zeros()) else {
            break;
        };
        high &= high - 1;
        out.push(FirstByteEntry {
            byte: AsciiByteIdx(64 | bit),
            entry: item.entry,
        });
    }
}

/// Populates `buf` with deduplicated clause IDs from `sub` (already sorted by `cid`).
pub(super) fn fill_unique_sorted_cids(buf: &mut Vec<ClauseU16>, sub: &[FirstByteEntry<'_>]) {
    buf.clear();
    if buf.capacity() > usize::from(ASCII_LIMIT) {
        buf.shrink_to(usize::from(ASCII_LIMIT));
    }
    for item in sub {
        if buf.last() != Some(&item.entry.cid) {
            buf.push(item.entry.cid);
        }
    }
}

/// Deduplicate sorted ASCII byte buckets into a 128-entry LUT and bucket span list.
fn build_first_byte_lut_spans(
    flat_byte_entries: &[FirstByteEntry<'_>],
    restricted_len: Count,
) -> FirstByteLutSpans {
    let mut byte_ranges = [EntrySpan {
        start: Count(0),
        len: Count(0),
    }; 128];
    for (idx, item) in flat_byte_entries.iter().enumerate() {
        if let Some(span) = byte_ranges.get_mut(usize::from(item.byte.0)) {
            if span.len.0 == 0 {
                span.start = Count(idx);
            }
            span.len.0 += 1;
        }
    }
    let mut lut = [FIRST_BYTE_UNMAPPED; 128];
    let mut key_to_slot: FxHashMap<KeyClauseList, FirstByteSlot> = FxHashMap::default();
    let mut bucket_spans = Vec::with_capacity(usize::from(ASCII_LIMIT));
    let mut cid_buf = Vec::with_capacity(restricted_len.0);
    for (byte, &span) in byte_ranges.iter().enumerate() {
        if span.len.0 == 0 {
            continue;
        }
        let Some(sub) = flat_byte_entries.get(span.start.0..span.start.0 + span.len.0) else {
            continue;
        };
        fill_unique_sorted_cids(&mut cid_buf, sub);
        let key = KeyClauseList(Box::from(cid_buf.as_slice()));
        if let Some(&slot) = key_to_slot.get(&key) {
            if let Some(cell) = lut.get_mut(byte) {
                *cell = slot.0;
            }
        } else if bucket_spans.len() < MAX_FIRST_BYTE_SLOTS
            && let Ok(slot_raw) = u8::try_from(bucket_spans.len())
        {
            let slot = FirstByteSlot(slot_raw);
            if key_to_slot.insert(key, slot).is_none()
                && let Some(cell) = lut.get_mut(byte)
            {
                *cell = slot.0;
            }
            bucket_spans.push(span);
        }
    }
    FirstByteLutSpans {
        lut: FirstByteLut(lut),
        bucket_spans,
    }
}

/// Plans a 128-entry ASCII `FirstByte` lookup split node.
pub(super) fn plan_first_byte_split<'a>(
    entries: &[Entry<'a>],
    ctx: OwnedBuildCtx,
) -> SplitPlan<'a> {
    if (ctx.used_mask.0 & USED_FIRST_BYTE.0) != 0
        || !entries
            .iter()
            .any(|entry| entry_first_byte_info(entry).mask.0 != [u64::MAX; 2])
    {
        return SplitPlan::Leaf;
    }
    let mut restricted = Vec::with_capacity(entries.len());
    let mut wildcard = Vec::with_capacity(entries.len());
    for (idx, &entry) in entries.iter().enumerate() {
        let info = entry_first_byte_info(&entry);
        if info.mask.0 == [u64::MAX; 2] {
            wildcard.push(entry);
        } else {
            restricted.push(RestrictedFirstByte {
                ordinal: Count(idx),
                entry,
                info,
            });
        }
    }
    if restricted.is_empty() {
        return SplitPlan::Leaf;
    }
    restricted.sort_unstable_by_key(|item| (item.entry.cid, item.ordinal));
    let non_ascii = restricted
        .iter()
        .filter(|item| item.info.allows_non_ascii_or_empty == Flag::Raised)
        .map(|item| item.entry)
        .collect();
    let mut flat_byte_entries = Vec::with_capacity(restricted.len());
    for &item in &restricted {
        append_first_byte_entries(&mut flat_byte_entries, item);
    }
    flat_byte_entries.sort_unstable_by_key(|item| (item.byte, item.entry.cid));
    let lut_spans = build_first_byte_lut_spans(&flat_byte_entries, Count(restricted.len()));
    let next_mask = TrieMask(ctx.used_mask.0 | USED_FIRST_BYTE.0);
    let next_ctx = OwnedBuildCtx {
        used_mask: next_mask,
        root_used_mask: if ctx.depth.0 == 0 {
            next_mask
        } else {
            ctx.root_used_mask
        },
        ..ctx
    };
    let branch_clauses = ir_builders::build_clause_set(RawClauseIds(
        restricted
            .iter()
            .map(|item| item.entry.cid.0)
            .collect::<Vec<u16>>(),
    ));
    let entries_flat = flat_byte_entries.iter().map(|item| item.entry).collect();
    SplitPlan::Branch(Box::new(SplitBranch::FirstByte(Box::new(
        FirstByteSplitPlan {
            live: trie_select::live_set(entries),
            lut: lut_spans.lut,
            entries_flat,
            bucket_spans: lut_spans.bucket_spans,
            non_ascii,
            wildcard,
            branch_clauses,
            next_ctx,
        },
    ))))
}

/// Increments frequency counters for every raised bit in one 64-bit word of a 256-bit byte mask.
pub(super) fn add_byte_word_counts(
    counts: &mut ByteCountTable,
    base_byte: Count,
    word: ByteMaskWord,
) {
    let mut bits = word.0;
    while bits != 0 {
        let Ok(bit) = usize::try_from(bits.trailing_zeros()) else {
            break;
        };
        bits &= bits - 1;
        if let Some(cnt) = counts.0.get_mut(base_byte.0 | bit) {
            *cnt = cnt.saturating_add(1);
        }
    }
}

/// Increments frequency counters across all four 64-bit words of `required & !excluded`.
pub(super) fn add_byte_mask_counts(
    counts: &mut ByteCountTable,
    required: RequiredByteMask,
    excluded: RequiredByteMask,
) {
    add_byte_word_counts(
        counts,
        Count(0),
        ByteMaskWord(required.0[0] & !excluded.0[0]),
    );
    add_byte_word_counts(
        counts,
        Count(64),
        ByteMaskWord(required.0[1] & !excluded.0[1]),
    );
    add_byte_word_counts(
        counts,
        Count(128),
        ByteMaskWord(required.0[2] & !excluded.0[2]),
    );
    add_byte_word_counts(
        counts,
        Count(192),
        ByteMaskWord(required.0[3] & !excluded.0[3]),
    );
}

/// Append `byte` into a copy of `list` (up to `MAX_USED_BYTES`).
fn push_used_byte(mut list: UsedByteList, byte: CompilerByte) -> UsedByteList {
    let idx = usize::from(list.len.0);
    if let Some(slot) = list.items.get_mut(idx) {
        *slot = byte;
        list.len = SmallListLen(list.len.0.saturating_add(1));
    }
    list
}

/// Plans a `HasByte` split on the highest-scoring shared required byte.
pub(super) fn plan_has_byte_split<'a>(
    entries: &[Entry<'a>],
    ctx: OwnedBuildCtx,
    min_group: Count,
    min_rarity: RarityScore,
) -> SplitPlan<'a> {
    let used_len = usize::from(ctx.used_bytes.len.0);
    if ctx.depth > MAX_HAS_BYTE_DEPTH || entries.len() < min_group.0 || used_len >= MAX_USED_BYTES {
        return SplitPlan::Leaf;
    }
    let mut excluded_raw = [0_u64; 4];
    excluded_raw[0] |= 1_u64;
    if let Some(used_slice) = ctx.used_bytes.items.get(..used_len) {
        for &used in used_slice {
            if let Some(word) = excluded_raw.get_mut(usize::from(used.0 >> WORD_SHIFT)) {
                *word |= 1_u64 << (used.0 & WORD_MASK);
            }
        }
    }
    for byte in 1_u8..=u8::MAX {
        if classify::byte_rarity(CompilerByte(byte)) < min_rarity
            && let Some(word) = excluded_raw.get_mut(usize::from(byte >> WORD_SHIFT))
        {
            *word |= 1_u64 << (byte & WORD_MASK);
        }
    }
    let excluded = RequiredByteMask(excluded_raw);
    let mut counts = ByteCountTable([0_u16; 256]);
    for entry in entries {
        add_byte_mask_counts(&mut counts, entry_required_byte_mask(entry), excluded);
    }
    let mut best_byte = CompilerByte(0);
    let mut best_score = ByteScore {
        count: TrieByteFreq(0),
        rarity: RarityScore(0),
    };
    for (idx, &cnt) in counts.0.iter().enumerate() {
        if usize::from(cnt) < min_group.0 {
            continue;
        }
        let Ok(val) = u8::try_from(idx) else {
            continue;
        };
        let byte = CompilerByte(val);
        let score = ByteScore {
            count: TrieByteFreq(cnt),
            rarity: classify::byte_rarity(byte),
        };
        if score > best_score {
            best_score = score;
            best_byte = byte;
        }
    }
    if best_byte.0 == 0 {
        return SplitPlan::Leaf;
    }
    let mut with_byte = Vec::with_capacity(entries.len());
    let mut wildcard = Vec::with_capacity(entries.len());
    let best_word_idx = usize::from(best_byte.0 >> WORD_SHIFT);
    let best_bit_mask = 1_u64 << (best_byte.0 & WORD_MASK);
    for &entry in entries {
        let mask = entry_required_byte_mask(&entry);
        let has_byte = match mask.0.get(best_word_idx) {
            Some(&word) => (word & best_bit_mask) != 0,
            None => false,
        };
        if has_byte {
            with_byte.push(entry);
        } else {
            wildcard.push(entry);
        }
    }
    let next_ctx = OwnedBuildCtx {
        used_bytes: push_used_byte(ctx.used_bytes, best_byte),
        ..ctx
    };
    SplitPlan::Branch(Box::new(SplitBranch::Binary {
        op: BinarySplitOp::HasByte(best_byte),
        live: trie_select::live_set(entries),
        matched: with_byte,
        wildcard,
        next_ctx,
    }))
}

/// Borrow the underlying `CompiledShape` containing any remaining non-empty `Parent` edges for `entry`.
fn entry_parent_source_shape<'a>(entry: &Entry<'a>) -> &'a CompiledShape {
    match trie_splits_drain::active_shape_ir(entry) {
        ActiveShapeIr::Ir(shape_ir) => &shape_ir.vm_shape,
        ActiveShapeIr::Raw(shape) => shape,
    }
}

/// Counts discriminated and total entries eligible for a `steps`-hop parent ascent split.
fn score_parent_ascend_steps(
    entries: &[Entry<'_>],
    steps: ParentSteps,
    max_kind: Count,
    multi_valued_fields: &MultiValuedFields,
) -> ParentAscendScore {
    let mut disc_count = 0_usize;
    let mut total_count = 0_usize;
    for entry in entries {
        let shape = match trie_splits_drain::active_shape_ir(entry) {
            ActiveShapeIr::Ir(shape_ir) => &shape_ir.vm_shape,
            ActiveShapeIr::Raw(shape) => shape,
        };
        if let ParentTarget::Found { target, .. } =
            trie_select::parent_chain_target(shape, steps, max_kind)
        {
            let has_disc =
                trie_select::shape_has_parent_discriminator(target, max_kind, multi_valued_fields)
                    == Flag::Raised;
            if steps.0 >= 2 || has_disc {
                total_count += 1;
                if has_disc {
                    disc_count += 1;
                }
            }
        }
    }
    ParentAscendScore {
        discriminated: Count(disc_count),
        total: Count(total_count),
        steps,
    }
}

/// Selects the highest-value 1- to 4-step parent ascent depth, returning `ParentSteps(0)` if none applies.
fn best_parent_ascend_steps(
    entries: &[Entry<'_>],
    max_kind: Count,
    multi_valued_fields: &MultiValuedFields,
) -> ParentSteps {
    let scores = [
        score_parent_ascend_steps(entries, ParentSteps(4), max_kind, multi_valued_fields),
        score_parent_ascend_steps(entries, ParentSteps(3), max_kind, multi_valued_fields),
        score_parent_ascend_steps(entries, ParentSteps(2), max_kind, multi_valued_fields),
        score_parent_ascend_steps(entries, ParentSteps(1), max_kind, multi_valued_fields),
    ];
    let mut best = ParentAscendScore {
        discriminated: Count(0),
        total: Count(0),
        steps: ParentSteps(0),
    };
    for score in scores {
        if score.total.0 > 0 && score > best {
            best = score;
        }
    }
    best.steps
}

/// Restore an overflowed parent-ascent entry back to its root shape view.
fn reset_parent_overflow_entry(entry: Entry<'_>) -> Entry<'_> {
    let (node_idx, raw_shape) = match entry.ir {
        ClauseIr::Node(ir) => {
            let root_shape = match ir.nodes.first() {
                Some(root_ir) => &root_ir.vm_shape,
                None => entry.raw_shape,
            };
            (IrNodeIdx(0), root_shape)
        }
        ClauseIr::Passthrough { .. } => (NO_IR_NODE, entry.raw_shape),
    };
    Entry {
        raw_shape,
        node_idx,
        atoms_rem: entry.root_atoms_rem,
        ..entry
    }
}

/// Plans a 1- to 4-step `Parent` ascent split at root depth.
pub(super) fn plan_parent_ascend_split<'a>(
    entries: &[Entry<'a>],
    ctx: OwnedBuildCtx,
    arena_len: Count,
) -> SplitPlan<'a> {
    if ctx.depth.0 != 0
        || (ctx.used_mask.0 & USED_PARENT_ASCEND.0) != 0
        || arena_len.0 >= MAX_TRIE_ARENA_NODES
        || usize::from(ctx.trail_len.0) >= MAX_VM_REGS
    {
        return SplitPlan::Leaf;
    }
    let best_steps = best_parent_ascend_steps(entries, ctx.max_kind, &ctx.multi_valued_fields);
    if best_steps.0 == 0 {
        return SplitPlan::Leaf;
    }
    let mut raw = Vec::with_capacity(entries.len());
    let mut wildcard = Vec::with_capacity(entries.len());
    for &entry in entries {
        let shape = entry_parent_source_shape(&entry);
        if let ParentTarget::Found { kinds, target } =
            trie_select::parent_chain_target(shape, best_steps, ctx.max_kind)
            && (best_steps.0 >= 2
                || trie_select::shape_has_parent_discriminator(
                    target,
                    ctx.max_kind,
                    &ctx.multi_valued_fields,
                ) == Flag::Raised)
        {
            let next = Entry {
                raw_shape: target,
                node_idx: NO_IR_NODE,
                atoms_rem: AtomBitMask(0),
                ..entry
            };
            trie_splits_drain::push_kind_entries(&mut raw, kinds, ctx.max_kind, next);
        } else {
            wildcard.push(entry);
        }
    }
    let mut buckets = trie_splits_drain::build_kind_buckets_plan(raw);
    wildcard.extend(buckets.overflow.drain(..).map(reset_parent_overflow_entry));
    let par_ctx = OwnedBuildCtx {
        depth: TrieDepth(ctx.depth.0.saturating_add(1)),
        trail_len: TrailSlot(ctx.trail_len.0.saturating_add(1)),
        used_mask: TrieMask(USED_PARENT.0 | USED_PARENT_ASCEND.0),
        root_used_mask: TrieMask(ctx.used_mask.0 | USED_PARENT_ASCEND.0),
        used_fields_head: NO_USED_FIELD,
        used_bytes: UsedByteList {
            items: [CompilerByte(0), CompilerByte(0), CompilerByte(0)],
            len: SmallListLen(0),
        },
        ascent: TrieAscent::AscendedParent,
        ..ctx
    };
    let fb_mask = TrieMask(ctx.used_mask.0 | USED_PARENT_ASCEND.0);
    let fb_ctx = OwnedBuildCtx {
        used_mask: fb_mask,
        root_used_mask: fb_mask,
        ..ctx
    };
    SplitPlan::Branch(Box::new(SplitBranch::KindLut(Box::new(KindLutSplitPlan {
        op: KindLutOp::ParentAscend(best_steps),
        live: trie_select::live_set(entries),
        buckets,
        branch_ctx: par_ctx,
        wildcard,
        wild_ctx: fb_ctx,
    }))))
}

/// Restores a `ClosedChildScan` atom bit on an overflow entry so `drain` consumes it.
fn restore_child_kind_atom(entry: Entry<'_>) -> Entry<'_> {
    if let ActiveShapeIr::Ir(shape_ir) = trie_splits_drain::active_shape_ir(&entry)
        && shape_ir.hints.child_kind_atom_idx != NO_CHILD_KIND_ATOM
    {
        let mut restored = entry;
        let mask = 1_u64 << shape_ir.hints.child_kind_atom_idx.0;
        restored.atoms_rem = AtomBitMask(restored.atoms_rem.0 | mask);
        if restored.node_idx == IrNodeIdx(0) {
            restored.root_atoms_rem = AtomBitMask(restored.root_atoms_rem.0 | mask);
        }
        return restored;
    }
    entry
}

/// Plans a `ChildKind` split when at least 3 entries constrain a direct node child.
pub(super) fn plan_child_kind_split<'a>(
    entries: &[Entry<'a>],
    ctx: OwnedBuildCtx,
) -> SplitPlan<'a> {
    if ctx.ascent == TrieAscent::AscendedParent
        || (ctx.used_mask.0 & USED_CHILD_KIND.0) != 0
        || entries.len() < MIN_CHILD_KIND_ENTRIES
    {
        return SplitPlan::Leaf;
    }
    let mut eligible = 0_usize;
    for entry in entries {
        if !matches!(
            extract_entry_child_kinds(entry, ctx.max_kind),
            ChildKindPick::Absent
        ) {
            eligible += 1;
        }
    }
    if eligible < MIN_CHILD_KIND_ENTRIES {
        return SplitPlan::Leaf;
    }
    let mut raw = Vec::with_capacity(entries.len());
    let mut wildcard = Vec::with_capacity(entries.len());
    for &entry in entries {
        match extract_entry_child_kinds(&entry, ctx.max_kind) {
            ChildKindPick::Found { kinds, atom_bit } => {
                let next = if atom_bit == NO_CHILD_KIND_ATOM {
                    entry
                } else {
                    trie_splits_drain::consume_atom(entry, atom_bit)
                };
                trie_splits_drain::push_kind_entries(&mut raw, kinds, ctx.max_kind, next);
            }
            ChildKindPick::Absent => wildcard.push(entry),
        }
    }
    let mut buckets = trie_splits_drain::build_kind_buckets_plan(raw);
    wildcard.extend(buckets.overflow.drain(..).map(restore_child_kind_atom));
    let next_ctx = OwnedBuildCtx {
        used_mask: TrieMask(ctx.used_mask.0 | USED_CHILD_KIND.0),
        after_child_kind: Flag::Raised,
        ..ctx
    };
    SplitPlan::Branch(Box::new(SplitBranch::KindLut(Box::new(KindLutSplitPlan {
        op: KindLutOp::ChildKind,
        live: trie_select::live_set(entries),
        buckets,
        branch_ctx: next_ctx,
        wildcard,
        wild_ctx: next_ctx,
    }))))
}
