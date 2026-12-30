//! Open-tree validation, node/token builders, and non-binding fact dispatch for `ra_tree`.

use super::super::schemas;
use super::super::types::{
    GreenView, NodePosition, QualifiedSpanKey, QualifiedText, RaNode, RaTreeStorage, RepairedBuffer,
};
use super::literals;
use super::traversal::{self, ChildVisit, ChildVisitInput, NestingCheck, RepairedInput};
use super::walk_helpers::{AnchorTrail, DirectChildInfo, DirectTokenInfo, TrailBase};
use crate::domain::syntax::types::{self as syntax_types, Kind, LexemeText};
use core::cell::OnceCell;
use ra_ap_syntax::{Edition, SourceFile, SyntaxKind, SyntaxNode};
use rustc_hash::FxHashMap;
use ryo_language::author::types::{ByteSlice, ValidatedSource};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_scope::schema::SemanticAnchorQuery;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::schema::{
    FieldChild, NodeFacts, NodeInterest, NodeOperator, OperatorTag, SemanticEdge, SiblingEdges,
    SyntaxFactBytes, SyntaxToken, TokenProbe, TokenSelection,
};
use ryo_language::{ByteSpan, ChildOrdinal, FieldCode, Flag, NameText, Offset, SyntaxProperty};

/// Build an ancestor-only `RaNode` handle without computing its incoming field code.
#[inline]
pub(in super::super) const fn ancestor_node<'ast>(input: &ChildVisitInput<'ast>) -> RaNode<'ast> {
    RaNode {
        green: input.green,
        start: input.span.start,
        field: FieldCode::NO_FIELD,
        ordinal: input.ordinal,
        position: NodePosition::Child,
        sib_edges: input.sib_edges,
    }
}

/// Convert a resolved `SyntaxValue` into a `SyntaxFactBytes` value for `fact_bytes`.
#[inline]
pub(in super::super) fn syntax_value_fact_bytes(val: SyntaxValue) -> SyntaxFactBytes<'static> {
    match val {
        SyntaxValue::Text(text) => SyntaxFactBytes::Text(text),
        SyntaxValue::Expression(expr) => SyntaxFactBytes::from(expr.shape.as_ref()),
        SyntaxValue::Absent
        | SyntaxValue::Number(_)
        | SyntaxValue::PatternStatus(_)
        | SyntaxValue::BindingState(_)
        | SyntaxValue::BindingAccess(_)
        | SyntaxValue::FloatOrder { .. }
        | SyntaxValue::Items(_) => SyntaxFactBytes::Absent,
    }
}

/// Source backing selected by [`validate_open_input`] without holding a mutable borrow of `storage`.
pub(in super::super) enum OpenSourceBacking<'a> {
    /// Zero-copy borrowed UTF-8 input slice.
    Borrowed(LexemeText<'a>),
    /// Repaired UTF-8 buffer written into `storage.repaired`.
    InStorage,
}

/// Validated source input for `SyntaxTreeRaTreeReader::open_tree`.
pub(in super::super) enum ValidatedOpen<'a> {
    /// Ready to parse BOM-stripped text alongside full source and `bom`.
    Ready {
        /// Whether the full repaired text is borrowed or resides in `storage.repaired`.
        backing: OpenSourceBacking<'a>,
        /// Leading UTF-8 BOM byte offset.
        bom: Offset,
    },
    /// Rejected with one diagnostic span (storage already reset).
    RejectedAt(ByteSpan),
}

/// Validate file name, repair UTF-8/BOM into `storage`, and check delimiter nesting.
pub(in super::super) fn validate_open_input<'a>(
    file: NameText<'_>,
    source: ByteSlice<'a>,
    valid: &ValidatedSource<'a>,
    storage: &mut RaTreeStorage,
) -> Result<ValidatedOpen<'a>, WalkError> {
    if file.0.as_bytes().contains(&0) || u32::try_from(<&[u8]>::from(source).len()).is_err() {
        return Err(WalkError::Library);
    }
    let (backing, bom) = match traversal::prepare_source(source, valid, storage)? {
        RepairedInput::RejectedAt(span) => {
            traversal::reset_storage(storage);
            return Ok(ValidatedOpen::RejectedAt(span));
        }
        RepairedInput::Borrowed { full, bom } => (OpenSourceBacking::Borrowed(full), bom),
        RepairedInput::InStorage { bom } => (OpenSourceBacking::InStorage, bom),
    };
    let check_res = {
        let repaired = match backing {
            OpenSourceBacking::Borrowed(full) => full.0,
            OpenSourceBacking::InStorage => storage.repaired.0.as_str(),
        };
        let Some(text) = repaired.get(schemas::u32_to_usize(u32::from(bom))..) else {
            return Err(WalkError::Library);
        };
        traversal::check_delimiter_nesting(LexemeText(text), bom)
    };
    if let NestingCheck::ExceededAt(span) = check_res {
        traversal::reset_storage(storage);
        return Ok(ValidatedOpen::RejectedAt(span));
    }
    Ok(ValidatedOpen::Ready { backing, bom })
}

