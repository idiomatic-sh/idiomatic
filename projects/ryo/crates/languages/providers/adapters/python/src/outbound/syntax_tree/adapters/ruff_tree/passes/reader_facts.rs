//! Pure data-level node-span, annotation-child, token-finalization, and binding-filter helpers.

use super::super::constants::{DUNDER_MODULE, DUNDER_QUALNAME};
use super::super::schemas;
use super::super::types::{
    AnnotationLookup, AnnotationOrigin, PackedOrigin, ParentNode, PyInterestTable, PyNode,
    PyTokenKindMasks, ScopedSpan, SlicePos, SourceText, SpanKey, StringContext,
};
use super::annotations;
use super::children;
use super::dismantle::{AnnotationSource, StringAnnotations};
use super::field_child;
use super::semantic::{OccSummary, PySemantic};
use super::semantic_arena;
use super::semantic_qual::{self, LoadHead};
use super::semantic_types::SemanticTarget;
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use ruff_python_ast::token::Token as RuffToken;
use ruff_python_ast::{AnyNodeRef, Mod, PySourceType, PythonVersion};
use ruff_python_parser::Parsed;
use ruff_text_size::Ranged as _;
use ryo_language::walk::concepts::syntax_tree::schema::{
    BindingNodeFilter, FieldChild, NodeInterest, SEMANTIC_SUMMARY_EMPTY,
    SEMANTIC_SUMMARY_HAS_ALT_DECL_BINDING, SEMANTIC_SUMMARY_HAS_SHADOWED_BINDING,
    SEMANTIC_SUMMARY_HAS_SINGLE_READ_BINDING, SEMANTIC_SUMMARY_HAS_UNBOUND_NAME,
    SEMANTIC_SUMMARY_HAS_WRITE_WITHOUT_READ, SEMANTIC_SUMMARY_HAS_ZERO_READ_BINDING,
    SEMANTIC_SUMMARY_HAS_ZERO_VALUE_READ_BINDING, SemanticSummaryMask, SyntaxToken,
};
use ryo_language::{ByteSpan, FieldCode, Flag, Offset, SyntaxProperty};

/// Construct the root `PyNode` handle for a parsed Python module or expression.
#[inline]
pub(in super::super) fn root_node<'ast>(
    parsed: &'ast Parsed<Mod>,
    root_field_code: FieldCode,
) -> PyNode<'ast> {
    let (ast, kind) = match parsed.syntax() {
        Mod::Module(module) => (
            AnyNodeRef::ModModule(module),
            const { syntax_types::kind_bits(Kind::Node(Node::Module)) },
        ),
        Mod::Expression(expr) => (
            AnyNodeRef::ModExpression(expr),
            const { syntax_types::kind_bits(Kind::Node(Node::Expression)) },
        ),
    };
    PyNode {
        ast,
        parent: ParentNode::Root,
        kind,
        field: Field::None,
        field_code: root_field_code,
        strings: StringContext::Formatted,
        origin: AnnotationOrigin::Main,
    }
}

