//! Shared zero-copy `ESTree` child-emission primitives over plain `ChildCollector` buffers.

use super::super::constants::{IMPORT_META_LENS, IMPORT_OPTIONS_KEY, NEW_TARGET_LENS};
use super::super::schemas;
use super::super::types::{
    ChildCollector, ChildSink, DeferredFacts, FieldFilter, InterestFilter, LexicalContext,
    ListIndex, ListLen, MetaKind, NodeForm, OptionalNode, OxcKind, OxcNode, ParentContext,
    PrevSibling, TagBits, WalkFrame,
};
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use core::cmp::Ordering;
use oxc_ast::ast::{Argument, Expression, PropertyKey, V8IntrinsicExpression};
use oxc_ast::{AstKind, match_expression};
use oxc_span::{GetSpan as _, Span};
use ryo_language::walk::concepts::syntax_tree::schema::{NodeInterest, OperatorTag, SiblingEdges};
use ryo_language::{ByteSpan, FieldCode, Flag, Offset};

/// Resolve the parent lexical context rule for `node`.
#[inline]
pub(super) const fn parent_context_of(node: OxcNode<'_>) -> ParentContext {
    if let OxcKind::Native(AstKind::JSXAttribute(_)) = node.kind {
        ParentContext::JsxAttribute
    } else if let OxcKind::Native(AstKind::TSImportType(_)) = node.kind {
        ParentContext::TsImportType
    } else if matches!(node.context, LexicalContext::ImportOptions) {
        ParentContext::ImportOptions
    } else {
        ParentContext::Normal
    }
}

/// Compute the refined lexical context for an emitted child under `parent_ctx`.
#[inline]
fn refined_child_context(
    parent_ctx: ParentContext,
    kind: OxcKind<'_>,
    current: LexicalContext,
) -> LexicalContext {
    match parent_ctx {
        ParentContext::Normal => current,
        ParentContext::JsxAttribute => {
            if let OxcKind::Native(AstKind::StringLiteral(_)) = kind {
                LexicalContext::JsxString
            } else {
                current
            }
        }
        ParentContext::TsImportType => {
            if let OxcKind::Native(AstKind::ObjectExpression(_)) = kind {
                LexicalContext::ImportOptions
            } else {
                current
            }
        }
        ParentContext::ImportOptions => {
            if let OxcKind::Native(AstKind::ObjectProperty(_)) = kind {
                LexicalContext::ImportOptions
            } else if let OxcKind::Native(AstKind::IdentifierName(ident)) = kind
                && ident.name == IMPORT_OPTIONS_KEY
            {
                LexicalContext::ImportOptions
            } else {
                current
            }
        }
        ParentContext::ForceAlias => LexicalContext::Alias,
    }
}

/// Compute sibling boundary edges for item `idx` inside a slice of `len` elements.
#[inline]
pub(super) const fn list_sib_edges(
    idx: ListIndex,
    len: ListLen,
    prev: PrevSibling,
) -> SiblingEdges {
    let no_prev = matches!(prev, PrevSibling::None) && idx.0 == 0;
    let no_next = idx.0 + 1 == len.0;
    match (no_prev, no_next) {
        (true, true) => SiblingEdges::Neither,
        (true, false) => SiblingEdges::NoPrev,
        (false, true) => SiblingEdges::NoNext,
        (false, false) => SiblingEdges::Both,
    }
}

/// Whether `collector` wants children occupying `field`.
#[inline]
pub(super) fn wants(collector: &ChildCollector<'_, '_>, field: Field) -> Flag {
    match collector.wanted {
        FieldFilter::All => Flag::Raised,
        FieldFilter::Only(wanted) if FieldCode::from(field) == wanted => Flag::Raised,
        FieldFilter::Only(_) => Flag::Lowered,
    }
}

/// Lookup engine `NodeInterest` for `node` under `collector.interest`.
#[inline]
pub(super) fn interest_of(collector: &ChildCollector<'_, '_>, node: Node) -> NodeInterest {
    match collector.interest {
        InterestFilter::All => NodeInterest::Visit,
        InterestFilter::Table(table) => {
            let idx = usize::from(u16::from(syntax_types::kind_bits(Kind::Node(node))));
            match table.0.get(idx) {
                Some(&entry) => entry,
                None => NodeInterest::Visit,
            }
        }
    }
}

