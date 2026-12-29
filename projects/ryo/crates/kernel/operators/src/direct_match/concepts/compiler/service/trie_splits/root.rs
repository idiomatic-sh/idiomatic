//! Root-level `DispatchTrie` split builders (`Tag`, `ParentKind`, and `ResetToRoot`).

use super::super::super::constants::{
    USED_FIRST_BYTE, USED_NOT_IN_STATIC_NAME, USED_NOT_IN_STRING_DECODED, USED_NOT_IN_TEXT,
    USED_OP, USED_PARENT, USED_TAG, USED_TEXT,
};
use super::super::super::types::{
    BuildCtx, Entry, FieldPick, KindBucket, KindCodeKey, ParentKinds, TrieAscent, TrieBuildState,
    TrieChoice, TrieDepth, TrieMask,
};
use super::super::dag_ir::{ClauseIr, DagAtom};
use super::super::trie_select;
use super::drain::{ActiveShapeIr, AtomBitLookup, active_shape_ir, consume_atom, find_atom_bit};
use super::{compile_kind_lut, push_entry_for_kinds};
use crate::direct_match::concepts::vm_ir::trie::{KindLut, SplitKey, TrieNode};
use rustc_hash::FxHashMap;
use ryo_language::{Flag, KindBits};

/// Extracted single-tag constraint for `build_tag_split`.
enum TagPick {
    /// Entry has no single-tag constraint.
    Absent,
    /// Entry carries `DagAtom::Tag(tag)` at `bit`.
    Atom {
        /// Atom bit ordinal.
        bit: usize,
        /// Required tag kind code.
        tag: KindBits,
    },
    /// Passthrough / ascended-parent filter match.
    Raw(KindBits),
}

