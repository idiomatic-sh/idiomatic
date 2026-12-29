//! Structural and byte-level `DispatchTrie` split builders (`FirstByte`, `HasByte`, `Parent`, `ChildKind`).

use super::super::super::constants::{
    ASCII_LIMIT, MAX_HAS_BYTE_DEPTH, MAX_TRIE_ARENA_NODES, USED_CHILD_KIND, USED_FIRST_BYTE,
    USED_PARENT, USED_PARENT_ASCEND, WORD_MASK, WORD_SHIFT,
};
use super::super::super::types::{
    BuildCtx, CompilerByte, Entry, KindBucket, KindCodeKey, ParentTarget, RarityScore, TrieAscent,
    TrieBuildState, TrieChoice, TrieDepth, TrieMask,
};
use super::super::dag_ir::ClauseIr;
use super::super::{classify, gates, trie_select};
use super::drain::{ActiveShapeIr, active_shape_ir, consume_atom};
use super::{compile_kind_lut, push_entry_for_kinds};
use crate::direct_match::concepts::vm_ir::schema::{CompiledNeedle, RequiredNeedle, TrieId};
use crate::direct_match::concepts::vm_ir::trie::{
    ClauseSet, FirstByteSplit, KindLut, SplitKey, TrieNode,
};
use crate::direct_match::schema::internal::{CompiledShape, MAX_VM_REGS};
use rustc_hash::FxHashMap;
use ryo_language::{Count, Flag, KindBits};
use ryo_plan::pattern_plan::types::{EdgePath, MatchElement, Navigation};
use ryo_relations::description::types::MultiValuedFields;

/// Computes the 256-bit mask of bytes present in every non-empty alternative of `alts`.
fn needle_group_common_mask(alts: &[CompiledNeedle]) -> [u64; 4] {
    if alts.is_empty() {
        return [0_u64; 4];
    }
    let mut common = [u64::MAX; 4];
    for alt in alts {
        let bytes = alt.as_ref();
        if bytes.is_empty() {
            return [0_u64; 4];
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
            return [0_u64; 4];
        }
    }
    common
}

/// Computes the 256-bit mask of all bytes required by at least one needle disjunction on `entry`.
fn entry_required_byte_mask(entry: &Entry<'_>) -> [u64; 4] {
    match active_shape_ir(entry) {
        ActiveShapeIr::Ir(shape_ir) => shape_ir.hints.required_byte_mask,
        ActiveShapeIr::Raw(shape) => {
            let mut required = [0_u64; 4];
            for RequiredNeedle::AnyOf(alts) in &shape.required_needles {
                let common = needle_group_common_mask(alts);
                required[0] |= common[0];
                required[1] |= common[1];
                required[2] |= common[2];
                required[3] |= common[3];
            }
            required
        }
    }
}

/// Extract the ASCII first-byte mask hint for `entry`.
fn entry_first_byte_info(entry: &Entry<'_>) -> gates::FirstByteInfo {
    match active_shape_ir(entry) {
        ActiveShapeIr::Ir(shape_ir) => shape_ir.hints.first_byte,
        ActiveShapeIr::Raw(shape) => gates::shape_first_byte_info(shape),
    }
}

/// Extract narrow positive direct child kinds (and optional `ClosedChildScan` atom bit) for `ChildKind`.
enum ChildKindPick<'a> {
    /// Entry has no narrow positive direct child edge.
    Absent,
    /// Narrow direct child kinds plus optional `DagAtom::ClosedChildScan` bit (`u8::MAX` if none).
    Found {
        /// Allowed narrow child kinds.
        kinds: &'a [KindBits],
        /// Optional atom bit discharged by taking this `ChildKind` branch (`u8::MAX` if filter-only).
        atom_bit: u8,
    },
}

