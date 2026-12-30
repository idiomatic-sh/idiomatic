//! Lazy document-scoped WHATWG HTML5 `id` declaration and IDREF reference index over `HtmlArena`.

use super::super::constants::{
    ATTR_ID, EMPTY_TEXT, HTML_WHITESPACE, NODE_FLAG_FOREIGN_NS, NODE_FLAG_HAS_VALUE,
};
use super::super::schemas;
use super::super::types::{
    AncestorEntry, AncestorIdx, ArenaNodeKind, AttrBinding, BindingCount, DeclEntryIdx, DeclIdx,
    DeclSlot, ElementParent, FactMiss, HtmlArena, HtmlNode, HtmlSlice, IdBindingTable,
    IdDeclRecord, IdRefKind, NodeIdx, SourceText,
};
use super::arena_ops::{self, NONE_NODE};
use crate::domain::fields::types::Field;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::walk::concepts::syntax_stream::schema::{
    BindingAccess, BindingState, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::schema::{NodeLookup, SiblingEdges};
use ryo_language::{FieldCode, Flag, Offset, SyntaxProperty};
use std::collections::hash_map::Entry;

/// Recorded declaration bucket for one distinct non-empty HTML `id` value.
struct IdDeclEntry {
    /// First declared element carrying this `id`.
    element: HtmlNode,
    /// Parent link into `BindingCollector::ancestors` for O(1) per-declaration storage.
    parent: ElementParent,
    /// Start byte offset of the first `id` attribute declaration.
    decl_start: Offset,
    /// Total number of `id` declarations with this value in the document.
    writes: BindingCount,
    /// Total number of IDREF references targeting this value in the document.
    reads: BindingCount,
}

/// Recorded single-IDREF reference site awaiting final resolution against `IdDeclEntry`.
struct PendingRef<'a> {
    /// Dense attribute node index.
    attr_idx: NodeIdx,
    /// Referenced non-empty `id` value.
    value: HtmlSlice<'a>,
}

/// Recorded `id` declaration site awaiting final write/read count population.
struct PendingDecl<'a> {
    /// Dense attribute node index.
    attr_idx: NodeIdx,
    /// Declared non-empty `id` value.
    value: HtmlSlice<'a>,
}

/// Iterative DOM traversal frame pairing a visited node with its sibling boundary and parent slot.
struct WalkStep {
    /// Dense arena node index.
    idx: NodeIdx,
    /// Whether an earlier sibling preceded this node in its parent's child list.
    has_prev: Flag,
    /// Parent slot inside `BindingCollector::ancestors`.
    parent: ElementParent,
}

/// Accumulator holding intermediate declarations and references during one DOM walk.
struct BindingCollector<'a> {
    /// Parent-linked container nodes (`O(N)` memory even on deep nesting).
    ancestors: Vec<AncestorEntry>,
    /// Declarations in deterministic document order.
    decl_entries: Vec<IdDeclEntry>,
    /// Index into `decl_entries` keyed by non-empty HTML `id` value.
    decl_slots: FxHashMap<HtmlSlice<'a>, DeclEntryIdx>,
    /// All declaring `id` attributes awaiting final read/write counts.
    pending_decls: Vec<PendingDecl<'a>>,
    /// All single-IDREF attributes awaiting resolution.
    pending_refs: Vec<PendingRef<'a>>,
    /// All whitespace-separated IDREF tokens contributing read counts.
    extra_list_refs: Vec<HtmlSlice<'a>>,
}

impl<'a> BindingCollector<'a> {
    /// Record one container node in `ancestors` and return its `ElementParent` slot.
    #[inline]
    fn push_ancestor(&mut self, node: HtmlNode, parent: ElementParent) -> ElementParent {
        let Ok(slot) = u32::try_from(self.ancestors.len()) else {
            return parent;
        };
        self.ancestors.push(AncestorEntry { node, parent });
        ElementParent::At(AncestorIdx(slot))
    }