/// Whether `property` is a node-local byte-inspectable fact.
#[inline]
pub(in super::super) const fn is_local_bytes_property(property: SyntaxProperty) -> Flag {
    if matches!(
        property,
        SyntaxProperty::StaticName
            | SyntaxProperty::StringDecoded
            | SyntaxProperty::NumericDigits
            | SyntaxProperty::ExpressionKey
            | SyntaxProperty::ConstantKey
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Whether `property` is answered directly from `PySemantic::query_occ`.
#[inline]
pub(in super::super) const fn is_semantic_occ_property(property: SyntaxProperty) -> Flag {
    if matches!(
        property,
        SyntaxProperty::BindingId
            | SyntaxProperty::BindingKind
            | SyntaxProperty::BindingState
            | SyntaxProperty::BindingAccess
            | SyntaxProperty::BindingReads
            | SyntaxProperty::BindingValueReads
            | SyntaxProperty::BindingDepth
            | SyntaxProperty::BindingWrites
            | SyntaxProperty::BindingDeclaration
            | SyntaxProperty::ScopeId
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Construct a default all-`Visit` interest table ready to be filled per kind code.
#[inline]
pub(in super::super) const fn default_interest_table() -> PyInterestTable {
    PyInterestTable([NodeInterest::Visit; 256])
}

/// Byte span of `node` (full source for root `ModModule`, outer span for decoded sub-ASTs).
#[inline]
pub(in super::super) fn node_span(
    node: PyNode<'_>,
    source_len: Offset,
    annotations: &StringAnnotations,
) -> ByteSpan {
    if let AnnotationOrigin::SubAst(idx) = node.origin
        && let Some(entry) = annotations.entries.get(idx.0)
        && let AnnotationSource::Decoded { outer_span, .. } = &entry.source
    {
        return *outer_span;
    }
    raw_node_span(node, source_len)
}

/// Raw byte span within `node`'s owning source buffer (main file or decoded annotation text).
#[inline]
pub(in super::super) fn raw_node_span(node: PyNode<'_>, source_len: Offset) -> ByteSpan {
    match node.parent {
        ParentNode::Root => ByteSpan {
            start: Offset::from(0),
            end: source_len,
        },
        ParentNode::Node(_) => ByteSpan {
            start: Offset::from(node.ast.range().start().to_u32()),
            end: Offset::from(node.ast.range().end().to_u32()),
        },
    }
}

/// Collision-free source-side semantic key pairing origin, raw span, and native Ruff `NodeKind`.
#[inline]
pub(in super::super) fn node_target(node: PyNode<'_>, source_len: Offset) -> SemanticTarget {
    SemanticTarget {
        span: ScopedSpan {
            origin: PackedOrigin::from(node.origin),
            span: SpanKey::from(raw_node_span(node, source_len)),
        },
        kind: node.ast.kind(),
    }
}

/// Token slice owning `node` (main file or parsed stringized annotation).
pub(in super::super) fn node_tokens<'a>(
    node: PyNode<'_>,
    parsed: &'a Parsed<Mod>,
    annotations: &'a StringAnnotations,
) -> &'a [RuffToken] {
    match node.origin {
        AnnotationOrigin::Main => parsed.tokens(),
        AnnotationOrigin::SubAst(idx) => match annotations.entries.get(idx.0) {
            Some(entry) => entry.parsed.tokens(),
            None => &[],
        },
    }
}

/// Source text buffer owning `node` (main file or decoded stringized annotation).
pub(in super::super) fn node_source<'a>(
    node: PyNode<'_>,
    source: SourceText<'a>,
    annotations: &'a StringAnnotations,
) -> SourceText<'a> {
    match node.origin {
        AnnotationOrigin::Main => source,
        AnnotationOrigin::SubAst(idx) => match annotations.entries.get(idx.0) {
            Some(entry) => match &entry.source {
                AnnotationSource::Direct => source,
                AnnotationSource::Decoded { text, .. } => SourceText(text.0.as_ref()),
            },
            None => source,
        },
    }
}

/// Append a parsed PEP 484 stringized annotation root child if `node` is a recorded literal.
pub(in super::super) fn push_annotation_child<'ast>(
    node: PyNode<'ast>,
    annotations: &'ast StringAnnotations,
    out: &mut Vec<PyNode<'ast>>,
) {
    if let AnyNodeRef::ExprStringLiteral(lit) = node.ast
        && let AnnotationLookup::Found(idx) =
            annotations::lookup(annotations, node.origin, SpanKey::from(lit.range()))
        && let Some(entry) = annotations.entries.get(idx.0)
    {
        let ast = AnyNodeRef::from(entry.parsed.expr());
        out.push(PyNode {
            ast,
            parent: ParentNode::Node(node.ast),
            kind: schemas::node_kind_bits(ast, node.strings),
            field: Field::Value,
            field_code: FieldCode::from(Field::Value),
            strings: node.strings,
            origin: AnnotationOrigin::SubAst(idx),
        });
    }
}