/// Inspect `entry` for a narrow direct positive `Child` edge eligible for `TrieNode::ChildKind`.
fn extract_entry_child_kinds<'a>(entry: &Entry<'a>, max_kind: Count) -> ChildKindPick<'a> {
    match active_shape_ir(entry) {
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
        ActiveShapeIr::Raw(shape) => match shape
            .edges
            .iter()
            .filter(|ed| {
                classify::pos_seal(ed.seal) == Flag::Raised
                    && ed.navigation == Navigation::Child
                    && matches!(ed.through, EdgePath::Direct)
                    && ed.target.element == MatchElement::Node
                    && trie_select::is_narrow_kind_set(&ed.target, max_kind) == Flag::Raised
            })
            .min_by_key(|ed| ed.target.kinds.len())
        {
            Some(ed) => ChildKindPick::Found {
                kinds: ed.target.kinds.as_ref(),
                atom_bit: u8::MAX,
            },
            None => ChildKindPick::Absent,
        },
    }
}

/// Accumulator distributing first-byte-restricted entries into ASCII and non-ASCII buckets.
struct FirstByteBuckets<'a> {
    /// Per-ASCII-byte entry buckets (`0..128`).
    by_byte: Vec<Vec<Entry<'a>>>,
    /// Entries whose first-byte constraint still allows non-ASCII or empty text.
    non_ascii: Vec<Entry<'a>>,
}

impl<'a> FirstByteBuckets<'a> {
    /// Pushes `entry` into every ASCII bucket selected by `bits` at `base_byte`.
    fn push_word(&mut self, base_byte: usize, mut bits: u64, entry: Entry<'a>) {
        while bits != 0 {
            let Ok(bit) = usize::try_from(bits.trailing_zeros()) else {
                break;
            };
            bits &= bits - 1;
            if let Some(bucket) = self.by_byte.get_mut(base_byte | bit) {
                bucket.push(entry);
            }
        }
    }

    /// Distributes one restricted entry across its ASCII bitmask words and optional non-ASCII bucket.
    fn push_entry(&mut self, entry: Entry<'a>, info: gates::FirstByteInfo) {
        self.push_word(0, info.mask.0[0], entry);
        self.push_word(64, info.mask.0[1], entry);
        if info.allows_non_ascii_or_empty == Flag::Raised {
            self.non_ascii.push(entry);
        }
    }
}

/// Reusable scratch buffer for deduplicating sorted clause IDs without per-bucket allocation.
struct CidKeyBuf {
    /// Deduplicated sorted 16-bit clause IDs for the current byte bucket.
    buf: Vec<u16>,
}