/// Push one `OxcNode` into `collector` if it passes the field and interest filters.
#[inline]
pub(super) fn push_item<'ast>(collector: &mut ChildCollector<'_, 'ast>, node: OxcNode<'ast>) {
    let interest = if collector.wanted == FieldFilter::All {
        let interest = interest_of(collector, node.node);
        if interest == NodeInterest::SkipSubtree
            || (node.leaf == Flag::Raised && interest != NodeInterest::Visit)
        {
            return;
        }
        interest
    } else {
        NodeInterest::Visit
    };
    collector.accept_classified(node, interest);
}

/// Whether a native `AstKind` is guaranteed to have zero direct child productions.
#[inline]
pub(super) const fn is_native_leaf(kind: AstKind<'_>) -> Flag {
    if matches!(
        kind,
        AstKind::IdentifierReference(_)
            | AstKind::IdentifierName(_)
            | AstKind::BindingIdentifier(_)
            | AstKind::LabelIdentifier(_)
            | AstKind::PrivateIdentifier(_)
            | AstKind::StringLiteral(_)
            | AstKind::NumericLiteral(_)
            | AstKind::BooleanLiteral(_)
            | AstKind::NullLiteral(_)
            | AstKind::RegExpLiteral(_)
            | AstKind::BigIntLiteral(_)
            | AstKind::ThisExpression(_)
            | AstKind::Super(_)
            | AstKind::TemplateElement(_)
            | AstKind::JSXText(_)
            | AstKind::JSXIdentifier(_)
            | AstKind::EmptyStatement(_)
            | AstKind::DebuggerStatement(_)
            | AstKind::TSAnyKeyword(_)
            | AstKind::TSBigIntKeyword(_)
            | AstKind::TSBooleanKeyword(_)
            | AstKind::TSIntrinsicKeyword(_)
            | AstKind::TSNeverKeyword(_)
            | AstKind::TSNullKeyword(_)
            | AstKind::TSNumberKeyword(_)
            | AstKind::TSObjectKeyword(_)
            | AstKind::TSStringKeyword(_)
            | AstKind::TSSymbolKeyword(_)
            | AstKind::TSUndefinedKeyword(_)
            | AstKind::TSUnknownKeyword(_)
            | AstKind::TSVoidKeyword(_)
            | AstKind::TSThisType(_)
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Build a temporary `OxcNode` wrapper for traversing a live `AstKind`.
pub(super) fn wrap_ast_node(kind: AstKind<'_>) -> OxcNode<'_> {
    let node = match schemas::map_node_kind(kind) {
        NodeForm::Emit(emitted) => emitted,
        NodeForm::Transparent => Node::Identifier,
    };
    OxcNode {
        kind: OxcKind::Native(kind),
        node,
        field: FieldCode::from(Field::None),
        span: schemas::byte_span(kind.span()),
        tag_raw: TagBits(u16::MAX),
        context: LexicalContext::Normal,
        leaf: Flag::Lowered,
        sib_edges: SiblingEdges::Both,
        facts_state: DeferredFacts::Materialized,
    }
}

/// Construct a native `OxcNode` directly for single-child lookups.
#[inline]
pub(super) fn make_native(kind: AstKind<'_>, field: Field, len: Offset) -> OptionalNode<'_> {
    let NodeForm::Emit(node) = schemas::map_node_kind(kind) else {
        return OptionalNode::Absent;
    };
    let mut span = kind.span();
    if let AstKind::TemplateElement(elem) = kind {
        span.start = span.start.saturating_sub(1);
        span.end = (span.end + if elem.tail { 1 } else { 2 }).min(u32::from(len));
    }
    let oxc_kind = OxcKind::Native(kind);
    let tag_raw = match schemas::operator_tag(node, oxc_kind) {
        OperatorTag::Absent => TagBits(u16::MAX),
        OperatorTag::Kind(bits) => TagBits(u16::from(bits)),
    };
    OptionalNode::Present(OxcNode {
        kind: oxc_kind,
        node,
        field: FieldCode::from(field),
        span: schemas::byte_span(span),
        tag_raw,
        context: LexicalContext::Normal,
        leaf: is_native_leaf(kind),
        sib_edges: SiblingEdges::Both,
        facts_state: DeferredFacts::Materialized,
    })
}

/// Push one native `AstKind` child with its exact `ESTree` field and span.
#[inline]
pub(super) fn push_native<'ast>(
    out: &mut ChildCollector<'_, 'ast>,
    kind: AstKind<'ast>,
    field: Field,
    len: Offset,
) {
    if wants(out, field) == Flag::Lowered {
        return;
    }
    let NodeForm::Emit(node) = schemas::map_node_kind(kind) else {
        return;
    };
    let leaf = is_native_leaf(kind);
    let interest = if out.wanted == FieldFilter::All {
        let interest = interest_of(out, node);
        if interest == NodeInterest::SkipSubtree
            || (leaf == Flag::Raised && interest != NodeInterest::Visit)
        {
            return;
        }
        interest
    } else {
        NodeInterest::Visit
    };
    let oxc_kind = OxcKind::Native(kind);
    let (span, tag_raw, facts_state) = if interest == NodeInterest::Visit {
        let mut raw = kind.span();
        if let AstKind::TemplateElement(elem) = kind {
            raw.start = raw.start.saturating_sub(1);
            raw.end = (raw.end + if elem.tail { 1 } else { 2 }).min(u32::from(len));
        }
        let tag_raw = match schemas::operator_tag(node, oxc_kind) {
            OperatorTag::Absent => TagBits(u16::MAX),
            OperatorTag::Kind(bits) => TagBits(u16::from(bits)),
        };
        (
            schemas::byte_span(raw),
            tag_raw,
            DeferredFacts::Materialized,
        )
    } else {
        (
            ByteSpan {
                start: Offset::from(0_u32),
                end: Offset::from(0_u32),
            },
            TagBits(u16::MAX),
            DeferredFacts::Deferred,
        )
    };
    out.accept_classified(
        OxcNode {
            kind: oxc_kind,
            node,
            field: FieldCode::from(field),
            span,
            tag_raw,
            context: LexicalContext::Normal,
            leaf,
            sib_edges: SiblingEdges::Both,
            facts_state,
        },
        interest,
    );
}

/// Push one `JSXIdentifier` override child.
#[inline]
pub(super) fn push_jsx_ident<'ast>(
    out: &mut ChildCollector<'_, 'ast>,
    kind: AstKind<'ast>,
    field: Field,
) {
    push_item(
        out,
        OxcNode {
            kind: OxcKind::Native(kind),
            node: Node::JSXIdentifier,
            field: FieldCode::from(field),
            span: schemas::byte_span(kind.span()),
            tag_raw: TagBits(u16::MAX),
            context: LexicalContext::JsxName,
            leaf: is_native_leaf(kind),
            sib_edges: SiblingEdges::Both,
            facts_state: DeferredFacts::Materialized,
        },
    );
}

/// Push a synthetic `Identifier` child (`import`/`meta`, `new`/`target`, or `global`).
#[inline]
pub(super) fn push_synth(out: &mut ChildCollector<'_, '_>, span: Span, field: Field) {
    push_item(
        out,
        OxcNode {
            kind: OxcKind::SyntheticIdentifier(span),
            node: Node::Identifier,
            field: FieldCode::from(field),
            span: schemas::byte_span(span),
            tag_raw: TagBits(u16::MAX),
            context: LexicalContext::Normal,
            leaf: Flag::Raised,
            sib_edges: SiblingEdges::Both,
            facts_state: DeferredFacts::Materialized,
        },
    );
}

/// Push the two synthetic identifiers of `import.meta` or `new.target`.
pub(super) fn push_meta(out: &mut ChildCollector<'_, '_>, span: Span, meta: MetaKind) {
    let [first, last] = match meta {
        MetaKind::ImportMeta => IMPORT_META_LENS,
        MetaKind::NewTarget => NEW_TARGET_LENS,
    };
    push_synth(out, Span::new(span.start, span.start + first), Field::Meta);
    push_synth(out, Span::new(span.end - last, span.end), Field::Property);
}

/// Source-order comparison (wider span first on tie).
#[inline]
pub(super) fn source_order(left: Span, right: Span) -> Ordering {
    left.start
        .cmp(&right.start)
        .then_with(|| right.end.cmp(&left.end))
}

impl<'ast> ChildCollector<'_, 'ast> {
    /// Accept one classified `OxcNode` into the underlying concrete sink if it passes the field filter.
    #[inline]
    pub(super) fn accept_classified(&mut self, mut node: OxcNode<'ast>, interest: NodeInterest) {
        let accepted = match self.wanted {
            FieldFilter::All => Flag::Raised,
            FieldFilter::Only(wanted) if node.field == wanted => Flag::Raised,
            FieldFilter::Only(_) => Flag::Lowered,
        };
        if accepted == Flag::Lowered {
            return;
        }
        if self.parent_ctx != ParentContext::Normal {
            node.context = refined_child_context(self.parent_ctx, node.kind, node.context);
        }
        node.sib_edges = self.sib_edges;
        match &mut self.out {
            ChildSink::Nodes(nodes) => nodes.push(node),
            ChildSink::Frames(frames) => match interest {
                NodeInterest::SkipSubtree => {}
                NodeInterest::DescendOnly => {
                    if node.leaf == Flag::Lowered {
                        frames.push(WalkFrame::Descend(node));
                    }
                }
                NodeInterest::AncestorsOnly => {
                    if node.leaf == Flag::Lowered {
                        let kind = syntax_types::kind_bits(Kind::Node(node.node));
                        frames.push(WalkFrame::EnterAncestor { node, kind });
                    }
                }
                NodeInterest::Visit if node.leaf == Flag::Raised => {
                    frames.push(WalkFrame::VisitLeaf(node));
                }
                NodeInterest::Visit => {
                    frames.push(WalkFrame::EnterBranch(node));
                }
            },
        }
    }

    /// Push a fast-path leaf expression node without running full `map_node_kind`/`operator_tag`.
    #[inline]
    fn push_fast_leaf(&mut self, kind: AstKind<'ast>, node: Node, field: FieldCode, span: Span) {
        if self.wanted == FieldFilter::All && interest_of(self, node) != NodeInterest::Visit {
            return;
        }
        self.accept_classified(
            OxcNode {
                kind: OxcKind::Native(kind),
                node,
                field,
                span: schemas::byte_span(span),
                tag_raw: TagBits(u16::MAX),
                context: LexicalContext::Normal,
                leaf: Flag::Raised,
                sib_edges: SiblingEdges::Both,
                facts_state: DeferredFacts::Materialized,
            },
            NodeInterest::Visit,
        );
    }

    /// Push a fast-path branch expression node without running full `map_node_kind`/`operator_tag`.
    #[inline]
    fn push_fast_branch(&mut self, kind: AstKind<'ast>, node: Node, field: FieldCode, span: Span) {
        let interest = if self.wanted == FieldFilter::All {
            let interest = interest_of(self, node);
            if interest == NodeInterest::SkipSubtree {
                return;
            }
            interest
        } else {
            NodeInterest::Visit
        };
        self.accept_classified(
            OxcNode {
                kind: OxcKind::Native(kind),
                node,
                field,
                span: schemas::byte_span(span),
                tag_raw: TagBits(u16::MAX),
                context: LexicalContext::Normal,
                leaf: Flag::Lowered,
                sib_edges: SiblingEdges::Both,
                facts_state: DeferredFacts::Materialized,
            },
            interest,
        );
    }

    /// Emit one already-unwrapped expression that is not a `V8IntrinsicExpression`.
    #[inline]
    pub(super) fn emit_direct_expr(
        &mut self,
        inner: &'ast Expression<'ast>,
        field: Field,
        len: Offset,
    ) {
        let fc = FieldCode::from(field);
        if let Expression::Identifier(id) = inner {
            self.push_fast_leaf(
                AstKind::IdentifierReference(id),
                Node::Identifier,
                fc,
                id.span,
            );
        } else if let Expression::StringLiteral(lit) = inner {
            self.push_fast_leaf(AstKind::StringLiteral(lit), Node::Literal, fc, lit.span);
        } else if let Expression::NumericLiteral(lit) = inner {
            self.push_fast_leaf(AstKind::NumericLiteral(lit), Node::Literal, fc, lit.span);
        } else if let Expression::BooleanLiteral(lit) = inner {
            self.push_fast_leaf(AstKind::BooleanLiteral(lit), Node::Literal, fc, lit.span);
        } else if let Expression::NullLiteral(lit) = inner {
            self.push_fast_leaf(AstKind::NullLiteral(lit), Node::Literal, fc, lit.span);
        } else if let Expression::ThisExpression(this_expr) = inner {
            self.push_fast_leaf(
                AstKind::ThisExpression(this_expr),
                Node::ThisExpression,
                fc,
                this_expr.span,
            );
        } else if let Expression::StaticMemberExpression(member) = inner {
            self.push_fast_branch(
                AstKind::StaticMemberExpression(member),
                Node::MemberExpression,
                fc,
                member.span,
            );
        } else if let Expression::CallExpression(call) = inner {
            self.push_fast_branch(
                AstKind::CallExpression(call),
                Node::CallExpression,
                fc,
                call.span,
            );
        } else if let Expression::ObjectExpression(obj) = inner {
            self.push_fast_branch(
                AstKind::ObjectExpression(obj),
                Node::ObjectExpression,
                fc,
                obj.span,
            );
        } else if let Expression::ArrayExpression(arr) = inner {
            self.push_fast_branch(
                AstKind::ArrayExpression(arr),
                Node::ArrayExpression,
                fc,
                arr.span,
            );
        } else {
            push_native(self, AstKind::from_expression(inner), field, len);
        }
    }

    /// Iteratively emit a `V8IntrinsicExpression` and any nested intrinsics via an explicit stack.
    fn push_v8_intrinsic(
        &mut self,
        root: &'ast V8IntrinsicExpression<'ast>,
        field: Field,
        len: Offset,
    ) {
        let mut stack: Vec<&'ast Argument<'ast>> = Vec::with_capacity(root.arguments.len());
        push_native(self, AstKind::IdentifierName(&root.name), field, len);
        stack.extend(root.arguments.iter().rev());
        while let Some(arg) = stack.pop() {
            match arg {
                Argument::SpreadElement(spread) => {
                    push_native(self, AstKind::SpreadElement(spread), field, len);
                }
                match_expression!(Argument) => {
                    let inner = arg.to_expression().without_parentheses();
                    if let Expression::V8IntrinsicExpression(nested) = inner {
                        push_native(self, AstKind::IdentifierName(&nested.name), field, len);
                        stack.extend(nested.arguments.iter().rev());
                    } else {
                        self.emit_direct_expr(inner, field, len);
                    }
                }
            }
        }
    }
}

/// Push an unwrapped `Expression` child.
#[inline]
pub(super) fn push_expr<'ast>(
    out: &mut ChildCollector<'_, 'ast>,
    expr: &'ast Expression<'ast>,
    field: Field,
    len: Offset,
) {
    if wants(out, field) == Flag::Lowered {
        return;
    }
    let inner = expr.without_parentheses();
    if let Expression::V8IntrinsicExpression(intr) = inner {
        out.push_v8_intrinsic(intr, field, len);
    } else {
        out.emit_direct_expr(inner, field, len);
    }
}