    /// Record HTML5 `id` declarations and IDREF attributes on one element.
    fn index_element_attributes(
        &mut self,
        arena: &'a HtmlArena,
        source: SourceText<'a>,
        elem_node: HtmlNode,
        parent: ElementParent,
    ) {
        let Ok(e_idx) = arena_ops::node_index(elem_node.idx) else {
            return;
        };
        let Some(elem) = arena.nodes.get(e_idx.0) else {
            return;
        };
        let tag = match arena_ops::resolve_text(elem.name, source, &arena.slab) {
            Ok(slice) => slice,
            Err(_) => HtmlSlice(EMPTY_TEXT),
        };
        let mut cur = elem.first_child;
        while let Ok(idx) = arena_ops::node_index(cur) {
            let Some(attr) = arena.nodes.get(idx.0) else {
                break;
            };
            if attr.kind != ArenaNodeKind::Attribute {
                break;
            }
            if (attr.flags.0 & NODE_FLAG_FOREIGN_NS) == 0_u8
                && (attr.flags.0 & NODE_FLAG_HAS_VALUE) != 0_u8
                && let Ok(value) = arena_ops::resolve_text(attr.value, source, &arena.slab)
                && !value.0.is_empty()
                && let Ok(name) = arena_ops::resolve_text(attr.name, source, &arena.slab)
            {
                if name.0 == ATTR_ID {
                    if let Some(&slot_idx) = self.decl_slots.get(&value)
                        && let Some(entry) = self.decl_entries.get_mut(slot_idx.0)
                    {
                        entry.writes.0 = entry.writes.0.saturating_add(1_i64);
                    } else {
                        let slot_idx = DeclEntryIdx(self.decl_entries.len());
                        self.decl_entries.push(IdDeclEntry {
                            element: elem_node,
                            parent,
                            decl_start: attr.span.start,
                            writes: BindingCount(1_i64),
                            reads: BindingCount(0_i64),
                        });
                        let prev = self.decl_slots.insert(value, slot_idx);
                        debug_assert!(prev.is_none(), "new id must not overwrite existing slot");
                    }
                    self.pending_decls.push(PendingDecl {
                        attr_idx: cur,
                        value,
                    });
                } else {
                    match schemas::classify_idref_attr(tag, name) {
                        IdRefKind::Single => {
                            self.pending_refs.push(PendingRef {
                                attr_idx: cur,
                                value,
                            });
                        }
                        IdRefKind::List => {
                            self.extra_list_refs.extend(
                                value
                                    .0
                                    .split(HTML_WHITESPACE)
                                    .filter(|tok| !tok.is_empty())
                                    .map(HtmlSlice),
                            );
                        }
                        IdRefKind::None => {}
                    }
                }
            }
            cur = attr.next_sibling;
        }
    }
}

/// Lazily build the document-scoped HTML5 `id` symbol table for `arena`.
pub(in super::super) fn collect_id_bindings(
    arena: &HtmlArena,
    source: SourceText<'_>,
) -> IdBindingTable {
    let mut state = BindingCollector {
        ancestors: Vec::with_capacity(64_usize),
        decl_entries: Vec::new(),
        decl_slots: FxHashMap::with_hasher(FxBuildHasher),
        pending_decls: Vec::new(),
        pending_refs: Vec::new(),
        extra_list_refs: Vec::new(),
    };
    let mut stack = Vec::with_capacity(64_usize);
    stack.push(WalkStep {
        idx: NodeIdx(0_u32),
        has_prev: Flag::Lowered,
        parent: ElementParent::Root,
    });

    while let Some(step) = stack.pop() {
        let Ok(n_idx) = arena_ops::node_index(step.idx) else {
            continue;
        };
        let Some(entry) = arena.nodes.get(n_idx.0) else {
            continue;
        };
        let has_next = if entry.next_sibling == NONE_NODE {
            Flag::Lowered
        } else {
            Flag::Raised
        };
        if entry.next_sibling != NONE_NODE {
            stack.push(WalkStep {
                idx: entry.next_sibling,
                has_prev: Flag::Raised,
                parent: step.parent,
            });
        }
        if entry.kind == ArenaNodeKind::Attribute {
            continue;
        }
        let field = if entry.kind == ArenaNodeKind::DocumentFragment {
            FieldCode::from(Field::Content)
        } else {
            FieldCode::NO_FIELD
        };
        let edges = if step.idx == NodeIdx(0_u32) {
            SiblingEdges::Neither
        } else {
            match (step.has_prev, has_next) {
                (Flag::Lowered, Flag::Lowered) => SiblingEdges::Neither,
                (Flag::Lowered, Flag::Raised) => SiblingEdges::NoPrev,
                (Flag::Raised, Flag::Lowered) => SiblingEdges::NoNext,
                (Flag::Raised, Flag::Raised) => SiblingEdges::Both,
            }
        };
        let node = HtmlNode {
            idx: step.idx,
            field,
            edges,
        };
        match entry.kind {
            ArenaNodeKind::Document | ArenaNodeKind::DocumentFragment => {
                let my_slot = state.push_ancestor(node, step.parent);
                if entry.first_child != NONE_NODE {
                    stack.push(WalkStep {
                        idx: entry.first_child,
                        has_prev: Flag::Lowered,
                        parent: my_slot,
                    });
                }
            }
            ArenaNodeKind::Element => {
                state.index_element_attributes(arena, source, node, step.parent);
                let my_slot = state.push_ancestor(node, step.parent);
                if entry.first_child != NONE_NODE {
                    stack.push(WalkStep {
                        idx: entry.first_child,
                        has_prev: Flag::Lowered,
                        parent: my_slot,
                    });
                }
            }
            ArenaNodeKind::DocumentType
            | ArenaNodeKind::Attribute
            | ArenaNodeKind::Text
            | ArenaNodeKind::Comment => {}
        }
    }
    finalize_id_bindings(state)
}

