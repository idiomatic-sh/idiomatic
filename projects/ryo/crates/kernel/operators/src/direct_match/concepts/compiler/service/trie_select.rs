//! Trie feature extractors for text, facts, parent chains, and node-only kind checks.

use super::super::types::RawClauseIds;
use super::super::types::TrieBuildState;
use super::ir_builders;
use super::{classify, gates, trie_splits_drain};
use crate::direct_match::concepts::compiler_dag_ir::constants::MAX_IR_NODES;
use crate::direct_match::concepts::compiler_shape::constants::{WORD_MASK, WORD_SHIFT};
use crate::direct_match::concepts::compiler_shape::types::WordSlice;
use crate::direct_match::concepts::compiler_trie::constants::{
    MAX_EXACT_OP_WORDS, MAX_EXACT_TEXT_WORDS, NO_FIELD_BIND, USED_HAS_SHADOWED, USED_PARENT_ASCEND,
    USED_QUALIFIED_NAME, WILDCARD_KIND_THRESHOLD,
};
use crate::direct_match::concepts::compiler_trie::schema::{
    Entry, EntryShapeView, FieldBindNode, LeafBindingRecord, LeafEntryBinding,
};
use crate::direct_match::concepts::compiler_trie::types::{
    AtomBitLookup, AtomQuery, FieldBindIdx, ParentKinds, ParentSteps, ParentTarget, SplitKind,
    TextSet, TrieMask,
};
use crate::direct_match::concepts::program_ir::schema::CompiledShape;
use crate::direct_match::concepts::vm_ir::schema::{
    CLAUSE_FAST_GATE_EMPTY, CompiledFactConst, OpSpellingFilter, TRIE_EMPTY, TrieId,
};
use crate::direct_match::concepts::vm_trie::schema::{ClauseSet, TrieNode};
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, SemanticEdge};
use ryo_language::{Count, Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{Comparison, EdgePath, MatchElement, Navigation, Seal};
use ryo_relations::description::types::{FieldMultiplicity, MultiValuedFields};
use std::slice;

/// Collects the deduplicated `ClauseSet` of all entries reachable at this trie node.
pub(super) fn live_set(entries: &[Entry<'_>]) -> ClauseSet {
    let Some(first) = entries.first() else {
        return ir_builders::empty_clause_set();
    };
    let word0 = first.cid.0 >> 6_u32;
    let mut mask0 = 1_u64 << (first.cid.0 & 63_u16);
    let mut single_word = true;
    for entry in entries.iter().skip(1) {
        if (entry.cid.0 >> 6_u32) == word0 {
            mask0 |= 1_u64 << (entry.cid.0 & 63_u16);
        } else {
            single_word = false;
            break;
        }
    }
    if single_word {
        return ClauseSet {
            word0,
            mask0,
            extra: Box::new([]),
        };
    }
    ir_builders::build_clause_set(RawClauseIds(
        entries.iter().map(|entry| entry.cid.0).collect::<Vec<_>>(),
    ))
}

/// Extracts the smallest exact source-text set (`<= 64` words) on `shape`, if any.
pub(super) fn exact_source_set(shape: &CompiledShape) -> TextSet<'_> {
    let mut best = TextSet::Absent;
    let mut best_len = usize::MAX;
    for set in &shape.source_one_of {
        if !set.is_empty() && set.len() <= MAX_EXACT_TEXT_WORDS && set.len() < best_len {
            best_len = set.len();
            best = TextSet::Set(WordSlice(set.as_ref()));
        }
    }
    best
}

/// Returns [`Flag::Raised`] if `byte_set` has `1..=64` non-empty byte strings.
fn is_non_empty_byte_set(byte_set: WordSlice<'_>) -> Flag {
    if byte_set.0.is_empty() || byte_set.0.len() > MAX_EXACT_TEXT_WORDS {
        return Flag::Lowered;
    }
    for bytes in byte_set.0 {
        if bytes.is_empty() {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Extracts the smallest exact byte-equality/set fact constraint for `prop` on `shape`.
fn exact_fact_bytes_set(shape: &CompiledShape, prop: SyntaxProperty) -> TextSet<'_> {
    let mut best = TextSet::Absent;
    let mut best_len = usize::MAX;
    for ft in &shape.fact_tests {
        if ft.property != prop {
            continue;
        }
        let candidate = match (ft.operator, &ft.expected) {
            (Comparison::Equal, CompiledFactConst::Bytes(bytes)) if !bytes.is_empty() => {
                TextSet::Set(WordSlice(slice::from_ref(bytes)))
            }
            (Comparison::In, CompiledFactConst::ByteSet(byte_set))
                if is_non_empty_byte_set(WordSlice(byte_set.as_ref())) == Flag::Raised =>
            {
                TextSet::Set(WordSlice(byte_set.as_ref()))
            }
            _ => TextSet::Absent,
        };
        if let TextSet::Set(words) = candidate
            && words.0.len() < best_len
        {
            best_len = words.0.len();
            best = TextSet::Set(words);
        }
    }
    best
}

/// Extracts the smallest exact `StaticName` fact set on `shape`.
pub(super) fn exact_static_name_set(shape: &CompiledShape) -> TextSet<'_> {
    exact_fact_bytes_set(shape, SyntaxProperty::StaticName)
}

/// Extracts the smallest exact `QualifiedName` fact set on `shape`.
pub(super) fn exact_qualified_name_set(shape: &CompiledShape) -> TextSet<'_> {
    exact_fact_bytes_set(shape, SyntaxProperty::QualifiedName)
}

/// Extracts the smallest exact `BindingState` fact set on `shape`.
pub(super) fn exact_binding_state_set(shape: &CompiledShape) -> TextSet<'_> {
    exact_fact_bytes_set(shape, SyntaxProperty::BindingState)
}