/// Borrowed repaired full source paired with its BOM-stripped parse slice.
pub(in super::super) struct OpenSlices<'a> {
    /// Full repaired UTF-8 source text aligned with file byte offsets.
    pub(in super::super) repaired: LexemeText<'a>,
    /// BOM-stripped Rust source text passed to `SourceFile::parse`.
    pub(in super::super) text: LexemeText<'a>,
}

/// Resolve the full repaired text and BOM-stripped text slice from `backing` and `storage`.
#[inline]
pub(in super::super) fn resolve_open_slices<'a>(
    backing: OpenSourceBacking<'a>,
    storage: &'a RaTreeStorage,
    bom: Offset,
) -> Result<OpenSlices<'a>, WalkError> {
    let repaired = match backing {
        OpenSourceBacking::Borrowed(full) => full.0,
        OpenSourceBacking::InStorage => storage.repaired.0.as_str(),
    };
    let Some(text) = repaired.get(schemas::u32_to_usize(u32::from(bom))..) else {
        return Err(WalkError::Library);
    };
    Ok(OpenSlices {
        repaired: LexemeText(repaired),
        text: LexemeText(text),
    })
}

/// Outcome of parsing Rust source with `ra_ap_syntax`.
pub(in super::super) enum ParsedRoot {
    /// Error-free syntax tree root ready for walking.
    Accepted(SyntaxNode),
    /// Parser reported syntax errors; reject the file.
    Rejected,
}

/// Parse BOM-stripped Rust source with `ra_ap_syntax`, returning `ParsedRoot::Accepted` only when error-free.
#[inline]
pub(in super::super) fn parse_error_free(text: LexemeText<'_>) -> ParsedRoot {
    let parsed = SourceFile::parse(text.0, Edition::CURRENT);
    if !parsed.errors().is_empty() {
        return ParsedRoot::Rejected;
    }
    ParsedRoot::Accepted(parsed.syntax_node())
}

/// Construct an empty reusable `RaTreeStorage`.
#[inline]
pub(in super::super) const fn new_storage() -> RaTreeStorage {
    RaTreeStorage {
        repaired: RepairedBuffer(String::new()),
    }
}

/// Construct the root `RaNode` handle for `root`.
#[inline]
pub(in super::super) fn root_node(root: GreenView<'_>) -> RaNode<'_> {
    RaNode {
        green: root,
        start: Offset::from(0),
        field: FieldCode::NO_FIELD,
        ordinal: ChildOrdinal::from(0_u32),
        position: NodePosition::Root,
        sib_edges: SiblingEdges::Neither,
    }
}

/// Collapse a matched child slice into a `FieldChild`.
#[inline]
pub(in super::super) fn single_field_child<'ast>(
    matched: &[RaNode<'ast>],
) -> FieldChild<RaNode<'ast>> {
    match matched {
        [] => FieldChild::Absent,
        &[single] => FieldChild::Single(single),
        &[_, _, ..] => FieldChild::Multiple,
    }
}

/// Assemble a `ChildVisit` from `input`, resolved `field`, and operator `tag`.
#[inline]
pub(in super::super) const fn assemble_child_visit<'ast>(
    input: ChildVisitInput<'ast>,
    field: FieldCode,
    tag: OperatorTag,
) -> ChildVisit<'ast> {
    ChildVisit {
        node: RaNode {
            green: input.green,
            start: input.span.start,
            field,
            ordinal: input.ordinal,
            position: NodePosition::Child,
            sib_edges: input.sib_edges,
        },
        facts: NodeFacts {
            kind: input.kind_bits,
            field,
            tag,
            span: input.span,
        },
    }
}

/// Pre-classified child traversal action for `RaPreorderWalkService::run`.
#[derive(Clone, Copy)]
pub(in super::super) enum ChildAction {
    /// Skip this child and its subtree.
    Skip,
    /// Descend silently without visitor callbacks.
    DescendOnly,
    /// Invoke `enter_ancestor` before descending.
    EnterAncestor,
    /// Invoke `visit_leaf` on a terminal leaf.
    VisitLeaf,
    /// Invoke `enter` before descending into a non-leaf branch.
    EnterBranch,
}

/// Map `(interest, raw_child)` to the exact [`ChildAction`] for preorder traversal.
#[inline]
pub(in super::super) fn classify_child_action(
    interest: NodeInterest,
    raw_child: SyntaxKind,
) -> ChildAction {
    let leaf = schemas::is_leaf_kind(raw_child);
    match interest {
        NodeInterest::SkipSubtree => ChildAction::Skip,
        NodeInterest::DescendOnly => match leaf {
            Flag::Raised => ChildAction::Skip,
            Flag::Lowered => ChildAction::DescendOnly,
        },
        NodeInterest::AncestorsOnly => match leaf {
            Flag::Raised => ChildAction::Skip,
            Flag::Lowered => ChildAction::EnterAncestor,
        },
        NodeInterest::Visit => match leaf {
            Flag::Raised => ChildAction::VisitLeaf,
            Flag::Lowered => ChildAction::EnterBranch,
        },
    }
}

