//! Lazy document-scoped WHATWG HTML5 `id` declaration and IDREF reference index.

use super::super::constants::HTML_WHITESPACE;
use super::super::schemas;
use super::super::types::{
    AncestorEntry, AttrBinding, AttrKey, DeclSlot, ElementParent, FactMiss, HtmlInner, HtmlNode,
    IdBindingTable, IdDeclRecord,
};
use crate::domain::fields::types::Field;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::walk::concepts::syntax_stream::schema::{BindingAccess, BindingState};
use ryo_language::walk::concepts::syntax_tree::schema::SiblingEdges;
use ryo_language::{FieldCode, Offset};
use swc_html_ast::{Attribute, Child, Document, Element};

/// Recorded declaration bucket for one distinct non-empty HTML `id` value.
struct IdDeclEntry<'ast> {
    /// First declared element carrying this `id`.
    element: HtmlNode<'ast>,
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
struct PendingRef<'ast> {
    /// Attribute lookup key carrying `(span, name, value)`.
    key: AttrKey<'ast>,
}

/// Recorded `id` declaration site awaiting final write/read count population.
struct PendingDecl<'ast> {
    /// Attribute lookup key carrying `(span, name, value)`.
    key: AttrKey<'ast>,
}

/// Iterative DOM traversal frame pairing a visited node with its parent slot.
struct WalkStep<'ast> {
    /// Current DOM node.
    node: HtmlNode<'ast>,
    /// Parent slot inside `BindingCollector::ancestors`.
    parent: ElementParent,
}

/// Accumulator holding intermediate declarations and references during one DOM walk.
struct BindingCollector<'ast> {
    /// Optional leading UTF-8 BOM byte shift.
    bom: Offset,
    /// Parent-linked container nodes (`O(N)` memory even on deep nesting).
    ancestors: Vec<AncestorEntry<'ast>>,
    /// Declarations in deterministic document order.
    decl_entries: Vec<IdDeclEntry<'ast>>,
    /// Index into `decl_entries` keyed by non-empty HTML `id` value.
    decl_slots: FxHashMap<&'ast str, usize>,
    /// All declaring `id` attributes awaiting final read/write counts.
    pending_decls: Vec<PendingDecl<'ast>>,
    /// All single-IDREF attributes awaiting resolution.
    pending_refs: Vec<PendingRef<'ast>>,
    /// All whitespace-separated IDREF tokens contributing read counts.
    extra_list_refs: Vec<&'ast str>,
}

/// Traversal stack wrapper for iterative DOM binding walks.
struct WalkStack<'ast>(Vec<WalkStep<'ast>>);

impl<'ast> WalkStack<'ast> {
    /// Push child DOM nodes in reverse order onto the iterative traversal stack.
    fn push_children(&mut self, children: &'ast [Child], parent: ElementParent) {
        let total = children.len();
        self.0.reserve(total);
        for (index, child) in children.iter().enumerate().rev() {
            self.0.push(WalkStep {
                node: HtmlNode {
                    inner: schemas::child_inner(child),
                    field: FieldCode::NO_FIELD,
                    edges: schemas::sibling_edges_at(index, total),
                },
                parent,
            });
        }
    }
}

impl<'ast> BindingCollector<'ast> {
    /// Record one container node in `ancestors` and return its `ElementParent` slot.
    #[inline]
    fn push_ancestor(&mut self, node: HtmlNode<'ast>, parent: ElementParent) -> ElementParent {
        let Ok(slot) = u32::try_from(self.ancestors.len()) else {
            return parent;
        };
        self.ancestors.push(AncestorEntry { node, parent });
        ElementParent::At(slot)
    }

    /// Record HTML5 `id` declarations and IDREF attributes on one element.
    fn index_element_attributes(
        &mut self,
        elem: &'ast Element,
        elem_node: HtmlNode<'ast>,
        parent: ElementParent,
    ) {
        let tag = elem.tag_name.as_ref();
        for attr in &elem.attributes {
            if attr.namespace.is_some() {
                continue;
            }
            let Some(value) = attr.value.as_deref() else {
                continue;
            };
            if value.is_empty() {
                continue;
            }
            let name = attr.name.as_ref();
            let key = AttrKey {
                span: attr.span,
                name,
                value,
            };
            if name == "id" {
                let span = schemas::span_to_byte_span(attr.span, self.bom);
                if let Some(&idx) = self.decl_slots.get(value)
                    && let Some(entry) = self.decl_entries.get_mut(idx)
                {
                    entry.writes = entry.writes.saturating_add(1_i64);
                } else {
                    let idx = self.decl_entries.len();
                    self.decl_entries.push(IdDeclEntry {
                        element: elem_node,
                        parent,
                        decl_start: span.start,
                        writes: 1_i64,
                        reads: 0_i64,
                    });
                    let prev = self.decl_slots.insert(value, idx);
                    debug_assert!(prev.is_none(), "new id must not overwrite existing slot");
                }
                self.pending_decls.push(PendingDecl { key });
            } else if is_single_idref(tag, name) == SingleIdRef::Yes {
                self.pending_refs.push(PendingRef { key });
            } else if is_idref_list(tag, name) == IdRefList::Yes {
                self.extra_list_refs
                    .extend(value.split(HTML_WHITESPACE).filter(|tok| !tok.is_empty()));
            } else {
                // Non-ID attribute requires no symbol-table entry.
            }
        }
    }
}

