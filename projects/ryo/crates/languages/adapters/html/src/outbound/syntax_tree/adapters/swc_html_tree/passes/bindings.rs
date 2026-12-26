//! Lazy document-scoped WHATWG HTML5 `id` declaration and IDREF reference index.

use super::super::constants::HTML_WHITESPACE;
use super::super::schemas;
use super::super::types::{
    AttrBinding, FactMiss, HtmlInner, HtmlNode, IdBindingTable, TargetElement,
};
use crate::domain::fields::types::Field;
use ryo_language::walk::concepts::syntax_stream::schema::{BindingAccess, BindingState};
use ryo_language::walk::concepts::syntax_tree::schema::SiblingEdges;
use ryo_language::{FieldCode, Offset};
use std::collections::HashMap;
use swc_common::Span;
use swc_html_ast::{Attribute, Child, Document, Element};

/// Recorded declaration bucket for one distinct non-empty HTML `id` value.
struct IdDeclEntry<'ast> {
    /// First declared element carrying this `id`.
    element: HtmlNode<'ast>,
    /// Root-to-parent ancestor chain of the first declared element.
    ancestors: Box<[HtmlNode<'ast>]>,
    /// Start byte offset of the first `id` attribute declaration.
    decl_start: Offset,
    /// Total number of `id` declarations with this value in the document.
    writes: i64,
    /// Total number of IDREF references targeting this value in the document.
    reads: i64,
}

/// Recorded single-IDREF reference site awaiting final resolution against `IdDeclEntry`.
struct PendingRef<'ast> {
    /// Unique source span of the referencing `Attribute`.
    attr_span: Span,
    /// Referenced `id` value.
    target_id: &'ast str,
}

/// Recorded `id` declaration site awaiting final write/read count population.
struct PendingDecl<'ast> {
    /// Unique source span of the declaring `Attribute`.
    attr_span: Span,
    /// Declared `id` value.
    id_value: &'ast str,
}

/// Iterative DOM traversal frame maintaining the exact root-to-current ancestor stack.
enum WalkStep<'ast> {
    /// Visit `node` and push its children.
    Enter(HtmlNode<'ast>),
    /// Pop the current container from the ancestor stack.
    Leave,
}

/// Accumulator holding intermediate declarations and references during one DOM walk.
struct BindingCollector<'ast> {
    /// Optional leading UTF-8 BOM byte shift.
    bom: Offset,
    /// Declarations indexed by non-empty HTML `id` value.
    decls: HashMap<&'ast str, IdDeclEntry<'ast>>,
    /// All declaring `id` attributes awaiting final read/write counts.
    pending_decls: Vec<PendingDecl<'ast>>,
    /// All single-IDREF attributes awaiting resolution.
    pending_refs: Vec<PendingRef<'ast>>,
    /// All whitespace-separated IDREF tokens contributing read counts.
    extra_list_refs: Vec<&'ast str>,
}

/// Lazily build the document-scoped HTML5 `id` symbol table for `document`.
pub(in super::super) fn collect_id_bindings(
    document: &Document,
    bom: Offset,
) -> IdBindingTable<'_> {
    let mut state = BindingCollector {
        bom,
        decls: HashMap::new(),
        pending_decls: Vec::new(),
        pending_refs: Vec::new(),
        extra_list_refs: Vec::new(),
    };
    walk_document_bindings(document, &mut state);
    finalize_id_bindings(state)
}

/// Walk `document` iteratively to collect all `id` declarations and IDREF attributes.
fn walk_document_bindings<'ast>(document: &'ast Document, state: &mut BindingCollector<'ast>) {
    let root = HtmlNode {
        inner: HtmlInner::Document(document),
        field: FieldCode::NO_FIELD,
        edges: SiblingEdges::Neither,
    };
    let mut ancestors: Vec<HtmlNode<'ast>> = Vec::with_capacity(16_usize);
    let mut stack: Vec<WalkStep<'ast>> = Vec::with_capacity(64_usize);
    stack.push(WalkStep::Enter(root));

    while let Some(step) = stack.pop() {
        match step {
            WalkStep::Leave => {
                ancestors.truncate(ancestors.len().saturating_sub(1_usize));
            }
            WalkStep::Enter(node) => match node.inner {
                HtmlInner::Document(doc) => {
                    ancestors.push(node);
                    stack.push(WalkStep::Leave);
                    push_children(&doc.children, &mut stack);
                }
                HtmlInner::Element(elem) => {
                    index_element_attributes(elem, node, &ancestors, state);
                    ancestors.push(node);
                    stack.push(WalkStep::Leave);
                    if let Some(frag) = elem.content.as_ref() {
                        let frag_edges = if elem.attributes.is_empty() && elem.children.is_empty() {
                            SiblingEdges::Neither
                        } else {
                            SiblingEdges::NoNext
                        };
                        stack.push(WalkStep::Enter(HtmlNode {
                            inner: HtmlInner::DocumentFragment(frag),
                            field: FieldCode::from(Field::Content),
                            edges: frag_edges,
                        }));
                    }
                    push_children(&elem.children, &mut stack);
                }
                HtmlInner::DocumentFragment(frag) => {
                    ancestors.push(node);
                    stack.push(WalkStep::Leave);
                    push_children(&frag.children, &mut stack);
                }
                HtmlInner::DocumentType(_)
                | HtmlInner::Attribute(_)
                | HtmlInner::Text(_)
                | HtmlInner::Comment(_) => {}
            },
        }
    }
}

