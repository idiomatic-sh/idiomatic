//! Lazy document-scoped WHATWG HTML5 `id` declaration and IDREF reference index over [`HtmlArena`].

use super::super::constants::HTML_WHITESPACE;
use super::super::schemas;
use super::super::types::{
    AncestorEntry, ArenaNodeKind, AttrBinding, DeclSlot, ElementParent, FactMiss, HtmlArena,
    HtmlNode, IdBindingTable, IdDeclRecord, NODE_FLAG_FOREIGN_NS, NODE_FLAG_HAS_VALUE, NodeIdx,
    SourceText,
};
use crate::domain::fields::types::Field;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::walk::concepts::syntax_stream::schema::{BindingAccess, BindingState};
use ryo_language::walk::concepts::syntax_tree::schema::SiblingEdges;
use ryo_language::{FieldCode, Offset};

/// Recorded declaration bucket for one distinct non-empty HTML `id` value.
struct IdDeclEntry {
    /// First declared element carrying this `id`.
    element: HtmlNode,
    /// Parent link into `BindingCollector::ancestors` for O(1) per-declaration storage.
    parent: ElementParent,
    /// Start byte offset of the first `id` attribute declaration.
    decl_start: Offset,
    /// Total number of `id` declarations with this value in the document.
    writes: i64,
    /// Total number of IDREF references targeting this value in the document.
    reads: i64,
}

/// Recorded single-IDREF reference site awaiting final resolution against `IdDeclEntry`.
struct PendingRef<'a> {
    /// Dense attribute node index.
    attr_idx: NodeIdx,
    /// Referenced non-empty `id` value.
    value: &'a str,
}

/// Recorded `id` declaration site awaiting final write/read count population.
struct PendingDecl<'a> {
    /// Dense attribute node index.
    attr_idx: NodeIdx,
    /// Declared non-empty `id` value.
    value: &'a str,
}

/// Iterative DOM traversal frame pairing a visited node with its parent slot.
struct WalkStep {
    /// Current DOM node.
    node: HtmlNode,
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
    decl_slots: FxHashMap<&'a str, usize>,
    /// All declaring `id` attributes awaiting final read/write counts.
    pending_decls: Vec<PendingDecl<'a>>,
    /// All single-IDREF attributes awaiting resolution.
    pending_refs: Vec<PendingRef<'a>>,
    /// All whitespace-separated IDREF tokens contributing read counts.
    extra_list_refs: Vec<&'a str>,
}

/// Push non-attribute child nodes of `container_idx` in reverse order onto `stack`.
fn push_non_attr_children(
    arena: &HtmlArena,
    container_idx: NodeIdx,
    parent_slot: ElementParent,
    stack: &mut Vec<WalkStep>,
    scratch: &mut Vec<HtmlNode>,
) {
    scratch.clear();
    let Ok(c_idx) = container_idx.index() else {
        return;
    };
    let Some(container) = arena.nodes.get(c_idx) else {
        return;
    };
    let mut count = 0_usize;
    let mut cur = container.first_child;
    while let Ok(idx) = cur.index() {
        let Some(child) = arena.nodes.get(idx) else {
            break;
        };
        count += 1_usize;
        cur = child.next_sibling;
    }
    let mut pos = 0_usize;
    let mut walk = container.first_child;
    while let Ok(idx) = walk.index() {
        let Some(child) = arena.nodes.get(idx) else {
            break;
        };
        if child.kind != ArenaNodeKind::Attribute {
            let field = if child.kind == ArenaNodeKind::DocumentFragment {
                FieldCode::from(Field::Content)
            } else {
                FieldCode::NO_FIELD
            };
            scratch.push(HtmlNode {
                idx: walk,
                field,
                edges: schemas::sibling_edges_at(pos, count),
            });
        }
        pos += 1_usize;
        walk = child.next_sibling;
    }
    stack.reserve(scratch.len());
    for &node in scratch.iter().rev() {
        stack.push(WalkStep {
            node,
            parent: parent_slot,
        });
    }
}