/// Extracts the smallest exact `BindingAccess` fact set on `shape`.
pub(super) fn exact_binding_access_set(shape: &CompiledShape) -> TextSet<'_> {
    exact_fact_bytes_set(shape, SyntaxProperty::BindingAccess)
}

/// Extracts the smallest exact `BindingKind` fact set on `shape`.
pub(super) fn exact_binding_kind_set(shape: &CompiledShape) -> TextSet<'_> {
    exact_fact_bytes_set(shape, SyntaxProperty::BindingKind)
}

/// Extracts the smallest exact `BindingTarget` fact set on `shape`.
pub(super) fn exact_binding_target_set(shape: &CompiledShape) -> TextSet<'_> {
    exact_fact_bytes_set(shape, SyntaxProperty::BindingTarget)
}

/// Reports whether `shape` requires a positive semantic edge of kind `edge`.
pub(super) fn has_positive_semantic_edge(shape: &CompiledShape, edge: SemanticEdge) -> Flag {
    let wanted = match edge {
        SemanticEdge::Declaration => Navigation::Declaration,
        SemanticEdge::Shadowed => Navigation::Shadowed,
    };
    for ed in &shape.edges {
        if classify::pos_seal(ed.seal) == Flag::Raised && ed.navigation == wanted {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Reports whether `shape` exposes an eligible 1- to 4-step parent ascent split.
fn shape_has_parent_ascend(
    shape: &CompiledShape,
    max_kind: Count,
    multi_valued_fields: &MultiValuedFields,
) -> Flag {
    if matches!(
        parent_chain_target(shape, ParentSteps(4), max_kind),
        ParentTarget::Found { .. }
    ) || matches!(
        parent_chain_target(shape, ParentSteps(3), max_kind),
        ParentTarget::Found { .. }
    ) || matches!(
        parent_chain_target(shape, ParentSteps(2), max_kind),
        ParentTarget::Found { .. }
    ) {
        return Flag::Raised;
    }
    if let ParentTarget::Found { target, .. } = parent_chain_target(shape, ParentSteps(1), max_kind)
        && shape_has_parent_discriminator(target, max_kind, multi_valued_fields) == Flag::Raised
    {
        return Flag::Raised;
    }
    Flag::Lowered
}

/// Reports whether any entry exposes an eligible 1- to 4-step parent ascent split.
pub(super) fn has_parent_ascend_candidate(
    entries: &[Entry<'_>],
    max_kind: Count,
    multi_valued_fields: &MultiValuedFields,
) -> Flag {
    for entry in entries {
        let shape = match entry.view {
            EntryShapeView::Node {
                shape: shape_ir, ..
            } => &shape_ir.vm_shape,
            EntryShapeView::AscendedParent(raw) => raw,
        };
        if shape_has_parent_ascend(shape, max_kind, multi_valued_fields) == Flag::Raised {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Reports whether any entry requires a positive `SemanticEdge::Shadowed`.
fn any_entry_has_shadowed(entries: &[Entry<'_>]) -> Flag {
    for entry in entries {
        let has_edge = match entry.view {
            EntryShapeView::Node {
                shape: shape_ir, ..
            } => shape_ir.hints.has_shadowed,
            EntryShapeView::AscendedParent(raw) => {
                has_positive_semantic_edge(raw, SemanticEdge::Shadowed)
            }
        };
        if has_edge == Flag::Raised {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Reports whether any entry exposes an unconsumed `QualifiedName` exact split.
fn any_entry_has_qualified_name(entries: &[Entry<'_>]) -> Flag {
    for entry in entries {
        let has_qname = match entry.view {
            EntryShapeView::Node {
                shape: shape_ir, ..
            } => matches!(
                trie_splits_drain::find_atom_bit(
                    shape_ir,
                    entry.atoms_rem,
                    AtomQuery::ExactSplit(SplitKind::QualifiedName),
                ),
                AtomBitLookup::Bit(_)
            ),
            EntryShapeView::AscendedParent(raw) => {
                matches!(exact_qualified_name_set(raw), TextSet::Set(_))
            }
        };
        if has_qname {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Reports whether resetting back to root unlocks an unused semantic-edge, qualified-name, or parent-ascent split.
pub(super) fn has_remaining_root_split(
    entries: &[Entry<'_>],
    used: TrieMask,
    max_kind: Count,
    multi_valued_fields: &MultiValuedFields,
) -> Flag {
    let mask = used.0;
    if (mask & USED_HAS_SHADOWED.0) == 0 && any_entry_has_shadowed(entries) == Flag::Raised {
        return Flag::Raised;
    }
    if (mask & USED_QUALIFIED_NAME.0) == 0 && any_entry_has_qualified_name(entries) == Flag::Raised
    {
        return Flag::Raised;
    }
    if (mask & USED_PARENT_ASCEND.0) == 0
        && has_parent_ascend_candidate(entries, max_kind, multi_valued_fields) == Flag::Raised
    {
        return Flag::Raised;
    }
    Flag::Lowered
}

/// Reports whether `shape` checks `prop == 0`.
pub(super) fn has_fact_zero(shape: &CompiledShape, prop: SyntaxProperty) -> Flag {
    for ft in &shape.fact_tests {
        if ft.property == prop
            && ft.operator == Comparison::Equal
            && matches!(ft.expected, CompiledFactConst::Number(0))
        {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Extracts an exact operator-spelling set (`<= 8` spellings) from `shape`, if present.
pub(super) fn exact_op_set(shape: &CompiledShape) -> TextSet<'_> {
    match &shape.op_spellings {
        OpSpellingFilter::OneOf(set) if !set.is_empty() && set.len() <= MAX_EXACT_OP_WORDS => {
            TextSet::Set(WordSlice(set.as_ref()))
        }
        OpSpellingFilter::Any | OpSpellingFilter::OneOf(_) | OpSpellingFilter::Impossible => {
            TextSet::Absent
        }
    }
}

/// Reports whether `target.kinds` is a non-empty narrow subset of valid syntax kinds.
pub(super) fn is_narrow_kind_set(target: &CompiledShape, max_kind: Count) -> Flag {
    if target.kinds.is_empty() || target.kinds.len() >= WILDCARD_KIND_THRESHOLD {
        return Flag::Lowered;
    }
    for kind in &target.kinds {
        if usize::from(u16::from(*kind)) >= max_kind.0 {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Finds a direct positive `Parent` edge on `shape` with a narrow kind set.
pub(super) fn direct_parent_target(shape: &CompiledShape, max_kind: Count) -> ParentTarget<'_> {
    for edge in &shape.edges {
        if classify::pos_seal(edge.seal) == Flag::Raised
            && edge.navigation == Navigation::Parent
            && matches!(edge.through, EdgePath::Direct)
            && matches!(
                edge.target.element,
                MatchElement::Node | MatchElement::Element
            )
            && is_narrow_kind_set(&edge.target, max_kind) == Flag::Raised
        {
            return ParentTarget::Found {
                kinds: edge.target.kinds.as_ref(),
                target: &edge.target,
            };
        }
    }
    ParentTarget::Absent
}

/// Walks `steps` (1 to 4) direct positive `Parent` hops starting from `shape`.
pub(super) fn parent_chain_target(
    shape: &CompiledShape,
    steps: ParentSteps,
    max_kind: Count,
) -> ParentTarget<'_> {
    let first_hop = match steps.0 {
        1..=4 => direct_parent_target(shape, max_kind),
        _ => return ParentTarget::Absent,
    };
    let ParentTarget::Found {
        target: first_target,
        ..
    } = first_hop
    else {
        return ParentTarget::Absent;
    };
    if steps.0 == 1 {
        return first_hop;
    }
    let second_hop = direct_parent_target(first_target, max_kind);
    let ParentTarget::Found {
        target: second_target,
        ..
    } = second_hop
    else {
        return ParentTarget::Absent;
    };
    if steps.0 == 2 {
        return second_hop;
    }
    let third_hop = direct_parent_target(second_target, max_kind);
    let ParentTarget::Found {
        target: third_target,
        ..
    } = third_hop
    else {
        return ParentTarget::Absent;
    };
    if steps.0 == 3 {
        return third_hop;
    }
    direct_parent_target(third_target, max_kind)
}

/// Reports whether a parent target shape exposes a selective O(1) text, fact, op, tag, first-byte, or single-valued field discriminator.
pub(super) fn shape_has_parent_discriminator(
    shape: &CompiledShape,
    max_kind: Count,
    multi_valued_fields: &MultiValuedFields,
) -> Flag {
    if matches!(exact_source_set(shape), TextSet::Set(_))
        || matches!(exact_static_name_set(shape), TextSet::Set(_))
        || matches!(exact_qualified_name_set(shape), TextSet::Set(_))
        || matches!(exact_binding_target_set(shape), TextSet::Set(_))
        || matches!(exact_binding_state_set(shape), TextSet::Set(_))
        || matches!(exact_binding_access_set(shape), TextSet::Set(_))
        || matches!(exact_binding_kind_set(shape), TextSet::Set(_))
        || matches!(exact_op_set(shape), TextSet::Set(_))
        || shape.tags.len() == 1
        || gates::shape_first_byte(shape).0 != [u64::MAX; 2]
    {
        return Flag::Raised;
    }
    for edge in &shape.edges {
        if classify::pos_seal(edge.seal) == Flag::Raised
            && matches!(
                edge.navigation,
                Navigation::Field(field)
                    if multi_valued_fields[field] == FieldMultiplicity::Single
            )
            && matches!(edge.through, EdgePath::Direct)
            && matches!(
                edge.target.element,
                MatchElement::Node | MatchElement::Element
            )
            && (is_narrow_kind_set(&edge.target, max_kind) == Flag::Raised
                || matches!(exact_source_set(&edge.target), TextSet::Set(_))
                || matches!(exact_static_name_set(&edge.target), TextSet::Set(_))
                || matches!(exact_qualified_name_set(&edge.target), TextSet::Set(_))
                || matches!(exact_op_set(&edge.target), TextSet::Set(_)))
        {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Extracts the narrow allowed kind slice and full-proof eligibility of a direct positive `Parent` edge on `shape`.
pub(super) fn direct_parent_kinds(shape: &CompiledShape, max_kind: Count) -> ParentKinds<'_> {
    for (idx, edge) in shape.edges.iter().enumerate() {
        if classify::pos_seal(edge.seal) == Flag::Raised
            && edge.navigation == Navigation::Parent
            && matches!(edge.through, EdgePath::Direct)
            && matches!(
                edge.target.element,
                MatchElement::Node | MatchElement::Element
            )
            && is_narrow_kind_set(&edge.target, max_kind) == Flag::Raised
        {
            let fully_proven = if idx < MAX_IR_NODES
                && matches!(edge.seal, Seal::Exists | Seal::First | Seal::Last)
                && edge.target.has_captures == Flag::Lowered
                && classify::shape_has_no_local_tests(&edge.target) == Flag::Raised
                && edge.target.edges.is_empty()
            {
                Flag::Raised
            } else {
                Flag::Lowered
            };
            return ParentKinds::Edge {
                kinds: edge.target.kinds.as_ref(),
                fully_proven,
            };
        }
    }
    ParentKinds::Absent
}

/// Reports whether `target` can only match syntax nodes (never raw tokens).
#[inline]
pub(super) fn is_node_only_target(target: &CompiledShape, node_kinds: KindMask) -> Flag {
    if target.element == MatchElement::Node {
        return Flag::Raised;
    }
    if target.element != MatchElement::Element || target.kinds.is_empty() {
        return Flag::Lowered;
    }
    for &kind in &target.kinds {
        if node_kinds[kind] != Flag::Raised {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

impl TrieBuildState {
    /// Appends a trie node and its live clause set to the arena and returns its `TrieId`.
    pub(super) fn alloc(&mut self, node: TrieNode, live: ClauseSet) -> TrieId {
        let id = match u32::try_from(self.arena.len()) {
            Ok(val) if val != TRIE_EMPTY.0 => val,
            Ok(_) | Err(_) => {
                self.overflow = Flag::Raised;
                return TRIE_EMPTY;
            }
        };
        self.arena.push(node);
        self.node_live.push(live);
        TrieId(id)
    }

    /// Reserves an arena slot with a placeholder before building child subtrees.
    pub(super) fn alloc_placeholder(&mut self, live: ClauseSet) -> TrieId {
        self.alloc(TrieNode::ResetToRoot { next: TRIE_EMPTY }, live)
    }

    /// Overwrites a previously reserved arena slot with its finalized `TrieNode`.
    pub(super) fn set_node(&mut self, id: TrieId, node: TrieNode) {
        if let Ok(idx) = usize::try_from(id.0)
            && let Some(slot) = self.arena.get_mut(idx)
        {
            *slot = node;
        }
    }

    /// Returns the next available index in `self.field_bindings` (`NO_FIELD_BIND` on overflow).
    pub(super) fn next_field_bind_idx(&self) -> FieldBindIdx {
        match u32::try_from(self.field_bindings.len()) {
            Ok(val) if val != NO_FIELD_BIND.0 => FieldBindIdx(val),
            Ok(_) | Err(_) => NO_FIELD_BIND,
        }
    }

    /// Appends newly created `FieldBindNode` records to `self.field_bindings`.
    pub(super) fn append_field_binds(&mut self, binds: &[FieldBindNode]) {
        self.field_bindings.extend_from_slice(binds);
    }

    /// Records finalized field bindings for every entry reaching a leaf and allocates the leaf node.
    pub(super) fn record_leaf(&mut self, entries: &[Entry<'_>]) -> TrieId {
        if entries.is_empty() {
            return TRIE_EMPTY;
        }
        let mut ids = Vec::with_capacity(entries.len());
        let mut leaf_entries = Vec::with_capacity(entries.len());
        for &entry in entries {
            if entry.atoms_rem.0 != 0 || entry.root_atoms_rem.0 != 0 {
                self.unconsumed_atom_bug = Flag::Raised;
            }
            let idx = usize::from(entry.cid.0);
            ids.push(entry.cid.0);
            leaf_entries.push(LeafEntryBinding {
                cid: entry.cid,
                consumed_fields: entry.consumed_fields,
                field_bind_head: entry.field_bind_head,
            });
            let text_target = if entry.text_or_op == Flag::Raised {
                &mut self.fully_text_indexed
            } else {
                &mut self.non_text_path
            };
            if let Some(slot) = text_target.get_mut(idx) {
                *slot = Flag::Raised;
            }
        }
        ids.sort_unstable();
        ids.dedup();
        leaf_entries.sort_unstable_by_key(|item| item.cid);
        leaf_entries.dedup_by_key(|item| item.cid);
        let leaf_id = if let [cid] = ids.as_slice() {
            let word = *cid >> WORD_SHIFT;
            let bit = 1_u64 << (*cid & u16::from(WORD_MASK));
            let live = ClauseSet {
                word0: word,
                mask0: bit,
                extra: Box::new([]),
            };
            self.alloc(
                TrieNode::SingleLeaf {
                    cid: *cid,
                    word,
                    bit,
                    gate: CLAUSE_FAST_GATE_EMPTY,
                },
                live,
            )
        } else {
            let set = ir_builders::build_clause_set(RawClauseIds(ids));
            self.alloc(
                TrieNode::Leaf(ir_builders::plain_multi_leaf(set.clone())),
                set,
            )
        };
        if leaf_id != TRIE_EMPTY {
            self.leaf_bindings.push(LeafBindingRecord {
                leaf_id,
                entries: leaf_entries.into_boxed_slice(),
            });
        }
        leaf_id
    }
}