/// Return the initial length of `trail` so failed anchor searches restore cleanly.
#[inline]
pub(in super::super) fn trail_base(trail: &AnchorTrail<'_, '_>) -> TrailBase {
    TrailBase(match trail {
        AnchorTrail::Ignore => 0_usize,
        AnchorTrail::Collect(buf) => buf.len(),
    })
}

/// Whether `cur` matches the target `(span, kind)` declaration anchor.
#[inline]
pub(in super::super) fn is_anchor_match(
    cur: RaNode<'_>,
    bom: Offset,
    target_span: ByteSpan,
    target_kind: SyntaxKind,
) -> Flag {
    if traversal::node_span(cur, bom) == target_span
        && schemas::raw_kind(cur.green.0.kind().0) == target_kind
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Dispatch `QualifiedName` or general node-local facts (non-binding properties).
#[inline]
pub(in super::super) fn dispatch_non_binding_fact(
    root: GreenView<'_>,
    bom: Offset,
    qualified: &OnceCell<FxHashMap<QualifiedSpanKey, QualifiedText>>,
    node: RaNode<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, WalkError> {
    if property == SyntaxProperty::QualifiedName {
        return Ok(traversal::lookup_qualified(root, bom, qualified, node));
    }
    traversal::dispatch_node_fact(node.green, property)
}

/// Validate `token` within `owner`'s span and evaluate `property` on `token`.
#[inline]
pub(in super::super) fn checked_token_fact(
    source: LexemeText<'_>,
    owner: RaNode<'_>,
    bom: Offset,
    token: SyntaxToken,
    property: SyntaxProperty,
) -> Result<SyntaxValue, WalkError> {
    if literals::is_supported_token_property(property) == Flag::Lowered {
        return Err(WalkError::Unsupported);
    }
    if token.span.start < owner.start || token.span.end > traversal::node_end(owner, bom) {
        return Ok(SyntaxValue::Absent);
    }
    Ok(literals::token_fact(source, token, property))
}

/// Convert a scanned [`DirectChildInfo`] and assigned `field` into an [`RaNode`].
#[inline]
pub(in super::super) const fn child_to_node<'ast>(
    child: DirectChildInfo<'ast>,
    field: FieldCode,
) -> RaNode<'ast> {
    RaNode {
        green: child.green,
        start: child.start,
        field,
        ordinal: child.ordinal,
        position: NodePosition::Child,
        sib_edges: child.sib_edges,
    }
}

/// Build a [`NodeOperator::Present`] from a scanned token.
#[inline]
pub(in super::super) const fn present_operator(
    tok: &DirectTokenInfo,
    field: FieldCode,
) -> NodeOperator {
    NodeOperator::Present {
        kind: tok.bits,
        field,
        span: tok.span,
    }
}

/// Build a [`SyntaxToken`] from a scanned token and field code.
#[inline]
pub(in super::super) const fn build_syntax_token(
    tok: &DirectTokenInfo,
    field: FieldCode,
) -> SyntaxToken {
    SyntaxToken {
        kind: tok.bits,
        field,
        significance: tok.significance,
        span: tok.span,
    }
}

/// Build [`NodeFacts`] for `node` with `kind` and `tag`.
#[inline]
pub(in super::super) fn build_node_facts(
    node: RaNode<'_>,
    bom: Offset,
    kind: Kind,
    tag: OperatorTag,
) -> NodeFacts {
    NodeFacts {
        kind: syntax_types::kind_bits(kind),
        field: node.field,
        tag,
        span: traversal::node_span(node, bom),
    }
}

/// Build a `SemanticAnchorQuery` for `(span, edge)`.
#[inline]
pub(in super::super) const fn anchor_query(
    span: ByteSpan,
    edge: SemanticEdge,
) -> SemanticAnchorQuery {
    SemanticAnchorQuery { span, edge }
}

/// Whether `tok` is accepted by `selection`.
#[inline]
pub(in super::super) fn token_selected(selection: TokenSelection, tok: &DirectTokenInfo) -> Flag {
    selection[TokenProbe {
        kind: tok.bits,
        significance: tok.significance,
    }]
}

/// Reverse the slice of nodes pushed since `base` to preserve source order on an explicit LIFO stack.
#[inline]
pub(in super::super) fn reverse_tail<T>(stack: &mut [T], base: TrailBase) {
    if let Some(added) = stack.get_mut(base.0..) {
        added.reverse();
    }
}