/// Resolve collected declarations and references into the final `IdBindingTable`.
fn finalize_id_bindings(mut state: BindingCollector<'_>) -> IdBindingTable {
    for item in &state.pending_refs {
        if let Some(&idx) = state.decl_slots.get(&item.value)
            && let Some(entry) = state.decl_entries.get_mut(idx.0)
        {
            entry.reads.0 = entry.reads.0.saturating_add(1_i64);
        }
    }
    for target_id in state.extra_list_refs {
        if let Some(&idx) = state.decl_slots.get(&target_id)
            && let Some(entry) = state.decl_entries.get_mut(idx.0)
        {
            entry.reads.0 = entry.reads.0.saturating_add(1_i64);
        }
    }

    let decl_records: Vec<IdDeclRecord> = state
        .decl_entries
        .into_iter()
        .map(|entry| {
            let binding_state = if entry.writes.0 > 1_i64 {
                BindingState::AlternativeDeclarations
            } else {
                BindingState::UniqueDeclaration
            };
            IdDeclRecord {
                element: entry.element,
                parent: entry.parent,
                decl_start: entry.decl_start,
                state: binding_state,
                writes: entry.writes,
                reads: entry.reads,
            }
        })
        .collect();

    let mut by_attr = FxHashMap::with_capacity_and_hasher(
        state.pending_decls.len() + state.pending_refs.len(),
        FxBuildHasher,
    );
    for decl in state.pending_decls {
        if let Some(&idx) = state.decl_slots.get(&decl.value)
            && let Ok(slot_idx) = u32::try_from(idx.0)
            && let Entry::Vacant(slot) = by_attr.entry(decl.attr_idx)
        {
            let inserted = slot.insert(AttrBinding {
                access: BindingAccess::Declaration,
                decl: DeclSlot::At(DeclIdx(slot_idx)),
            });
            debug_assert_eq!(
                inserted.access,
                BindingAccess::Declaration,
                "inserted id binding must carry declaration access"
            );
        }
    }
    for reference in state.pending_refs {
        if let Entry::Vacant(slot) = by_attr.entry(reference.attr_idx) {
            let decl = if let Some(&idx) = state.decl_slots.get(&reference.value)
                && let Ok(narrow) = u32::try_from(idx.0)
            {
                DeclSlot::At(DeclIdx(narrow))
            } else {
                DeclSlot::Unbound
            };
            let inserted = slot.insert(AttrBinding {
                access: BindingAccess::Read,
                decl,
            });
            debug_assert_eq!(
                inserted.access,
                BindingAccess::Read,
                "inserted IDREF binding must carry read access"
            );
        }
    }

    IdBindingTable {
        ancestors: state.ancestors.into_boxed_slice(),
        decls: decl_records.into_boxed_slice(),
        by_attr,
    }
}