/// Lazily build the document-scoped HTML5 `id` symbol table for `document`.
pub(in super::super) fn collect_id_bindings(
    document: &Document,
    bom: Offset,
) -> IdBindingTable<'_> {
    let mut state = BindingCollector {
        bom,
        ancestors: Vec::with_capacity(64_usize),
        decl_entries: Vec::new(),
        decl_slots: FxHashMap::with_hasher(FxBuildHasher),
        pending_decls: Vec::new(),
        pending_refs: Vec::new(),
        extra_list_refs: Vec::new(),
    };
    let root = HtmlNode {
        inner: HtmlInner::Document(document),
        field: FieldCode::NO_FIELD,
        edges: SiblingEdges::Neither,
    };
    let mut stack = WalkStack(Vec::with_capacity(64_usize));
    stack.0.push(WalkStep {
        node: root,
        parent: ElementParent::Root,
    });

    while let Some(step) = stack.0.pop() {
        match step.node.inner {
            HtmlInner::Document(doc) => {
                let my_slot = state.push_ancestor(step.node, step.parent);
                stack.push_children(&doc.children, my_slot);
            }
            HtmlInner::Element(elem) => {
                state.index_element_attributes(elem, step.node, step.parent);
                let my_slot = state.push_ancestor(step.node, step.parent);
                if let Some(frag) = elem.content.as_ref() {
                    let frag_edges = if elem.attributes.is_empty() && elem.children.is_empty() {
                        SiblingEdges::Neither
                    } else {
                        SiblingEdges::NoNext
                    };
                    stack.0.push(WalkStep {
                        node: HtmlNode {
                            inner: HtmlInner::DocumentFragment(frag),
                            field: FieldCode::from(Field::Content),
                            edges: frag_edges,
                        },
                        parent: my_slot,
                    });
                }
                stack.push_children(&elem.children, my_slot);
            }
            HtmlInner::DocumentFragment(frag) => {
                let my_slot = state.push_ancestor(step.node, step.parent);
                stack.push_children(&frag.children, my_slot);
            }
            HtmlInner::DocumentType(_)
            | HtmlInner::Attribute(_)
            | HtmlInner::Text(_)
            | HtmlInner::Comment(_) => {}
        }
    }
    finalize_id_bindings(state)
}

/// Resolve collected declarations and references into the final `IdBindingTable`.
fn finalize_id_bindings(mut state: BindingCollector<'_>) -> IdBindingTable<'_> {
    for item in &state.pending_refs {
        if let Some(&idx) = state.decl_slots.get(item.key.value)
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

    let decl_records: Vec<IdDeclRecord<'_>> = state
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
        if let Some(&idx) = state.decl_slots.get(decl.key.value)
            && let Ok(slot_idx) = u32::try_from(idx)
            && let std::collections::hash_map::Entry::Vacant(slot) = by_attr.entry(decl.key)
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
        if let std::collections::hash_map::Entry::Vacant(slot) = by_attr.entry(reference.key) {
            let decl = state
                .decl_slots
                .get(reference.key.value)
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

/// Lookup an attribute's `(span, name, value)` key in `IdBindingTable`.
#[inline]
pub(in super::super) fn lookup_attr<'ast>(
    table: &IdBindingTable<'ast>,
    attr: &'ast Attribute,
) -> Result<AttrBinding, FactMiss> {
    if attr.namespace.is_some() {
        return Err(FactMiss::Inapplicable);
    }
    let value = attr.value.as_deref().ok_or(FactMiss::Inapplicable)?;
    if value.is_empty() {
        return Err(FactMiss::Inapplicable);
    }
    let key = AttrKey {
        span: attr.span,
        name: attr.name.as_ref(),
        value,
    };
    table
        .by_attr
        .get(&key)
        .copied()
        .ok_or(FactMiss::Inapplicable)
}

/// Resolve a `DeclSlot` into its deduplicated `IdDeclRecord` inside `IdBindingTable`.
#[inline]
pub(in super::super) fn lookup_decl<'a, 'ast>(
    table: &'a IdBindingTable<'ast>,
    slot: DeclSlot,
) -> Result<&'a IdDeclRecord<'ast>, FactMiss> {
    match slot {
        DeclSlot::Unbound => Err(FactMiss::Inapplicable),
        DeclSlot::At(idx) => usize::try_from(idx)
            .ok()
            .and_then(|pos| table.decls.get(pos))
            .ok_or(FactMiss::Inapplicable),
    }
}

/// Materialize the root-to-parent ancestor chain for `decl` on demand into `out`.
pub(in super::super) fn collect_decl_ancestors<'ast>(
    table: &IdBindingTable<'ast>,
    decl: &IdDeclRecord<'ast>,
    out: &mut Vec<HtmlNode<'ast>>,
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