impl<'a> BindingCollector<'a> {
    /// Record one container node in `ancestors` and return its `ElementParent` slot.
    #[inline]
    fn push_ancestor(&mut self, node: HtmlNode, parent: ElementParent) -> ElementParent {
        let Ok(slot) = u32::try_from(self.ancestors.len()) else {
            return parent;
        };
        self.ancestors.push(AncestorEntry { node, parent });
        ElementParent::At(slot)
    }

    /// Record HTML5 `id` declarations and IDREF attributes on one element.
    fn index_element_attributes(
        &mut self,
        arena: &'a HtmlArena,
        source: SourceText<'a>,
        elem_node: HtmlNode,
        parent: ElementParent,
    ) {
        let Ok(e_idx) = elem_node.idx.index() else {
            return;
        };
        let Some(elem) = arena.nodes.get(e_idx) else {
            return;
        };
        let tag = elem.name.resolve(source.0, &arena.slab).unwrap_or_default();
        let mut cur = elem.first_child;
        while let Ok(idx) = cur.index() {
            let Some(attr) = arena.nodes.get(idx) else {
                break;
            };
            if attr.kind != ArenaNodeKind::Attribute {
                break;
            }
            if (attr.flags & NODE_FLAG_FOREIGN_NS) == 0_u8
                && (attr.flags & NODE_FLAG_HAS_VALUE) != 0_u8
                && let Ok(value) = attr.value.resolve(source.0, &arena.slab)
                && !value.is_empty()
                && let Ok(name) = attr.name.resolve(source.0, &arena.slab)
            {
                if name == "id" {
                    if let Some(&slot_idx) = self.decl_slots.get(value)
                        && let Some(entry) = self.decl_entries.get_mut(slot_idx)
                    {
                        entry.writes = entry.writes.saturating_add(1_i64);
                    } else {
                        let slot_idx = self.decl_entries.len();
                        self.decl_entries.push(IdDeclEntry {
                            element: elem_node,
                            parent,
                            decl_start: attr.span.start,
                            writes: 1_i64,
                            reads: 0_i64,
                        });
                        let prev = self.decl_slots.insert(value, slot_idx);
                        debug_assert!(prev.is_none(), "new id must not overwrite existing slot");
                    }
                    self.pending_decls.push(PendingDecl {
                        attr_idx: cur,
                        value,
                    });
                } else if is_single_idref(tag, name) == SingleIdRef::Yes {
                    self.pending_refs.push(PendingRef {
                        attr_idx: cur,
                        value,
                    });
                } else if is_idref_list(tag, name) == IdRefList::Yes {
                    self.extra_list_refs
                        .extend(value.split(HTML_WHITESPACE).filter(|tok| !tok.is_empty()));
                } else {
                    // Non-ID attribute requires no symbol-table entry.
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
    let root = HtmlNode {
        idx: NodeIdx(0_u32),
        field: FieldCode::NO_FIELD,
        edges: SiblingEdges::Neither,
    };
    let mut stack = Vec::with_capacity(64_usize);
    let mut child_scratch = Vec::with_capacity(16_usize);
    stack.push(WalkStep {
        node: root,
        parent: ElementParent::Root,
    });

    while let Some(step) = stack.pop() {
        let Ok(n_idx) = step.node.idx.index() else {
            continue;
        };
        let Some(entry) = arena.nodes.get(n_idx) else {
            continue;
        };
        match entry.kind {
            ArenaNodeKind::Document | ArenaNodeKind::DocumentFragment => {
                let my_slot = state.push_ancestor(step.node, step.parent);
                push_non_attr_children(
                    arena,
                    step.node.idx,
                    my_slot,
                    &mut stack,
                    &mut child_scratch,
                );
            }
            ArenaNodeKind::Element => {
                state.index_element_attributes(arena, source, step.node, step.parent);
                let my_slot = state.push_ancestor(step.node, step.parent);
                push_non_attr_children(
                    arena,
                    step.node.idx,
                    my_slot,
                    &mut stack,
                    &mut child_scratch,
                );
            }
            ArenaNodeKind::DocumentType
            | ArenaNodeKind::Attribute
            | ArenaNodeKind::Text
            | ArenaNodeKind::Comment => {}
        }
    }
    finalize_id_bindings(state)
}

/// Resolve collected declarations and references into the final [`IdBindingTable`].
fn finalize_id_bindings(mut state: BindingCollector<'_>) -> IdBindingTable {
    for item in &state.pending_refs {
        if let Some(&idx) = state.decl_slots.get(item.value)
            && let Some(entry) = state.decl_entries.get_mut(idx)
        {
            entry.reads = entry.reads.saturating_add(1_i64);
        }
    }
    for target_id in state.extra_list_refs {
        if let Some(&idx) = state.decl_slots.get(target_id)
            && let Some(entry) = state.decl_entries.get_mut(idx)
        {
            entry.reads = entry.reads.saturating_add(1_i64);
        }
    }

    let decl_records: Vec<IdDeclRecord> = state
        .decl_entries
        .into_iter()
        .map(|entry| {
            let binding_state = if entry.writes > 1_i64 {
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
        if let Some(&idx) = state.decl_slots.get(decl.value)
            && let Ok(slot_idx) = u32::try_from(idx)
            && let std::collections::hash_map::Entry::Vacant(slot) = by_attr.entry(decl.attr_idx)
        {
            let inserted = slot.insert(AttrBinding {
                access: BindingAccess::Declaration,
                decl: DeclSlot::At(slot_idx),
            });
            debug_assert_eq!(
                inserted.access,
                BindingAccess::Declaration,
                "inserted id binding must carry declaration access"
            );
        }
    }
    for reference in state.pending_refs {
        if let std::collections::hash_map::Entry::Vacant(slot) = by_attr.entry(reference.attr_idx) {
            let decl = state
                .decl_slots
                .get(reference.value)
                .copied()
                .and_then(|idx| u32::try_from(idx).ok())
                .map_or(DeclSlot::Unbound, DeclSlot::At);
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

/// Whether `(tag, attr_name)` is a standard WHATWG HTML5 single-IDREF attribute.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SingleIdRef {
    /// Attribute references a single element `id`.
    Yes,
    /// Not a single-IDREF attribute.
    No,
}

/// Classify single-IDREF attributes defined by the WHATWG HTML Living Standard.
fn is_single_idref(tag: &str, attr_name: &str) -> SingleIdRef {
    let matched = matches!(
        (tag, attr_name),
        ("label", "for")
            | ("input", "list")
            | (
                "button" | "fieldset" | "input" | "object" | "output" | "select" | "textarea",
                "form"
            )
            | (_, "aria-activedescendant" | "aria-errormessage")
    );
    if matched {
        SingleIdRef::Yes
    } else {
        SingleIdRef::No
    }
}

/// Whether `(tag, attr_name)` is a standard HTML5 / WAI-ARIA whitespace-separated IDREF list.
#[derive(Clone, Copy, PartialEq, Eq)]
enum IdRefList {
    /// Attribute references zero or more whitespace-separated element `id`s.
    Yes,
    /// Not an IDREF list attribute.
    No,
}

/// Classify whitespace-separated IDREF list attributes per HTML5 and WAI-ARIA.
fn is_idref_list(tag: &str, attr_name: &str) -> IdRefList {
    let matched = matches!(
        (tag, attr_name),
        ("output", "for")
            | ("td" | "th", "headers")
            | (
                _,
                "aria-labelledby"
                    | "aria-describedby"
                    | "aria-controls"
                    | "aria-owns"
                    | "aria-details"
                    | "aria-flowto"
            )
    );
    if matched {
        IdRefList::Yes
    } else {
        IdRefList::No
    }
}

/// Lookup an attribute's [`NodeIdx`] in [`IdBindingTable`].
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
        DeclSlot::At(idx) => usize::try_from(idx)
            .ok()
            .and_then(|pos| table.decls.get(pos))
            .ok_or(FactMiss::Inapplicable),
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
        let Some(entry) = usize::try_from(idx)
            .ok()
            .and_then(|pos| table.ancestors.get(pos))
        else {
            break;
        };
        out.push(entry.node);
        cursor = entry.parent;
    }
    if let Some(added) = out.get_mut(start..) {
        added.reverse();
    }
}
