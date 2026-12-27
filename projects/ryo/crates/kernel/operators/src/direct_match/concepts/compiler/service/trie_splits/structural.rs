//! Structural and byte-level `DispatchTrie` split builders (`FirstByte`, `HasByte`, `Parent`, `ChildKind`).

use super::super::super::constants::{
    ASCII_LIMIT, MAX_FIELD_DEPTH, USED_CHILD_KIND, USED_FIRST_BYTE, USED_PARENT,
    USED_PARENT_ASCEND, WORD_MASK, WORD_SHIFT,
};
use super::super::super::types::{
    ActiveFieldEdge, BuildCtx, ClauseIdSet, CompilerByte, EdgeRef, Entry, KindBucket, KindCodeKey,
    ParentTarget, RarityScore, TrieAscent, TrieBuildState, TrieChoice, TrieDepth, TrieMask,
};
use super::super::{classify, gates, trie_select};
use super::{compile_kind_lut, push_entry_for_kinds};
use crate::direct_match::concepts::vm_ir::schema::{CompiledNeedle, RequiredNeedle, TrieId};
use crate::direct_match::concepts::vm_ir::trie::{FirstByteSplit, KindLut, SplitKey, TrieNode};
use crate::direct_match::schema::internal::CompiledShape;
use rustc_hash::FxHashMap;
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::{EdgePath, MatchElement, Navigation};
use ryo_relations::description::types::MultiValuedFields;

/// Builds a 256-bit presence bitmask of all bytes occurring in `bytes`.
fn bytes_presence_mask(bytes: &[u8]) -> [u64; 4] {
    let mut mask = [0_u64; 4];
    for &byte in bytes {
        if let Some(word) = mask.get_mut(usize::from(byte >> WORD_SHIFT)) {
            *word |= 1_u64 << (byte & WORD_MASK);
        }
    }
    mask
}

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
        let alt_mask = bytes_presence_mask(bytes);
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

/// Computes the 256-bit mask of all bytes required by at least one needle disjunction on `shape`.
fn shape_required_byte_mask(shape: &CompiledShape) -> [u64; 4] {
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

/// Reports whether every needle alternative of some required needle on `shape` contains `byte`.
fn shape_requires_byte(shape: &CompiledShape, byte: CompilerByte) -> Flag {
    let mask = shape_required_byte_mask(shape);
    let word_idx = usize::from(byte.0 >> WORD_SHIFT);
    let bit_mask = 1_u64 << (byte.0 & WORD_MASK);
    if mask
        .get(word_idx)
        .is_some_and(|&word| (word & bit_mask) != 0)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Finds the narrowest direct positive `Child` edge on `shape`, if any.
fn best_child_edge(shape: &CompiledShape, max_kind: Count) -> EdgeRef<'_> {
    match shape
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
        Some(ed) => EdgeRef::Found(ed),
        None => EdgeRef::Absent,
    }
}

/// Pushes `entry` into `by_byte` for every set bit in one 64-bit word of a first-byte mask.
fn push_entry_first_byte_word<'a>(
    by_byte: &mut [Vec<Entry<'a>>],
    base_byte: usize,
    mut bits: u64,
    entry: Entry<'a>,
) {
    while bits != 0 {
        let Ok(bit) = usize::try_from(bits.trailing_zeros()) else {
            break;
        };
        bits &= bits - 1;
        if let Some(bucket) = by_byte.get_mut(base_byte | bit) {
            bucket.push(entry);
        }
    }
}