impl CidKeyBuf {
    /// Populates `self.buf` with deduplicated clause IDs from `sub` (already sorted by `cid`).
    fn fill_unique_sorted(&mut self, sub: &[Entry<'_>]) {
        self.buf.clear();
        if self.buf.capacity() > 128 {
            self.buf.shrink_to(128);
        }
        for entry in sub {
            if self.buf.last() != Some(&entry.cid.0) {
                self.buf.push(entry.cid.0);
            }
        }
    }
}

/// Attempts to build a 128-entry ASCII `FirstByte` lookup split node.
pub(in super::super) fn build_first_byte_split(
    state: &mut TrieBuildState,
    entries: &[Entry<'_>],
    ctx: BuildCtx<'_>,
) -> TrieChoice {
    if (ctx.used_mask.0 & USED_FIRST_BYTE) != 0 {
        return TrieChoice::Unbuilt;
    }
    let mut restricted: Vec<(usize, Entry<'_>, gates::FirstByteInfo)> =
        Vec::with_capacity(entries.len());
    let mut wildcard = Vec::with_capacity(entries.len());
    for (idx, &entry) in entries.iter().enumerate() {
        let info = entry_first_byte_info(&entry);
        if info.mask.0 == [u64::MAX; 2] {
            wildcard.push(entry);
        } else {
            restricted.push((idx, entry, info));
        }
    }
    if restricted.is_empty() {
        return TrieChoice::Unbuilt;
    }
    restricted.sort_unstable_by_key(|(idx, entry, _)| (entry.cid.0, *idx));
    let mut fb_buckets = FirstByteBuckets {
        by_byte: vec![Vec::new(); usize::from(ASCII_LIMIT)],
        non_ascii: Vec::with_capacity(restricted.len()),
    };
    for &(_, entry, info) in &restricted {
        fb_buckets.push_entry(entry, info);
    }
    let mut lut = [u8::MAX; 128];
    let mut key_to_slot: FxHashMap<Box<[u16]>, u8> = FxHashMap::default();
    let mut bucket_entries: Vec<Vec<Entry<'_>>> = Vec::with_capacity(usize::from(ASCII_LIMIT));
    let mut cid_key = CidKeyBuf {
        buf: Vec::with_capacity(restricted.len()),
    };
    for (byte, sub) in fb_buckets.by_byte.into_iter().enumerate() {
        if sub.is_empty() {
            continue;
        }
        cid_key.fill_unique_sorted(&sub);
        if let Some(&slot) = key_to_slot.get(cid_key.buf.as_slice()) {
            if let Some(cell) = lut.get_mut(byte) {
                *cell = slot;
            }
        } else if let Ok(slot) = u8::try_from(bucket_entries.len())
            && slot < u8::MAX
        {
            key_to_slot.extend([(Box::<[u16]>::from(cid_key.buf.as_slice()), slot)]);
            if let Some(cell) = lut.get_mut(byte) {
                *cell = slot;
            }
            bucket_entries.push(sub);
        } else {
            // Exceeded 255 distinct first-byte buckets; byte remains unmapped in LUT.
        }
    }
    let next_mask = TrieMask(ctx.used_mask.0 | USED_FIRST_BYTE);
    let next_ctx = BuildCtx {
        used_mask: next_mask,
        root_used_mask: if ctx.depth.0 == 0 {
            next_mask
        } else {
            ctx.root_used_mask
        },
        ..ctx
    };
    let branch_clauses = ClauseSet::from(
        restricted
            .iter()
            .map(|(_, entry, _)| entry.cid.0)
            .collect::<Vec<u16>>(),
    );
    let buckets: Vec<TrieId> = bucket_entries
        .into_iter()
        .map(|sub| state.build_node(&sub, next_ctx))
        .collect();
    let non_ascii = state.build_node(&fb_buckets.non_ascii, next_ctx);
    let wild_id = state.build_node(&wildcard, next_ctx);
    TrieChoice::Built(state.alloc(
        TrieNode::Split {
            key: SplitKey::FirstByte(Box::new(FirstByteSplit {
                lut,
                buckets: buckets.into_boxed_slice(),
                non_ascii,
                branch_clauses,
            })),
            wildcard: wild_id,
        },
        trie_select::live_set(entries),
    ))
}

/// 256-entry frequency table tracking how many clauses require each byte value.
struct ByteCounts([u16; 256]);

impl ByteCounts {
    /// Increments counts for every raised bit in one 64-bit word of a 256-bit byte mask.
    fn add_word(&mut self, base_byte: usize, mut bits: u64) {
        while bits != 0 {
            let Ok(bit) = usize::try_from(bits.trailing_zeros()) else {
                break;
            };
            bits &= bits - 1;
            if let Some(cnt) = self.0.get_mut(base_byte | bit) {
                *cnt = cnt.saturating_add(1);
            }
        }
    }
}

/// Attempts to build a `HasByte` split on the highest-scoring shared required byte.
pub(in super::super) fn build_has_byte_split(
    state: &mut TrieBuildState,
    entries: &[Entry<'_>],
    ctx: BuildCtx<'_>,
    min_group: Count,
    min_rarity: RarityScore,
) -> TrieChoice {
    if ctx.depth.0 > MAX_HAS_BYTE_DEPTH || entries.len() < min_group.0 || ctx.used_bytes.len() >= 3
    {
        return TrieChoice::Unbuilt;
    }
    let mut excluded_mask = [0_u64; 4];
    excluded_mask[0] |= 1_u64;
    for &used in ctx.used_bytes {
        if let Some(word) = excluded_mask.get_mut(usize::from(used.0 >> WORD_SHIFT)) {
            *word |= 1_u64 << (used.0 & WORD_MASK);
        }
    }
    for byte in 1_u8..=u8::MAX {
        if classify::byte_rarity(CompilerByte(byte)) < min_rarity
            && let Some(word) = excluded_mask.get_mut(usize::from(byte >> WORD_SHIFT))
        {
            *word |= 1_u64 << (byte & WORD_MASK);
        }
    }
    let mut counts = ByteCounts([0_u16; 256]);
    for entry in entries {
        let required = entry_required_byte_mask(entry);
        counts.add_word(0, required[0] & !excluded_mask[0]);
        counts.add_word(64, required[1] & !excluded_mask[1]);
        counts.add_word(128, required[2] & !excluded_mask[2]);
        counts.add_word(192, required[3] & !excluded_mask[3]);
    }
    let mut best_byte = 0_u8;
    let mut best_score = (0_u16, 0_u8);
    for (idx, &cnt) in counts.0.iter().enumerate() {
        if usize::from(cnt) < min_group.0 {
            continue;
        }
        let Ok(byte) = u8::try_from(idx) else {
            continue;
        };
        let score = (cnt, classify::byte_rarity(CompilerByte(byte)).0);
        if score > best_score {
            best_score = score;
            best_byte = byte;
        }
    }
    if best_byte == 0 {
        return TrieChoice::Unbuilt;
    }
    let mut with_byte = Vec::with_capacity(entries.len());
    let mut wildcard = Vec::with_capacity(entries.len());
    let best_word_idx = usize::from(best_byte >> WORD_SHIFT);
    let best_bit_mask = 1_u64 << (best_byte & WORD_MASK);
    for &entry in entries {
        let mask = entry_required_byte_mask(&entry);
        if mask
            .get(best_word_idx)
            .is_some_and(|&word| (word & best_bit_mask) != 0)
        {
            with_byte.push(entry);
        } else {
            wildcard.push(entry);
        }
    }
    let mut next_bytes = ctx.used_bytes.to_vec();
    next_bytes.push(CompilerByte(best_byte));
    let next_ctx = BuildCtx {
        used_bytes: &next_bytes,
        ..ctx
    };
    let next = state.build_node(&with_byte, next_ctx);
    let wild_id = state.build_node(&wildcard, next_ctx);
    TrieChoice::Built(state.alloc(
        TrieNode::Split {
            key: SplitKey::HasByte {
                byte: best_byte,
                next,
            },
            wildcard: wild_id,
        },
        trie_select::live_set(entries),
    ))
}

/// Borrow the underlying `CompiledShape` containing any remaining non-empty `Parent` edges for `entry`.
fn entry_parent_source_shape<'a>(entry: &Entry<'a>) -> &'a CompiledShape {
    match active_shape_ir(entry) {
        ActiveShapeIr::Ir(shape_ir) => &shape_ir.vm_shape,
        ActiveShapeIr::Raw(shape) => shape,
    }
}

/// Counts discriminated and total entries eligible for a `steps`-hop parent ascent split.
fn score_parent_ascend_steps(
    entries: &[Entry<'_>],
    steps: u8,
    max_kind: Count,
    multi_valued_fields: &MultiValuedFields,
) -> (usize, usize) {
    let mut disc_count = 0_usize;
    let mut total_count = 0_usize;
    for entry in entries {
        let shape = entry_parent_source_shape(entry);
        if let ParentTarget::Found { target, .. } =
            trie_select::parent_chain_target(shape, steps, max_kind)
        {
            let has_disc =
                trie_select::shape_has_parent_discriminator(target, max_kind, multi_valued_fields)
                    == Flag::Raised;
            if steps >= 2 || has_disc {
                total_count += 1;
                if has_disc {
                    disc_count += 1;
                }
            }
        }
    }
    (disc_count, total_count)
}

/// Selects the highest-value 1- to 4-step parent ascent depth, returning `0` if none applies.
fn best_parent_ascend_steps(
    entries: &[Entry<'_>],
    max_kind: Count,
    multi_valued_fields: &MultiValuedFields,
) -> u8 {
    let mut best_steps = 0_u8;
    let mut best_score = (0_usize, 0_usize, 0_u8);
    for steps in [4_u8, 3_u8, 2_u8, 1_u8] {
        let (disc_count, total_count) =
            score_parent_ascend_steps(entries, steps, max_kind, multi_valued_fields);
        if total_count > 0 {
            let score = (disc_count, total_count, steps);
            if score > best_score {
                best_score = score;
                best_steps = steps;
            }
        }
    }
    best_steps
}

/// Restore an overflowed parent-ascent entry back to its root shape view.
fn reset_parent_overflow_entry(entry: Entry<'_>) -> Entry<'_> {
    let (node_idx, raw_shape) = match entry.ir {
        ClauseIr::Node(ir) => (
            0_u16,
            ir.nodes
                .first()
                .map_or(entry.raw_shape, |root_ir| &root_ir.vm_shape),
        ),
        ClauseIr::Passthrough { .. } => (u16::MAX, entry.raw_shape),
    };
    Entry {
        raw_shape,
        node_idx,
        atoms_rem: entry.root_atoms_rem,
        ..entry
    }
}

/// Attempts to build a 1- to 4-step `Parent` ascent split at root depth.
pub(in super::super) fn build_parent_ascend_split(
    state: &mut TrieBuildState,
    entries: &[Entry<'_>],
    ctx: BuildCtx<'_>,
) -> TrieChoice {
    if ctx.depth.0 != 0
        || (ctx.used_mask.0 & USED_PARENT_ASCEND) != 0
        || state.arena.len() >= MAX_TRIE_ARENA_NODES
        || usize::from(ctx.trail_len) >= MAX_VM_REGS
    {
        return TrieChoice::Unbuilt;
    }
    let best_steps = best_parent_ascend_steps(entries, ctx.max_kind, ctx.multi_valued_fields);
    if best_steps == 0 {
        return TrieChoice::Unbuilt;
    }
    let mut by_kind: Vec<Vec<Entry<'_>>> = vec![Vec::new(); ctx.max_kind.0];
    let mut wildcard = Vec::with_capacity(entries.len());
    for &entry in entries {
        let shape = entry_parent_source_shape(&entry);
        if let ParentTarget::Found { kinds, target } =
            trie_select::parent_chain_target(shape, best_steps, ctx.max_kind)
            && (best_steps >= 2
                || trie_select::shape_has_parent_discriminator(
                    target,
                    ctx.max_kind,
                    ctx.multi_valued_fields,
                ) == Flag::Raised)
        {
            let next = Entry {
                raw_shape: target,
                node_idx: u16::MAX,
                atoms_rem: 0,
                ..entry
            };
            push_entry_for_kinds(&mut by_kind, kinds, next);
        } else {
            wildcard.push(entry);
        }
    }
    let buckets: Vec<KindBucket<'_>> = by_kind
        .into_iter()
        .enumerate()
        .filter(|(_, sub)| !sub.is_empty())
        .filter_map(|(kind_idx, sub)| {
            u16::try_from(kind_idx).ok().map(|ku| KindBucket {
                key: KindCodeKey(ku),
                entries: sub,
            })
        })
        .collect();
    let par_ctx = BuildCtx {
        depth: TrieDepth(ctx.depth.0 + 1),
        trail_len: ctx.trail_len.saturating_add(1),
        used_mask: TrieMask(USED_PARENT | USED_PARENT_ASCEND),
        root_used_mask: TrieMask(ctx.used_mask.0 | USED_PARENT_ASCEND),
        used_fields: &[],
        root_used_fields: ctx.root_used_fields,
        used_bytes: &[],
        max_kind: ctx.max_kind,
        node_kinds: ctx.node_kinds,
        multi_valued_fields: ctx.multi_valued_fields,
        binding_target_source: ctx.binding_target_source,
        in_multi_field: ctx.in_multi_field,
        after_child_kind: ctx.after_child_kind,
        ascent: TrieAscent::AscendedParent,
    };
    let fb_mask = TrieMask(ctx.used_mask.0 | USED_PARENT_ASCEND);
    let fb_ctx = BuildCtx {
        used_mask: fb_mask,
        root_used_mask: fb_mask,
        ..ctx
    };
    let compiled = compile_kind_lut(state, buckets, par_ctx);
    wildcard.extend(
        compiled
            .overflow
            .into_iter()
            .map(reset_parent_overflow_entry),
    );
    let wild_id = state.build_node(&wildcard, fb_ctx);
    if matches!(compiled.lut, KindLut::Empty) {
        TrieChoice::Built(wild_id)
    } else {
        TrieChoice::Built(state.alloc(
            TrieNode::Parent {
                steps: best_steps,
                by_kind: compiled.lut,
                wildcard: wild_id,
            },
            trie_select::live_set(entries),
        ))
    }
}

/// Attempts to build a `ChildKind` split when at least 3 entries constrain a direct node child.
pub(in super::super) fn build_child_kind_split(
    state: &mut TrieBuildState,
    entries: &[Entry<'_>],
    ctx: BuildCtx<'_>,
) -> TrieChoice {
    if ctx.ascent == TrieAscent::AscendedParent
        || (ctx.used_mask.0 & USED_CHILD_KIND) != 0
        || entries.len() < 3
    {
        return TrieChoice::Unbuilt;
    }
    let eligible = entries
        .iter()
        .filter(|entry| {
            !matches!(
                extract_entry_child_kinds(entry, ctx.max_kind),
                ChildKindPick::Absent
            )
        })
        .count();
    if eligible < 3 {
        return TrieChoice::Unbuilt;
    }
    let mut by_kind: Vec<Vec<Entry<'_>>> = vec![Vec::new(); ctx.max_kind.0];
    let mut wildcard = Vec::with_capacity(entries.len());
    for &entry in entries {
        match extract_entry_child_kinds(&entry, ctx.max_kind) {
            ChildKindPick::Found { kinds, atom_bit } => {
                let next = if atom_bit == u8::MAX {
                    entry
                } else {
                    consume_atom(entry, usize::from(atom_bit))
                };
                push_entry_for_kinds(&mut by_kind, kinds, next);
            }
            ChildKindPick::Absent => wildcard.push(entry),
        }
    }
    let next_ctx = BuildCtx {
        used_mask: TrieMask(ctx.used_mask.0 | USED_CHILD_KIND),
        after_child_kind: Flag::Raised,
        ..ctx
    };
    let buckets: Vec<KindBucket<'_>> = by_kind
        .into_iter()
        .enumerate()
        .filter(|(_, sub)| !sub.is_empty())
        .filter_map(|(kind_idx, sub)| {
            u16::try_from(kind_idx).ok().map(|ku| KindBucket {
                key: KindCodeKey(ku),
                entries: sub,
            })
        })
        .collect();
    let compiled = compile_kind_lut(state, buckets, next_ctx);
    // Restore ClosedChildScan bit on any overflow entries so drain_remaining_dag_atom handles them.
    for entry in compiled.overflow {
        if let ActiveShapeIr::Ir(shape_ir) = active_shape_ir(&entry)
            && shape_ir.hints.child_kind_atom_idx != u8::MAX
        {
            let mut restored = entry;
            let bit = usize::from(shape_ir.hints.child_kind_atom_idx);
            restored.atoms_rem |= 1_u64 << bit;
            if restored.node_idx == 0 {
                restored.root_atoms_rem |= 1_u64 << bit;
            }
            wildcard.push(restored);
        } else {
            wildcard.push(entry);
        }
    }
    let wild_id = state.build_node(&wildcard, next_ctx);
    if matches!(compiled.lut, KindLut::Empty) {
        TrieChoice::Built(wild_id)
    } else {
        TrieChoice::Built(state.alloc(
            TrieNode::ChildKind {
                by_kind: compiled.lut,
                wildcard: wild_id,
            },
            trie_select::live_set(entries),
        ))
    }
}