/// Inspect `entry` for a single exact tag constraint.
fn extract_entry_tag(entry: &Entry<'_>) -> TagPick {
    match active_shape_ir(entry) {
        ActiveShapeIr::Ir(shape_ir) => {
            let AtomBitLookup::Bit(bit) = find_atom_bit(shape_ir, entry.atoms_rem, |atom| {
                if matches!(atom, DagAtom::Tag(_)) {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            }) else {
                return TagPick::Absent;
            };
            match shape_ir.atoms.get(bit) {
                Some(DagAtom::Tag(tag)) => TagPick::Atom { bit, tag: *tag },
                _ => TagPick::Absent,
            }
        }
        ActiveShapeIr::Raw(shape) => match shape.tags.as_ref() {
            [only_tag] => TagPick::Raw(*only_tag),
            _ => TagPick::Absent,
        },
    }
}

/// Attempts to build a tag lookup split when any entry requires a single exact tag.
pub(in super::super) fn build_tag_split(
    state: &mut TrieBuildState,
    entries: &[Entry<'_>],
    ctx: BuildCtx<'_>,
) -> TrieChoice {
    if (ctx.used_mask.0 & USED_TAG) != 0
        || !entries
            .iter()
            .any(|entry| !matches!(extract_entry_tag(entry), TagPick::Absent))
    {
        return TrieChoice::Unbuilt;
    }
    let mut by_tag: FxHashMap<KindCodeKey, Vec<Entry<'_>>> = FxHashMap::default();
    let mut wildcard = Vec::with_capacity(entries.len());
    for &entry in entries {
        match extract_entry_tag(&entry) {
            TagPick::Atom { bit, tag } => {
                by_tag
                    .entry(KindCodeKey(u16::from(tag)))
                    .or_default()
                    .push(consume_atom(entry, bit));
            }
            TagPick::Raw(tag) => {
                by_tag
                    .entry(KindCodeKey(u16::from(tag)))
                    .or_default()
                    .push(entry);
            }
            TagPick::Absent => wildcard.push(entry),
        }
    }
    let mut buckets: Vec<KindBucket<'_>> = by_tag
        .into_iter()
        .map(|(key, sub_entries)| KindBucket {
            key,
            entries: sub_entries,
        })
        .collect();
    buckets.sort_unstable_by_key(|bucket| bucket.key);
    let next_mask = TrieMask(ctx.used_mask.0 | USED_TAG);
    let next_ctx = BuildCtx {
        used_mask: next_mask,
        root_used_mask: if ctx.depth.0 == 0 {
            next_mask
        } else {
            ctx.root_used_mask
        },
        ..ctx
    };
    let compiled = compile_kind_lut(state, buckets, next_ctx);
    wildcard.extend(compiled.overflow);
    let wild_id = state.build_node(&wildcard, next_ctx);
    let node_id = if matches!(compiled.lut, KindLut::Empty) {
        wild_id
    } else {
        state.alloc(
            TrieNode::Split {
                key: SplitKey::Tag(compiled.lut),
                wildcard: wild_id,
            },
            trie_select::live_set(entries),
        )
    };
    TrieChoice::Built(node_id)
}

/// Extracted immediate-parent kind constraint for `build_parent_kind_split`.
enum ParentKindPick<'a> {
    /// Entry has no narrow immediate-parent kind constraint.
    Absent,
    /// Entry carries `DagAtom::ParentKindOnly(kinds)` at `bit`.
    Atom {
        /// Atom bit ordinal.
        bit: usize,
        /// Allowed immediate-parent syntax kinds.
        kinds: &'a [KindBits],
    },
    /// Non-empty parent edge filter hint (does not consume an atom).
    Hint(&'a [KindBits]),
}

/// Inspect `entry` for a narrow immediate-parent kind constraint.
fn extract_entry_parent_kinds<'a>(
    entry: &Entry<'a>,
    max_kind: ryo_language::Count,
) -> ParentKindPick<'a> {
    match active_shape_ir(entry) {
        ActiveShapeIr::Ir(shape_ir) => {
            if let AtomBitLookup::Bit(bit) = find_atom_bit(shape_ir, entry.atoms_rem, |atom| {
                if matches!(atom, DagAtom::ParentKindOnly(_)) {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            }) && let Some(DagAtom::ParentKindOnly(kinds)) = shape_ir.atoms.get(bit)
            {
                return ParentKindPick::Atom {
                    bit,
                    kinds: kinds.as_ref(),
                };
            }
            if shape_ir.hints.parent_hint_kinds.is_empty() {
                ParentKindPick::Absent
            } else {
                ParentKindPick::Hint(shape_ir.hints.parent_hint_kinds.as_ref())
            }
        }
        ActiveShapeIr::Raw(shape) => match trie_select::direct_parent_kinds(shape, max_kind) {
            ParentKinds::Edge { kinds, .. } => ParentKindPick::Hint(kinds),
            ParentKinds::Absent => ParentKindPick::Absent,
        },
    }
}

/// Attempts to build a direct parent-kind lookup split at root depth.
pub(in super::super) fn build_parent_kind_split(
    state: &mut TrieBuildState,
    entries: &[Entry<'_>],
    ctx: BuildCtx<'_>,
) -> TrieChoice {
    if ctx.depth.0 != 0
        || (ctx.used_mask.0 & USED_PARENT) != 0
        || !entries.iter().any(|entry| {
            !matches!(
                extract_entry_parent_kinds(entry, ctx.max_kind),
                ParentKindPick::Absent
            )
        })
    {
        return TrieChoice::Unbuilt;
    }
    let mut by_par: Vec<Vec<Entry<'_>>> = vec![Vec::new(); ctx.max_kind.0];
    let mut wildcard = Vec::with_capacity(entries.len());
    for &entry in entries {
        match extract_entry_parent_kinds(&entry, ctx.max_kind) {
            ParentKindPick::Atom { bit, kinds } => {
                push_entry_for_kinds(&mut by_par, kinds, consume_atom(entry, bit));
            }
            ParentKindPick::Hint(kinds) => {
                push_entry_for_kinds(&mut by_par, kinds, entry);
            }
            ParentKindPick::Absent => wildcard.push(entry),
        }
    }
    let next_mask = TrieMask(ctx.used_mask.0 | USED_PARENT);
    let next_ctx = BuildCtx {
        used_mask: next_mask,
        root_used_mask: next_mask,
        ..ctx
    };
    let buckets: Vec<KindBucket<'_>> = by_par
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
    // Overflow entries did not match the LUT; restore their ParentKindOnly bit if needed so drain handles them.
    for entry in compiled.overflow {
        if let ClauseIr::Node(ir) = entry.ir
            && let Some(root_ir) = ir.nodes.first()
        {
            let mut restored = entry;
            for (bit, atom) in root_ir.atoms.iter().enumerate() {
                if matches!(atom, DagAtom::ParentKindOnly(_)) && bit < 64 {
                    restored.atoms_rem |= 1_u64 << bit;
                    restored.root_atoms_rem |= 1_u64 << bit;
                }
            }
            wildcard.push(restored);
        } else {
            wildcard.push(entry);
        }
    }
    let wild_id = state.build_node(&wildcard, next_ctx);
    let node_id = if matches!(compiled.lut, KindLut::Empty) {
        wild_id
    } else {
        state.alloc(
            TrieNode::Split {
                key: SplitKey::ParentKind(compiled.lut),
                wildcard: wild_id,
            },
            trie_select::live_set(entries),
        )
    };
    TrieChoice::Built(node_id)
}

/// Attempts to reset traversal back to the root node to perform additional root splits or drain root atoms.
pub(in super::super) fn build_reset_to_root(
    state: &mut TrieBuildState,
    entries: &[Entry<'_>],
    ctx: BuildCtx<'_>,
) -> TrieChoice {
    if ctx.depth.0 == 0 || ctx.in_multi_field == Flag::Raised {
        return TrieChoice::Unbuilt;
    }
    let any_root_atoms = entries.iter().any(|entry| entry.root_atoms_rem != 0);
    if !any_root_atoms && ctx.root_used_fields.len() >= 3 {
        return TrieChoice::Unbuilt;
    }
    let reset_entries: Vec<Entry<'_>> = entries
        .iter()
        .map(|&entry| {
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
        })
        .collect();
    let reset_mask = TrieMask(
        ctx.root_used_mask.0
            | USED_TAG
            | USED_TEXT
            | USED_OP
            | USED_PARENT
            | USED_FIRST_BYTE
            | USED_NOT_IN_TEXT
            | USED_NOT_IN_STATIC_NAME
            | USED_NOT_IN_STRING_DECODED,
    );
    let has_field = ctx.root_used_fields.len() < 3
        && matches!(
            super::field::pick_best_field_for_entries(
                &reset_entries,
                ctx.root_used_fields,
                ctx.max_kind,
                ctx.node_kinds,
                TrieAscent::AtOrBelowRoot,
                ctx.multi_valued_fields,
            ),
            FieldPick::Field(_)
        );
    let has_root_split = trie_select::has_remaining_root_split(
        &reset_entries,
        reset_mask,
        ctx.max_kind,
        ctx.multi_valued_fields,
    ) == Flag::Raised;
    if !any_root_atoms && !has_field && !has_root_split {
        return TrieChoice::Unbuilt;
    }
    let next_ctx = BuildCtx {
        depth: TrieDepth(0),
        trail_len: ctx.trail_len,
        used_mask: reset_mask,
        root_used_mask: reset_mask,
        used_fields: ctx.root_used_fields,
        root_used_fields: ctx.root_used_fields,
        used_bytes: ctx.used_bytes,
        max_kind: ctx.max_kind,
        node_kinds: ctx.node_kinds,
        multi_valued_fields: ctx.multi_valued_fields,
        binding_target_source: ctx.binding_target_source,
        in_multi_field: Flag::Lowered,
        after_child_kind: ctx.after_child_kind,
        ascent: TrieAscent::AtOrBelowRoot,
    };
    let next = state.build_node(&reset_entries, next_ctx);
    TrieChoice::Built(state.alloc(
        TrieNode::ResetToRoot { next },
        trie_select::live_set(entries),
    ))
}