/// Collects deduplicated clause IDs from `sub` (already sorted by `entry.cid.0`) into a `ClauseIdSet`.
fn build_unique_sorted_cids(sub: &[Entry<'_>]) -> ClauseIdSet {
    let mut key = Vec::with_capacity(sub.len());
    for entry in sub {
        if key.last() != Some(&entry.cid.0) {
            key.push(entry.cid.0);
        }
    }
    ClauseIdSet(key)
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
    let mut restricted: Vec<(usize, Entry<'_>, gates::FirstByteInfo)> = Vec::new();
    let mut wildcard = Vec::new();
    for (idx, &entry) in entries.iter().enumerate() {
        let info = gates::shape_first_byte_info(entry.shape);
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
    let mut by_byte: Vec<Vec<Entry<'_>>> = vec![Vec::new(); usize::from(ASCII_LIMIT)];
    let mut non_ascii_entries: Vec<Entry<'_>> = Vec::new();
    for &(_, entry, info) in &restricted {
        push_entry_first_byte_word(&mut by_byte, 0, info.mask.0[0], entry);
        push_entry_first_byte_word(&mut by_byte, 64, info.mask.0[1], entry);
        if info.allows_non_ascii_or_empty == Flag::Raised {
            non_ascii_entries.push(entry);
        }
    }
    let mut lut = [u8::MAX; 128];
    let mut key_to_slot: FxHashMap<ClauseIdSet, u8> = FxHashMap::default();
    let mut bucket_entries: Vec<Vec<Entry<'_>>> = Vec::new();
    for (byte, sub) in by_byte.into_iter().enumerate() {
        if sub.is_empty() {
            continue;
        }
        let id_set = build_unique_sorted_cids(&sub);
        if let Some(&slot) = key_to_slot.get(&id_set) {
            if let Some(cell) = lut.get_mut(byte) {
                *cell = slot;
            }
        } else if let Ok(slot) = u8::try_from(bucket_entries.len())
            && slot < u8::MAX
        {
            key_to_slot.extend([(id_set, slot)]);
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
    let buckets: Vec<TrieId> = bucket_entries
        .into_iter()
        .map(|sub| state.build_node(&sub, next_ctx))
        .collect();
    let non_ascii = state.build_node(&non_ascii_entries, next_ctx);
    let wild_id = state.build_node(&wildcard, next_ctx);
    TrieChoice::Built(state.alloc(
        TrieNode::Split {
            key: SplitKey::FirstByte(Box::new(FirstByteSplit {
                lut,
                buckets: buckets.into_boxed_slice(),
                non_ascii,
            })),
            wildcard: wild_id,
        },
        trie_select::live_set(entries),
    ))
}

/// Increments `counts` for every set bit in one 64-bit word of a 256-bit byte mask.
fn increment_word_counts(counts: &mut [u16; 256], base_byte: usize, mut bits: u64) {
    while bits != 0 {
        let Ok(bit) = usize::try_from(bits.trailing_zeros()) else {
            break;
        };
        bits &= bits - 1;
        if let Some(cnt) = counts.get_mut(base_byte | bit) {
            *cnt = cnt.saturating_add(1);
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
    if ctx.depth.0 > MAX_FIELD_DEPTH || entries.len() < min_group.0 || ctx.used_bytes.len() >= 3 {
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
    let mut counts = [0_u16; 256];
    for entry in entries {
        let required = shape_required_byte_mask(entry.shape);
        increment_word_counts(&mut counts, 0, required[0] & !excluded_mask[0]);
        increment_word_counts(&mut counts, 64, required[1] & !excluded_mask[1]);
        increment_word_counts(&mut counts, 128, required[2] & !excluded_mask[2]);
        increment_word_counts(&mut counts, 192, required[3] & !excluded_mask[3]);
    }
    let mut best_byte = 0_u8;
    let mut best_score = (0_u16, 0_u8);
    for (idx, &cnt) in counts.iter().enumerate() {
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
    let mut with_byte = Vec::new();
    let mut wildcard = Vec::new();
    for &entry in entries {
        if shape_requires_byte(entry.shape, CompilerByte(best_byte)) == Flag::Raised {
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
        if let ParentTarget::Found { target, .. } =
            trie_select::parent_chain_target(entry.shape, steps, max_kind)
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

/// Attempts to build a 1- to 4-step `Parent` ascent split at root depth.
pub(in super::super) fn build_parent_ascend_split(
    state: &mut TrieBuildState,
    entries: &[Entry<'_>],
    ctx: BuildCtx<'_>,
) -> TrieChoice {
    if ctx.depth.0 != 0 || (ctx.used_mask.0 & USED_PARENT_ASCEND) != 0 {
        return TrieChoice::Unbuilt;
    }
    let best_steps = best_parent_ascend_steps(entries, ctx.max_kind, ctx.multi_valued_fields);
    if best_steps == 0 {
        return TrieChoice::Unbuilt;
    }
    let mut by_kind: Vec<Vec<Entry<'_>>> = vec![Vec::new(); ctx.max_kind.0];
    let mut wildcard = Vec::new();
    for &entry in entries {
        if let ParentTarget::Found { kinds, target } =
            trie_select::parent_chain_target(entry.shape, best_steps, ctx.max_kind)
            && (best_steps >= 2
                || trie_select::shape_has_parent_discriminator(
                    target,
                    ctx.max_kind,
                    ctx.multi_valued_fields,
                ) == Flag::Raised)
        {
            let next = Entry {
                shape: target,
                active_field: ActiveFieldEdge::None,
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
        used_mask: TrieMask(USED_PARENT | USED_PARENT_ASCEND),
        root_used_mask: TrieMask(ctx.used_mask.0 | USED_PARENT_ASCEND),
        used_fields: &[],
        root_used_fields: ctx.root_used_fields,
        used_bytes: &[],
        max_kind: ctx.max_kind,
        node_kinds: ctx.node_kinds,
        multi_valued_fields: ctx.multi_valued_fields,
        in_multi_field: ctx.in_multi_field,
        ascent: TrieAscent::AscendedParent,
    };
    let fb_mask = TrieMask(ctx.used_mask.0 | USED_PARENT_ASCEND);
    let fb_ctx = BuildCtx {
        used_mask: fb_mask,
        root_used_mask: fb_mask,
        ..ctx
    };
    let mut overflow = Vec::new();
    let by_kind_lut = compile_kind_lut(state, buckets, par_ctx, &mut overflow);
    for entry in overflow {
        wildcard.push(Entry {
            shape: entry.root,
            active_field: ActiveFieldEdge::None,
            ..entry
        });
    }
    let wild_id = state.build_node(&wildcard, fb_ctx);
    if matches!(by_kind_lut, KindLut::Empty) {
        TrieChoice::Built(wild_id)
    } else {
        TrieChoice::Built(state.alloc(
            TrieNode::Parent {
                steps: best_steps,
                by_kind: by_kind_lut,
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
            matches!(
                best_child_edge(entry.shape, ctx.max_kind),
                EdgeRef::Found(_)
            )
        })
        .count();
    if eligible < 3 {
        return TrieChoice::Unbuilt;
    }
    let mut by_kind: Vec<Vec<Entry<'_>>> = vec![Vec::new(); ctx.max_kind.0];
    let mut wildcard = Vec::new();
    for &entry in entries {
        if let EdgeRef::Found(ed) = best_child_edge(entry.shape, ctx.max_kind) {
            push_entry_for_kinds(&mut by_kind, &ed.target.kinds, entry);
        } else {
            wildcard.push(entry);
        }
    }
    let next_ctx = BuildCtx {
        used_mask: TrieMask(ctx.used_mask.0 | USED_CHILD_KIND),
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
    let by_kind_lut = compile_kind_lut(state, buckets, next_ctx, &mut wildcard);
    let wild_id = state.build_node(&wildcard, next_ctx);
    if matches!(by_kind_lut, KindLut::Empty) {
        TrieChoice::Built(wild_id)
    } else {
        TrieChoice::Built(state.alloc(
            TrieNode::ChildKind {
                by_kind: by_kind_lut,
                wildcard: wild_id,
            },
            trie_select::live_set(entries),
        ))
    }
}