/// Push a call/new `Argument`.
pub(super) fn push_arg<'ast>(
    out: &mut ChildCollector<'_, 'ast>,
    arg: &'ast Argument<'ast>,
    field: Field,
    len: Offset,
) {
    match arg {
        Argument::SpreadElement(spread) => {
            push_native(out, AstKind::SpreadElement(spread), field, len);
        }
        match_expression!(Argument) => push_expr(out, arg.to_expression(), field, len),
    }
}

/// Push a `PropertyKey` child.
pub(super) fn push_prop_key<'ast>(
    out: &mut ChildCollector<'_, 'ast>,
    key: &'ast PropertyKey<'ast>,
    field: Field,
    len: Offset,
) {
    if wants(out, field) == Flag::Lowered {
        return;
    }
    let fc = FieldCode::from(field);
    match key {
        PropertyKey::StaticIdentifier(ident) => {
            out.push_fast_leaf(
                AstKind::IdentifierName(ident),
                Node::Identifier,
                fc,
                ident.span,
            );
        }
        PropertyKey::PrivateIdentifier(ident) => {
            out.push_fast_leaf(
                AstKind::PrivateIdentifier(ident),
                Node::PrivateIdentifier,
                fc,
                ident.span,
            );
        }
        match_expression!(PropertyKey) => push_expr(out, key.to_expression(), field, len),
    }
}