/// Lookup an attribute's `NodeIdx` in `IdBindingTable`.
#[inline]
pub(in super::super) fn lookup_attr(
    table: &IdBindingTable,
    attr_idx: NodeIdx,
) -> Result<AttrBinding, FactMiss> {
    table
        .by_attr
        .get(&attr_idx)
        .copied()
        .ok_or(FactMiss::Inapplicable)
}

/// Resolve a `DeclSlot` into its deduplicated `IdDeclRecord` inside `IdBindingTable`.
#[inline]
pub(in super::super) fn lookup_decl(
    table: &IdBindingTable,
    slot: DeclSlot,
) -> Result<&IdDeclRecord, FactMiss> {
    match slot {
        DeclSlot::Unbound => Err(FactMiss::Inapplicable),
        DeclSlot::At(idx) => {
            let pos = schemas::u32_to_usize(idx.0);
            table.decls.get(pos).ok_or(FactMiss::Inapplicable)
        }
    }
}

/// Materialize the root-to-parent ancestor chain for `decl` on demand into `out`.
pub(in super::super) fn collect_decl_ancestors(
    table: &IdBindingTable,
    decl: &IdDeclRecord,
    out: &mut Vec<HtmlNode>,
) {
    let start = out.len();
    let mut cursor = decl.parent;
    while let ElementParent::At(idx) = cursor {
        let pos = schemas::u32_to_usize(idx.0);
        let Some(entry) = table.ancestors.get(pos) else {
            break;
        };
        out.push(entry.node);
        cursor = entry.parent;
    }
    if let Some(added) = out.get_mut(start..) {
        added.reverse();
    }
}

/// Resolve a binding property (`BindingId`/`BindingState`/`BindingAccess`/`BindingReads`/`BindingWrites`).
pub(in super::super) fn resolve_binding_fact(
    table: &IdBindingTable,
    attr_idx: NodeIdx,
    property: SyntaxProperty,
) -> SyntaxValue {
    let Ok(info) = lookup_attr(table, attr_idx) else {
        return SyntaxValue::Absent;
    };
    if property == SyntaxProperty::BindingAccess {
        return SyntaxValue::BindingAccess(info.access);
    }
    let Ok(decl) = lookup_decl(table, info.decl) else {
        return if property == SyntaxProperty::BindingState {
            SyntaxValue::BindingState(BindingState::Unbound)
        } else if matches!(
            property,
            SyntaxProperty::BindingReads | SyntaxProperty::BindingWrites
        ) {
            SyntaxValue::Number(0_i64.into())
        } else {
            SyntaxValue::Absent
        };
    };
    if property == SyntaxProperty::BindingState {
        SyntaxValue::BindingState(decl.state)
    } else if property == SyntaxProperty::BindingWrites {
        SyntaxValue::Number(decl.writes.0.into())
    } else if property == SyntaxProperty::BindingReads {
        SyntaxValue::Number(decl.reads.0.into())
    } else if property == SyntaxProperty::BindingId {
        SyntaxValue::Number(i64::from(u32::from(decl.decl_start)).into())
    } else {
        SyntaxValue::Absent
    }
}

/// Resolve the `SemanticEdge::Declaration` target element for an attribute node.
pub(in super::super) fn resolve_decl_edge(
    table: &IdBindingTable,
    attr_idx: NodeIdx,
) -> NodeLookup<HtmlNode> {
    match lookup_attr(table, attr_idx).and_then(|info| lookup_decl(table, info.decl)) {
        Ok(decl) => NodeLookup::Found(decl.element),
        Err(_) => NodeLookup::Absent,
    }
}

/// Resolve the `SemanticEdge::Declaration` target element and append its ancestor chain into `ancestors`.
pub(in super::super) fn resolve_decl_edge_with_ancestors(
    table: &IdBindingTable,
    attr_idx: NodeIdx,
    ancestors: &mut Vec<HtmlNode>,
) -> NodeLookup<HtmlNode> {
    match lookup_attr(table, attr_idx).and_then(|info| lookup_decl(table, info.decl)) {
        Ok(decl) => {
            collect_decl_ancestors(table, decl, ancestors);
            NodeLookup::Found(decl.element)
        }
        Err(_) => NodeLookup::Absent,
    }
}