/// Whether `ast` can possibly resolve to a non-empty `SyntaxProperty::QualifiedName` before semantic build.
#[inline]
pub(in super::super) fn can_have_qualified_name(
    ast: AnyNodeRef<'_>,
    masks: &PyTokenKindMasks,
    target_version: PythonVersion,
    source_type: PySourceType,
) -> Flag {
    let LoadHead::Name(head) = semantic_qual::load_chain_head(ast) else {
        return Flag::Lowered;
    };
    let import_bits = const { syntax_types::kind_bits(Kind::Node(Node::Import)) };
    if masks.absent_nodes[import_bits] == Flag::Lowered {
        return Flag::Raised;
    }
    if head.0 == DUNDER_MODULE
        || head.0 == DUNDER_QUALNAME
        || semantic_arena::is_builtin_name(head, target_version, source_type) == Flag::Raised
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Filter comments and remap decoded spans on tokens emitted from a stringized annotation sub-AST.
pub(in super::super) fn finalize_sub_ast_tokens(
    origin: AnnotationOrigin,
    annotations: &StringAnnotations,
    out_start: SlicePos,
    out: &mut Vec<SyntaxToken>,
) {
    let AnnotationOrigin::SubAst(idx) = origin else {
        return;
    };
    let comment_kind = syntax_types::kind_bits(Kind::Token(Token::Comment));
    let mut kept_idx = 0_usize;
    out.retain(|tok| {
        let keep = kept_idx < out_start.0 || tok.kind != comment_kind;
        kept_idx += 1;
        keep
    });
    if let Some(entry) = annotations.entries.get(idx.0)
        && let AnnotationSource::Decoded { outer_span, .. } = &entry.source
        && let Some(added) = out.get_mut(out_start.0..)
    {
        for tok in added {
            tok.span = *outer_span;
        }
    }
}

/// Check whether a per-occurrence summary mask satisfies `required_bit` (O(1) bitmask test).
#[inline]
fn mask_matches_filter(mask: SemanticSummaryMask, required_bit: SemanticSummaryMask) -> Flag {
    if required_bit == SEMANTIC_SUMMARY_EMPTY {
        Flag::Raised
    } else {
        if (mask & required_bit) == required_bit {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

/// Resolve single-valued field child, respecting parsed PEP 484 stringized annotations.
#[inline]
pub(in super::super) fn resolve_field_child<'ast>(
    annotations: &'ast StringAnnotations,
    node: PyNode<'ast>,
    field: FieldCode,
) -> FieldChild<PyNode<'ast>> {
    if field == FieldCode::from(Field::Value)
        && let AnyNodeRef::ExprStringLiteral(lit) = node.ast
        && matches!(
            annotations::lookup(annotations, node.origin, SpanKey::from(lit.range())),
            AnnotationLookup::Found(_)
        )
    {
        return FieldChild::Multiple;
    }
    match field_child::single_field_child(node, field) {
        FieldChild::Single(mut child) => {
            child.origin = node.origin;
            FieldChild::Single(child)
        }
        FieldChild::Absent => FieldChild::Absent,
        FieldChild::Multiple => FieldChild::Multiple,
    }
}

/// Populate `out` with binding nodes matching `filter` in deterministic preorder order.
pub(in super::super) fn collect_binding_nodes<'ast>(
    root: PyNode<'ast>,
    source_len: Offset,
    annotations: &'ast StringAnnotations,
    sem: &PySemantic,
    filter: BindingNodeFilter,
    out: &mut Vec<PyNode<'ast>>,
) {
    out.clear();
    if sem.has_occurrences() == Flag::Lowered {
        return;
    }
    let required_bit = match filter {
        BindingNodeFilter::ZeroRead => SEMANTIC_SUMMARY_HAS_ZERO_READ_BINDING,
        BindingNodeFilter::ZeroValueRead => SEMANTIC_SUMMARY_HAS_ZERO_VALUE_READ_BINDING,
        BindingNodeFilter::SingleRead => SEMANTIC_SUMMARY_HAS_SINGLE_READ_BINDING,
        BindingNodeFilter::Unbound => SEMANTIC_SUMMARY_HAS_UNBOUND_NAME,
        BindingNodeFilter::AlternativeDeclarations => SEMANTIC_SUMMARY_HAS_ALT_DECL_BINDING,
        BindingNodeFilter::Shadowed => SEMANTIC_SUMMARY_HAS_SHADOWED_BINDING,
        BindingNodeFilter::WriteWithoutRead => SEMANTIC_SUMMARY_HAS_WRITE_WITHOUT_READ,
        BindingNodeFilter::AllBindings => SEMANTIC_SUMMARY_EMPTY,
    };
    if required_bit != SEMANTIC_SUMMARY_EMPTY && (sem.summary & required_bit) != required_bit {
        return;
    }
    let prune_main = if annotations.entries.is_empty() {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let main_spans = if prune_main == Flag::Raised {
        let spans = sem.collect_filtered_occurrence_spans(required_bit);
        if spans.is_empty() {
            return;
        }
        spans
    } else {
        Vec::new()
    };
    let mut stack = Vec::with_capacity(64_usize);
    stack.push(root);
    while let Some(node) = stack.pop() {
        if prune_main == Flag::Raised {
            let span = raw_node_span(node, source_len);
            let first = main_spans.partition_point(|cand| cand.start < span.start);
            if main_spans
                .get(first)
                .is_none_or(|cand| cand.start >= span.end)
            {
                continue;
            }
        }
        let target = node_target(node, source_len);
        if let OccSummary::Present(mask) = sem.classify_target(target)
            && mask_matches_filter(mask, required_bit) == Flag::Raised
        {
            out.push(node);
        }
        let child_start = stack.len();
        children::push_children(node, &mut stack);
        push_annotation_child(node, annotations, &mut stack);
        if let Some(added) = stack.get_mut(child_start..) {
            added.reverse();
        }
    }
}