/// Resolve collected declarations and references into the final span-keyed `IdBindingTable`.
fn finalize_id_bindings(mut state: BindingCollector<'_>) -> IdBindingTable<'_> {
    for item in &state.pending_refs {
        if let Some(entry) = state.decls.get_mut(item.target_id) {
            entry.reads = entry.reads.saturating_add(1_i64);
        }
    }
    for target_id in state.extra_list_refs {
        if let Some(entry) = state.decls.get_mut(target_id) {
            entry.reads = entry.reads.saturating_add(1_i64);
        }
    }

    let mut by_attr = HashMap::with_capacity(state.pending_decls.len() + state.pending_refs.len());
    for decl in state.pending_decls {
        if let Some(entry) = state.decls.get(decl.id_value) {
            let binding_state = if entry.writes > 1_i64 {
                BindingState::AlternativeDeclarations
            } else {
                BindingState::UniqueDeclaration
            };
            drop(by_attr.insert(
                decl.attr_span,
                AttrBinding {
                    access: BindingAccess::Declaration,
                    state: binding_state,
                    writes: entry.writes,
                    reads: entry.reads,
                    target: TargetElement::Found {
                        element: entry.element,
                        ancestors: entry.ancestors.clone(),
                        decl_start: entry.decl_start,
                    },
                },
            ));
        }
    }
    for reference in state.pending_refs {
        let binding = match state.decls.get(reference.target_id) {
            Some(entry) => {
                let binding_state = if entry.writes > 1_i64 {
                    BindingState::AlternativeDeclarations
                } else {
                    BindingState::UniqueDeclaration
                };
                AttrBinding {
                    access: BindingAccess::Read,
                    state: binding_state,
                    writes: entry.writes,
                    reads: entry.reads,
                    target: TargetElement::Found {
                        element: entry.element,
                        ancestors: entry.ancestors.clone(),
                        decl_start: entry.decl_start,
                    },
                }
            }
            None => AttrBinding {
                access: BindingAccess::Read,
                state: BindingState::Unbound,
                writes: 0_i64,
                reads: 0_i64,
                target: TargetElement::Absent,
            },
        };
        drop(by_attr.insert(reference.attr_span, binding));
    }

    IdBindingTable { by_attr }
}

/// Push child DOM nodes in reverse order onto the iterative traversal stack.
fn push_children<'ast>(children: &'ast [Child], stack: &mut Vec<WalkStep<'ast>>) {
    let total = children.len();
    for (index, child) in children.iter().enumerate().rev() {
        stack.push(WalkStep::Enter(HtmlNode {
            inner: schemas::child_inner(child),
            field: FieldCode::NO_FIELD,
            edges: schemas::sibling_edges_at(index, total),
        }));
    }
}

/// Record HTML5 `id` declarations and IDREF attributes on one element.
fn index_element_attributes<'ast>(
    elem: &'ast Element,
    elem_node: HtmlNode<'ast>,
    ancestors: &[HtmlNode<'ast>],
    state: &mut BindingCollector<'ast>,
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
        if name == "id" {
            let span = schemas::span_to_byte_span(attr.span, state.bom);
            if let Some(entry) = state.decls.get_mut(value) {
                entry.writes = entry.writes.saturating_add(1_i64);
            } else {
                drop(state.decls.insert(
                    value,
                    IdDeclEntry {
                        element: elem_node,
                        ancestors: ancestors.to_vec().into_boxed_slice(),
                        decl_start: span.start,
                        writes: 1_i64,
                        reads: 0_i64,
                    },
                ));
            }
            state.pending_decls.push(PendingDecl {
                attr_span: attr.span,
                id_value: value,
            });
        } else if is_single_idref(tag, name) == SingleIdRef::Yes {
            state.pending_refs.push(PendingRef {
                attr_span: attr.span,
                target_id: value,
            });
        } else if is_idref_list(tag, name) == IdRefList::Yes {
            for token in value.split(HTML_WHITESPACE).filter(|tok| !tok.is_empty()) {
                state.extra_list_refs.push(token);
            }
        } else {
            // Non-ID attribute requires no symbol-table entry.
        }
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

/// Lookup an attribute's source span key in `IdBindingTable`.
#[inline]
pub(in super::super) fn lookup_attr<'a, 'ast>(
    table: &'a IdBindingTable<'ast>,
    attr: &'ast Attribute,
) -> Result<&'a AttrBinding<'ast>, FactMiss> {
    table
        .by_attr
        .get(&attr.span)
        .ok_or(FactMiss::Inapplicable)
}
