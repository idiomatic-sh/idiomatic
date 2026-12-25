//! Direct O(k) `ESTree` child enumeration for JavaScript, JSX, and synthetic `ESTree` nodes.

use super::super::constants::{IMPORT_META, NEW_TARGET};
use super::super::schemas::{self, NodeFormSchema};
use super::super::types::{LexicalContext, OxcKind, OxcNode};
use super::ts_children::push_ts_decl_children;
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use core::cmp::Ordering;
use oxc_ast::ast::{
    Argument, ArrayAssignmentTarget, ArrayExpression, ArrayExpressionElement, ArrayPattern,
    ArrowFunctionExpression, AssignmentTarget, AssignmentTargetMaybeDefault,
    AssignmentTargetPattern, AssignmentTargetProperty, AssignmentTargetPropertyIdentifier,
    AssignmentTargetPropertyProperty, BindingPattern, BindingProperty, CatchClause, ChainElement,
    ChainExpression, Class, ClassBody, ClassElement, Declaration, Decorator, Directive,
    ExportDefaultDeclaration, ExportDefaultDeclarationKind, ExportNamedDeclaration,
    ExportSpecifier, Expression, ForStatement, ForStatementInit, ForStatementLeft, FormalParameter,
    FormalParameters, Function, ImportAttribute, ImportAttributeKey, ImportDeclaration,
    ImportDeclarationSpecifier, JSXAttribute, JSXAttributeItem, JSXAttributeName,
    JSXAttributeValue, JSXChild, JSXElement, JSXElementName, JSXExpression, JSXExpressionContainer,
    JSXFragment, JSXMemberExpression, JSXMemberExpressionObject, JSXOpeningElement,
    MemberExpression, ModuleDeclaration, ModuleExportName, ObjectAssignmentTarget,
    ObjectExpression, ObjectPattern, ObjectProperty, ObjectPropertyKind, PropertyKey,
    SimpleAssignmentTarget, Statement, SwitchCase, TSTypeParameterInstantiation, TemplateLiteral,
    VariableDeclaration, VariableDeclarator, WithClause,
};
use oxc_ast::{
    AstKind, match_assignment_target_pattern, match_declaration, match_expression,
    match_member_expression, match_module_declaration, match_simple_assignment_target,
};
use oxc_span::{GetSpan as _, Span};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::PreorderVisitor;
use ryo_language::walk::concepts::syntax_tree::schema::{
    FieldChild, NodeFacts, NodeInterest, OperatorTag, SiblingEdges, WalkDecision,
};
use ryo_language::{FieldCode, Flag, KindBits, Offset};

/// Parent-level lexical context propagation rule applied inline to emitted children.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ParentContext {
    Normal,
    JsxAttribute,
    TsImportType,
    ImportOptions,
}

#[inline]
const fn parent_context_of(node: OxcNode<'_>) -> ParentContext {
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

#[inline]
fn apply_parent_context(parent_ctx: ParentContext, child: &mut OxcNode<'_>) {
    match parent_ctx {
        ParentContext::Normal => {}
        ParentContext::JsxAttribute => {
            if let OxcKind::Native(AstKind::StringLiteral(_)) = child.kind {
                child.context = LexicalContext::JsxString;
            }
        }
        ParentContext::TsImportType => {
            if let OxcKind::Native(AstKind::ObjectExpression(_)) = child.kind {
                child.context = LexicalContext::ImportOptions;
            }
        }
        ParentContext::ImportOptions => {
            if let OxcKind::Native(AstKind::ObjectProperty(_)) = child.kind {
                child.context = LexicalContext::ImportOptions;
            } else if let OxcKind::Native(AstKind::IdentifierName(ident)) = child.kind
                && ident.name == "with"
            {
                child.context = LexicalContext::ImportOptions;
            }
        }
    }
}

/// Zero-overhead monomorphized child receiver (either `Vec` collection or direct zero-copy preorder walk).
pub(super) trait ChildSink<'ast> {
    fn accept(&mut self, node: OxcNode<'ast>);
    #[inline]
    fn interest(&self, _kind: KindBits) -> NodeInterest {
        NodeInterest::Visit
    }
    #[inline]
    fn halted(&self) -> bool {
        false
    }
}

struct VecSink<'a, 'ast>(&'a mut Vec<OxcNode<'ast>>);

impl<'ast> ChildSink<'ast> for VecSink<'_, 'ast> {
    #[inline]
    fn accept(&mut self, node: OxcNode<'ast>) {
        self.0.push(node);
    }
}

struct WalkSink<'a, 'ast, V> {
    len: Offset,
    visitor: &'a mut V,
    err: Option<WalkError>,
    _marker: core::marker::PhantomData<&'ast ()>,
}

impl<'ast, V: PreorderVisitor<OxcNode<'ast>>> ChildSink<'ast> for WalkSink<'_, 'ast, V> {
    #[inline]
    fn interest(&self, kind: KindBits) -> NodeInterest {
        self.visitor.interest(kind)
    }

    #[inline]
    fn halted(&self) -> bool {
        self.err.is_some()
    }

    #[inline(never)]
    fn accept(&mut self, child: OxcNode<'ast>) {
        if self.err.is_some() {
            return;
        }
        let kind_bits = syntax_types::kind_bits(Kind::Node(child.node));
        match self.visitor.interest(kind_bits) {
            NodeInterest::SkipSubtree => {}
            NodeInterest::DescendOnly => {
                if child.leaf == Flag::Lowered {
                    visit_children_sink::<_, false>(child, self.len, FieldCode::NO_FIELD, self);
                }
            }
            NodeInterest::Visit => {
                let facts = NodeFacts {
                    kind: kind_bits,
                    field: child.field,
                    tag: if child.tag_raw == u16::MAX {
                        OperatorTag::Absent
                    } else {
                        OperatorTag::Kind(KindBits(child.tag_raw))
                    },
                    span: child.span,
                };
                if child.leaf == Flag::Raised {
                    if let Err(e) = self.visitor.visit_leaf(child, facts) {
                        self.err = Some(e);
                    }
                    return;
                }
                match self.visitor.enter(child, facts) {
                    Ok(WalkDecision::Descend) => {
                        visit_children_sink::<_, false>(child, self.len, FieldCode::NO_FIELD, self);
                        self.visitor.leave(child);
                    }
                    Ok(WalkDecision::SkipSubtree) => {}
                    Err(e) => self.err = Some(e),
                }
            }
        }
    }
}

#[inline]
const fn list_sib_edges(idx: usize, len: usize, has_prev_before: bool) -> SiblingEdges {
    let no_prev = !has_prev_before && idx == 0;
    let no_next = idx + 1 == len;
    match (no_prev, no_next) {
        (true, true) => SiblingEdges::Neither,
        (true, false) => SiblingEdges::NoPrev,
        (false, true) => SiblingEdges::NoNext,
        (false, false) => SiblingEdges::Both,
    }
}

/// Zero-overhead monomorphized output sink for all-children vs single-field enumeration.
pub(super) struct ChildOut<'a, 'ast, S: ChildSink<'ast>, const FILTERED: bool> {
    sink: &'a mut S,
    wanted: FieldCode,
    parent_ctx: ParentContext,
    sib_edges: SiblingEdges,
    _marker: core::marker::PhantomData<&'ast ()>,
}

impl<'ast, S: ChildSink<'ast>, const FILTERED: bool> ChildOut<'_, 'ast, S, FILTERED> {
    /// Whether children occupying `field` should be materialized.
    #[inline]
    pub(super) fn wants(&self, field: Field) -> bool {
        !self.sink.halted() && (!FILTERED || FieldCode::from(field) == self.wanted)
    }

    /// Push one child if it passes the compile-time field filter.
    #[inline]
    pub(super) fn push(&mut self, mut node: OxcNode<'ast>) {
        if !FILTERED || node.field == self.wanted {
            if self.parent_ctx != ParentContext::Normal {
                apply_parent_context(self.parent_ctx, &mut node);
            }
            node.sib_edges = self.sib_edges;
            self.sink.accept(node);
        }
    }
}

#[inline]
const fn is_native_leaf(kind: AstKind<'_>) -> Flag {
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

/// Push one native `AstKind` child with its exact `ESTree` field and span.
#[inline]
pub(super) fn push_native<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    kind: AstKind<'ast>,
    field: Field,
    len: Offset,
) {
    if !out.wants(field) {
        return;
    }
    let NodeFormSchema::Emit(node) = schemas::map_node_kind(kind) else {
        return;
    };
    if !FILTERED
        && out.sink.interest(syntax_types::kind_bits(Kind::Node(node)))
            == NodeInterest::SkipSubtree
    {
        return;
    }
    let mut span = kind.span();
    if let AstKind::TemplateElement(elem) = kind {
        span.start = span.start.saturating_sub(1);
        span.end = (span.end + if elem.tail { 1 } else { 2 }).min(u32::from(len));
    }
    let oxc_kind = OxcKind::Native(kind);
    let tag_raw = match schemas::operator_tag(node, oxc_kind) {
        OperatorTag::Absent => u16::MAX,
        OperatorTag::Kind(bits) => {
            u16::from(bits)
        }
    };
    out.push(OxcNode {
        kind: oxc_kind,
        node,
        field: FieldCode::from(field),
        span: schemas::byte_span(span),
        tag_raw,
        context: LexicalContext::Normal,
        leaf: is_native_leaf(kind),
                sib_edges: SiblingEdges::Both,
    });
}

/// Push an optional native child if present.
#[inline]
pub(super) fn push_opt_native<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    kind: Option<AstKind<'ast>>,
    field: Field,
    len: Offset,
) {
    if let Some(item) = kind {
        push_native(out, item, field, len);
    }
}

/// Push one `JSXIdentifier` override child.
#[inline]
fn push_jsx_ident<'ast, S: ChildSink<'ast>, const FILTERED: bool>(out: &mut ChildOut<'_, 'ast, S, FILTERED>, kind: AstKind<'ast>, field: Field) {
    out.push(OxcNode {
        kind: OxcKind::Native(kind),
        node: Node::JSXIdentifier,
        field: FieldCode::from(field),
        span: schemas::byte_span(kind.span()),
        tag_raw: u16::MAX,
        context: LexicalContext::JsxName,
        leaf: is_native_leaf(kind),
                sib_edges: SiblingEdges::Both,
    });
}

/// Push a synthetic `Identifier` child (`import`/`meta`, `new`/`target`, or `global`).
#[inline]
pub(super) fn push_synth<'ast, S: ChildSink<'ast>, const FILTERED: bool>(out: &mut ChildOut<'_, 'ast, S, FILTERED>, span: Span, field: Field) {
    out.push(OxcNode {
        kind: OxcKind::SyntheticIdentifier(span),
        node: Node::Identifier,
        field: FieldCode::from(field),
        span: schemas::byte_span(span),
        tag_raw: u16::MAX,
        context: LexicalContext::Normal,
        leaf: Flag::Raised,
                sib_edges: SiblingEdges::Both,
    });
}

/// Push the two synthetic identifiers of `import.meta` or `new.target`.
fn push_meta<'ast, S: ChildSink<'ast>, const FILTERED: bool>(out: &mut ChildOut<'_, 'ast, S, FILTERED>, span: Span, words: [&str; 2]) {
    let first = u32::try_from(words[0].len()).unwrap_or(0);
    let last = u32::try_from(words[1].len()).unwrap_or(0);
    push_synth(out, Span::new(span.start, span.start + first), Field::Meta);
    push_synth(out, Span::new(span.end - last, span.end), Field::Property);
}

/// Source-order comparison (wider span first on tie).
#[inline]
fn source_order(left: Span, right: Span) -> Ordering {
    left.start
        .cmp(&right.start)
        .then_with(|| right.end.cmp(&left.end))
}

/// Push an unwrapped `Expression` child.
#[inline]
pub(super) fn push_expr<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    expr: &'ast Expression<'ast>,
    field: Field,
    len: Offset,
) {
    if !out.wants(field) {
        return;
    }
    let inner = expr.without_parentheses();
    let fc = FieldCode::from(field);
    match inner {
        Expression::Identifier(id) => {
            out.push(OxcNode {
                kind: OxcKind::Native(AstKind::IdentifierReference(id)),
                node: Node::Identifier,
                field: fc,
                span: schemas::byte_span(id.span),
                tag_raw: u16::MAX,
                context: LexicalContext::Normal,
                leaf: Flag::Raised,
                sib_edges: SiblingEdges::Both,
            });
            return;
        }
        Expression::StringLiteral(lit) => {
            out.push(OxcNode {
                kind: OxcKind::Native(AstKind::StringLiteral(lit)),
                node: Node::Literal,
                field: fc,
                span: schemas::byte_span(lit.span),
                tag_raw: u16::MAX,
                context: LexicalContext::Normal,
                leaf: Flag::Raised,
                sib_edges: SiblingEdges::Both,
            });
            return;
        }
        Expression::NumericLiteral(lit) => {
            out.push(OxcNode {
                kind: OxcKind::Native(AstKind::NumericLiteral(lit)),
                node: Node::Literal,
                field: fc,
                span: schemas::byte_span(lit.span),
                tag_raw: u16::MAX,
                context: LexicalContext::Normal,
                leaf: Flag::Raised,
                sib_edges: SiblingEdges::Both,
            });
            return;
        }
        Expression::BooleanLiteral(lit) => {
            out.push(OxcNode {
                kind: OxcKind::Native(AstKind::BooleanLiteral(lit)),
                node: Node::Literal,
                field: fc,
                span: schemas::byte_span(lit.span),
                tag_raw: u16::MAX,
                context: LexicalContext::Normal,
                leaf: Flag::Raised,
                sib_edges: SiblingEdges::Both,
            });
            return;
        }
        Expression::NullLiteral(lit) => {
            out.push(OxcNode {
                kind: OxcKind::Native(AstKind::NullLiteral(lit)),
                node: Node::Literal,
                field: fc,
                span: schemas::byte_span(lit.span),
                tag_raw: u16::MAX,
                context: LexicalContext::Normal,
                leaf: Flag::Raised,
                sib_edges: SiblingEdges::Both,
            });
            return;
        }
        Expression::ThisExpression(e) => {
            out.push(OxcNode {
                kind: OxcKind::Native(AstKind::ThisExpression(e)),
                node: Node::ThisExpression,
                field: fc,
                span: schemas::byte_span(e.span),
                tag_raw: u16::MAX,
                context: LexicalContext::Normal,
                leaf: Flag::Raised,
                sib_edges: SiblingEdges::Both,
            });
            return;
        }
        Expression::StaticMemberExpression(m) => {
            out.push(OxcNode {
                kind: OxcKind::Native(AstKind::StaticMemberExpression(m)),
                node: Node::MemberExpression,
                field: fc,
                span: schemas::byte_span(m.span),
                tag_raw: u16::MAX,
                context: LexicalContext::Normal,
                leaf: Flag::Lowered,
                sib_edges: SiblingEdges::Both,
            });
            return;
        }
        Expression::CallExpression(c) => {
            out.push(OxcNode {
                kind: OxcKind::Native(AstKind::CallExpression(c)),
                node: Node::CallExpression,
                field: fc,
                span: schemas::byte_span(c.span),
                tag_raw: u16::MAX,
                context: LexicalContext::Normal,
                leaf: Flag::Lowered,
                sib_edges: SiblingEdges::Both,
            });
            return;
        }
        Expression::ObjectExpression(o) => {
            out.push(OxcNode {
                kind: OxcKind::Native(AstKind::ObjectExpression(o)),
                node: Node::ObjectExpression,
                field: fc,
                span: schemas::byte_span(o.span),
                tag_raw: u16::MAX,
                context: LexicalContext::Normal,
                leaf: Flag::Lowered,
                sib_edges: SiblingEdges::Both,
            });
            return;
        }
        Expression::ArrayExpression(a) => {
            out.push(OxcNode {
                kind: OxcKind::Native(AstKind::ArrayExpression(a)),
                node: Node::ArrayExpression,
                field: fc,
                span: schemas::byte_span(a.span),
                tag_raw: u16::MAX,
                context: LexicalContext::Normal,
                leaf: Flag::Lowered,
                sib_edges: SiblingEdges::Both,
            });
            return;
        }
        Expression::V8IntrinsicExpression(intr) => {
            push_native(out, AstKind::IdentifierName(&intr.name), field, len);
            for arg in &intr.arguments {
                push_arg(out, arg, field, len);
            }
            return;
        }
        _ => {}
    }
    push_native(out, AstKind::from_expression(inner), field, len);
}

/// Push an optional expression child if present.
#[inline]
pub(super) fn push_opt_expr<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    expr: Option<&'ast Expression<'ast>>,
    field: Field,
    len: Offset,
) {
    if let Some(item) = expr {
        push_expr(out, item, field, len);
    }
}

/// Push a call/new `Argument`.
fn push_arg<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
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
pub(super) fn push_prop_key<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    key: &'ast PropertyKey<'ast>,
    field: Field,
    len: Offset,
) {
    match key {
        PropertyKey::StaticIdentifier(ident) => {
            push_native(out, AstKind::IdentifierName(ident), field, len);
        }
        PropertyKey::PrivateIdentifier(ident) => {
            push_native(out, AstKind::PrivateIdentifier(ident), field, len);
        }
        match_expression!(PropertyKey) => push_expr(out, key.to_expression(), field, len),
    }
}

/// Push a `MemberExpression` child.
fn push_member<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    member: &'ast MemberExpression<'ast>,
    field: Field,
    len: Offset,
) {
    let kind = match member {
        MemberExpression::ComputedMemberExpression(comp) => AstKind::ComputedMemberExpression(comp),
        MemberExpression::StaticMemberExpression(stat) => AstKind::StaticMemberExpression(stat),
        MemberExpression::PrivateFieldExpression(priv_f) => AstKind::PrivateFieldExpression(priv_f),
    };
    push_native(out, kind, field, len);
}

/// Push a `SimpleAssignmentTarget` child.
fn push_simple_target<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    target: &'ast SimpleAssignmentTarget<'ast>,
    field: Field,
    len: Offset,
) {
    match target {
        SimpleAssignmentTarget::AssignmentTargetIdentifier(ident) => {
            push_native(out, AstKind::IdentifierReference(ident), field, len);
        }
        SimpleAssignmentTarget::TSAsExpression(expr) => {
            push_native(out, AstKind::TSAsExpression(expr), field, len);
        }
        SimpleAssignmentTarget::TSSatisfiesExpression(expr) => {
            push_native(out, AstKind::TSSatisfiesExpression(expr), field, len);
        }
        SimpleAssignmentTarget::TSNonNullExpression(expr) => {
            push_native(out, AstKind::TSNonNullExpression(expr), field, len);
        }
        SimpleAssignmentTarget::TSTypeAssertion(expr) => {
            push_native(out, AstKind::TSTypeAssertion(expr), field, len);
        }
        match_member_expression!(SimpleAssignmentTarget) => {
            push_member(out, target.to_member_expression(), field, len);
        }
    }
}

/// Push an `AssignmentTarget` child.
fn push_target<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    target: &'ast AssignmentTarget<'ast>,
    field: Field,
    len: Offset,
) {
    match target {
        match_simple_assignment_target!(AssignmentTarget) => {
            push_simple_target(out, target.to_simple_assignment_target(), field, len);
        }
        match_assignment_target_pattern!(AssignmentTarget) => {
            match target.to_assignment_target_pattern() {
                AssignmentTargetPattern::ArrayAssignmentTarget(arr) => {
                    push_native(out, AstKind::ArrayAssignmentTarget(arr), field, len);
                }
                AssignmentTargetPattern::ObjectAssignmentTarget(obj) => {
                    push_native(out, AstKind::ObjectAssignmentTarget(obj), field, len);
                }
            }
        }
    }
}

/// Push an `AssignmentTargetMaybeDefault` child.
fn push_target_default<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    target: &'ast AssignmentTargetMaybeDefault<'ast>,
    field: Field,
    len: Offset,
) {
    if let AssignmentTargetMaybeDefault::AssignmentTargetWithDefault(with_def) = target {
        push_native(
            out,
            AstKind::AssignmentTargetWithDefault(with_def),
            field,
            len,
        );
    } else if let Some(inner) = target.as_assignment_target() {
        push_target(out, inner, field, len);
    } else {
        // Exhausted `AssignmentTargetMaybeDefault` variants.
    }
}

/// Convert a `BindingPattern` to its direct `AstKind`.
pub(in super::super) fn binding_kind<'ast>(pattern: &'ast BindingPattern<'ast>) -> AstKind<'ast> {
    match pattern {
        BindingPattern::BindingIdentifier(ident) => AstKind::BindingIdentifier(ident),
        BindingPattern::ObjectPattern(obj) => AstKind::ObjectPattern(obj),
        BindingPattern::ArrayPattern(arr) => AstKind::ArrayPattern(arr),
        BindingPattern::AssignmentPattern(assign) => AstKind::AssignmentPattern(assign),
    }
}

/// Push an `ESTree` binding node carrying optional decorators and type annotation.
fn push_binding<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    inner: AstKind<'ast>,
    annotated: Option<OxcKind<'ast>>,
    end_override: Offset,
    field: Field,
) {
    let NodeFormSchema::Emit(node) = schemas::map_node_kind(inner) else {
        return;
    };
    let mut span = inner.span();
    let override_end = u32::from(end_override);
    if override_end > span.end {
        span.end = override_end;
    }
    let leaf = if annotated.is_some() {
        Flag::Lowered
    } else {
        is_native_leaf(inner)
    };
    let kind = annotated.unwrap_or(OxcKind::Native(inner));
    out.push(OxcNode {
        kind,
        node,
        field: FieldCode::from(field),
        span: schemas::byte_span(span),
        tag_raw: u16::MAX,
        context: LexicalContext::Normal,
        leaf,
        sib_edges: SiblingEdges::Both,
    });
}

/// Push the inner binding or `AssignmentPattern` of a `FormalParameter`.
fn push_param_inner<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    param: &'ast FormalParameter<'ast>,
    field: Field,
    with_decorators: bool,
) {
    if let Some(init) = &param.initializer {
        let span = Span::new(param.pattern.span().start, init.span().end);
        out.push(OxcNode {
            kind: OxcKind::ParameterDefault(param),
            node: Node::AssignmentPattern,
            field: FieldCode::from(field),
            span: schemas::byte_span(span),
            tag_raw: u16::MAX,
            context: LexicalContext::Normal,
            leaf: Flag::Lowered,
                sib_edges: SiblingEdges::Both,
        });
        return;
    }
    let has_dec = with_decorators && !param.decorators.is_empty();
    let annotated = if has_dec {
        Some(OxcKind::AnnotatedParam(param))
    } else if param.type_annotation.is_some() {
        Some(OxcKind::AnnotatedParamBare(param))
    } else {
        None
    };
    let end = param
        .type_annotation
        .as_ref()
        .map(|ty| ty.span.end)
        .or_else(|| param.optional.then_some(param.pattern.span().end + 1))
        .unwrap_or(0);
    push_binding(out, binding_kind(&param.pattern), annotated, end.into(), field);
}

/// Push formal parameters and rest parameter in `ESTree` shape.
pub(super) fn push_params<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    params: &'ast FormalParameters<'ast>,
    field: Field,
) {
    if !out.wants(field) {
        return;
    }
    for param in &params.items {
        if param.accessibility.is_some() || param.readonly || param.r#override {
            out.push(OxcNode {
                kind: OxcKind::ParameterProperty(param),
                node: Node::TSParameterProperty,
                field: FieldCode::from(field),
                span: schemas::byte_span(param.span),
                tag_raw: u16::MAX,
                context: LexicalContext::Normal,
                leaf: Flag::Lowered,
                sib_edges: SiblingEdges::Both,
            });
        } else {
            push_param_inner(out, param, field, true);
        }
    }
    if let Some(rest) = &params.rest {
        let annotated = (!rest.decorators.is_empty() || rest.type_annotation.is_some())
            .then_some(OxcKind::AnnotatedRest(rest));
        let end = rest.type_annotation.as_ref().map_or(0, |ty| ty.span.end);
        push_binding(
            out,
            AstKind::BindingRestElement(&rest.rest),
            annotated,
            end.into(),
            field,
        );
    }
}

/// Push a `Declaration` child.
fn push_decl<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    decl: &'ast Declaration<'ast>,
    field: Field,
    len: Offset,
) {
    let kind = match decl {
        Declaration::VariableDeclaration(item) => AstKind::VariableDeclaration(item),
        Declaration::FunctionDeclaration(item) => AstKind::Function(item),
        Declaration::ClassDeclaration(item) => AstKind::Class(item),
        Declaration::TSTypeAliasDeclaration(item) => AstKind::TSTypeAliasDeclaration(item),
        Declaration::TSInterfaceDeclaration(item) => AstKind::TSInterfaceDeclaration(item),
        Declaration::TSEnumDeclaration(item) => AstKind::TSEnumDeclaration(item),
        Declaration::TSModuleDeclaration(item) => AstKind::TSModuleDeclaration(item),
        Declaration::TSGlobalDeclaration(item) => AstKind::TSGlobalDeclaration(item),
        Declaration::TSImportEqualsDeclaration(item) => AstKind::TSImportEqualsDeclaration(item),
    };
    push_native(out, kind, field, len);
}

/// Push a `ModuleDeclaration` child.
fn push_mod_decl<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    decl: &'ast ModuleDeclaration<'ast>,
    field: Field,
    len: Offset,
) {
    let kind = match decl {
        ModuleDeclaration::ImportDeclaration(item) => AstKind::ImportDeclaration(item),
        ModuleDeclaration::ExportAllDeclaration(item) => AstKind::ExportAllDeclaration(item),
        ModuleDeclaration::ExportDefaultDeclaration(item) => {
            AstKind::ExportDefaultDeclaration(item)
        }
        ModuleDeclaration::ExportNamedDeclaration(item) => AstKind::ExportNamedDeclaration(item),
        ModuleDeclaration::TSExportAssignment(item) => AstKind::TSExportAssignment(item),
        ModuleDeclaration::TSNamespaceExportDeclaration(item) => {
            AstKind::TSNamespaceExportDeclaration(item)
        }
    };
    push_native(out, kind, field, len);
}

/// Push a `Statement` child.
pub(super) fn push_stmt<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    stmt: &'ast Statement<'ast>,
    field: Field,
    len: Offset,
) {
    match stmt {
        Statement::BlockStatement(item) => {
            push_native(out, AstKind::BlockStatement(item), field, len);
        }
        Statement::BreakStatement(item) => {
            push_native(out, AstKind::BreakStatement(item), field, len);
        }
        Statement::ContinueStatement(item) => {
            push_native(out, AstKind::ContinueStatement(item), field, len);
        }
        Statement::DebuggerStatement(item) => {
            push_native(out, AstKind::DebuggerStatement(item), field, len);
        }
        Statement::DoWhileStatement(item) => {
            push_native(out, AstKind::DoWhileStatement(item), field, len);
        }
        Statement::EmptyStatement(item) => {
            push_native(out, AstKind::EmptyStatement(item), field, len);
        }
        Statement::ExpressionStatement(item) => {
            push_native(out, AstKind::ExpressionStatement(item), field, len);
        }
        Statement::ForInStatement(item) => {
            push_native(out, AstKind::ForInStatement(item), field, len);
        }
        Statement::ForOfStatement(item) => {
            push_native(out, AstKind::ForOfStatement(item), field, len);
        }
        Statement::ForStatement(item) => {
            push_native(out, AstKind::ForStatement(item), field, len);
        }
        Statement::IfStatement(item) => push_native(out, AstKind::IfStatement(item), field, len),
        Statement::LabeledStatement(item) => {
            push_native(out, AstKind::LabeledStatement(item), field, len);
        }
        Statement::ReturnStatement(item) => {
            push_native(out, AstKind::ReturnStatement(item), field, len);
        }
        Statement::SwitchStatement(item) => {
            push_native(out, AstKind::SwitchStatement(item), field, len);
        }
        Statement::ThrowStatement(item) => {
            push_native(out, AstKind::ThrowStatement(item), field, len);
        }
        Statement::TryStatement(item) => {
            push_native(out, AstKind::TryStatement(item), field, len);
        }
        Statement::WhileStatement(item) => {
            push_native(out, AstKind::WhileStatement(item), field, len);
        }
        Statement::WithStatement(item) => {
            push_native(out, AstKind::WithStatement(item), field, len);
        }
        match_declaration!(Statement) => push_decl(out, stmt.to_declaration(), field, len),
        match_module_declaration!(Statement) => {
            push_mod_decl(out, stmt.to_module_declaration(), field, len);
        }
    }
}

/// Push an optional statement child if present.
#[inline]
fn push_opt_stmt<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    stmt: Option<&'ast Statement<'ast>>,
    field: Field,
    len: Offset,
) {
    if let Some(item) = stmt {
        push_stmt(out, item, field, len);
    }
}

/// Push a slice of directives and statements in `Field::Body`.
pub(super) fn push_body_stmts<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    directives: &'ast [Directive<'ast>],
    stmts: &'ast [Statement<'ast>],
    len: Offset,
) {
    if !out.wants(Field::Body) {
        return;
    }
    let total = directives.len() + stmts.len();
    for (i, dir) in directives.iter().enumerate() {
        out.sib_edges = list_sib_edges(i, total, false);
        push_native(out, AstKind::Directive(dir), Field::Body, len);
    }
    let base = directives.len();
    for (i, stmt) in stmts.iter().enumerate() {
        out.sib_edges = list_sib_edges(base + i, total, false);
        push_stmt(out, stmt, Field::Body, len);
    }
    out.sib_edges = SiblingEdges::Both;
}

/// Push decorators in `Field::Decorators`.
fn push_decorators<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    decorators: &'ast [Decorator<'ast>],
    len: Offset,
) {
    if !out.wants(Field::Decorators) {
        return;
    }
    for dec in decorators {
        push_native(out, AstKind::Decorator(dec), Field::Decorators, len);
    }
}

/// Push `WithClause` attributes in `Field::Attributes`.
fn push_with_clause<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    clause: Option<&'ast WithClause<'ast>>,
    len: Offset,
) {
    if let Some(inner) = clause {
        for attr in &inner.with_entries {
            push_native(out, AstKind::ImportAttribute(attr), Field::Attributes, len);
        }
    }
}

/// Push a `ModuleExportName` child.
fn push_export_name<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    name: &'ast ModuleExportName<'ast>,
    field: Field,
    len: Offset,
) {
    let kind = match name {
        ModuleExportName::IdentifierName(item) => AstKind::IdentifierName(item),
        ModuleExportName::IdentifierReference(item) => AstKind::IdentifierReference(item),
        ModuleExportName::StringLiteral(item) => AstKind::StringLiteral(item),
    };
    push_native(out, kind, field, len);
}

/// Push a `JSXElementName` child.
fn push_jsx_name<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    name: &'ast JSXElementName<'ast>,
    field: Field,
    len: Offset,
) {
    match name {
        JSXElementName::Identifier(item) => {
            push_jsx_ident(out, AstKind::JSXIdentifier(item), field);
        }
        JSXElementName::IdentifierReference(item) => {
            push_jsx_ident(out, AstKind::IdentifierReference(item), field);
        }
        JSXElementName::NamespacedName(item) => {
            push_native(out, AstKind::JSXNamespacedName(item), field, len);
        }
        JSXElementName::MemberExpression(item) => {
            push_native(out, AstKind::JSXMemberExpression(item), field, len);
        }
        JSXElementName::ThisExpression(item) => {
            push_native(out, AstKind::ThisExpression(item), field, len);
        }
    }
}

/// Push a `JSXChild` child.
fn push_jsx_child<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    child: &'ast JSXChild<'ast>,
    field: Field,
    len: Offset,
) {
    let kind = match child {
        JSXChild::Text(item) => AstKind::JSXText(item),
        JSXChild::Element(item) => AstKind::JSXElement(item),
        JSXChild::Fragment(item) => AstKind::JSXFragment(item),
        JSXChild::ExpressionContainer(item) => AstKind::JSXExpressionContainer(item),
        JSXChild::Spread(item) => AstKind::JSXSpreadChild(item),
    };
    push_native(out, kind, field, len);
}

/// Push the left side of a `for-in` or `for-of` loop.
fn push_for_left<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    left: &'ast ForStatementLeft<'ast>,
    len: Offset,
) {
    if let ForStatementLeft::VariableDeclaration(decl) = left {
        push_native(out, AstKind::VariableDeclaration(decl), Field::Left, len);
    } else if let Some(target) = left.as_assignment_target() {
        push_target(out, target, Field::Left, len);
    } else {
        // Exhausted `ForStatementLeft` variants.
    }
}

/// Push children of a `ForStatement`.
fn push_for_stmt<'ast, S: ChildSink<'ast>, const FILTERED: bool>(out: &mut ChildOut<'_, 'ast, S, FILTERED>, stmt: &'ast ForStatement<'ast>, len: Offset) {
    if let Some(init) = &stmt.init {
        match init {
            ForStatementInit::VariableDeclaration(decl) => {
                push_native(out, AstKind::VariableDeclaration(decl), Field::Init, len);
            }
            match_expression!(ForStatementInit) => {
                push_expr(out, init.to_expression(), Field::Init, len);
            }
        }
    }
    push_opt_expr(out, stmt.test.as_ref(), Field::Test, len);
    push_opt_expr(out, stmt.update.as_ref(), Field::Update, len);
    push_stmt(out, &stmt.body, Field::Body, len);
}

/// Push children of a `CatchClause`.
fn push_catch_clause<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    clause: &'ast CatchClause<'ast>,
    len: Offset,
) {
    if let Some(param) = &clause.param {
        let annotated = param
            .type_annotation
            .is_some()
            .then_some(OxcKind::AnnotatedCatch(param));
        let end = param.type_annotation.as_ref().map_or(0, |ty| ty.span.end);
        push_binding(
            out,
            binding_kind(&param.pattern),
            annotated,
            end.into(),
            Field::Param,
        );
    }
    push_native(out, AstKind::BlockStatement(&clause.body), Field::Body, len);
}

/// Push children of an `ArrayExpression`.
fn push_array_expr<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    arr: &'ast ArrayExpression<'ast>,
    len: Offset,
) {
    for elem in &arr.elements {
        match elem {
            ArrayExpressionElement::SpreadElement(spread) => {
                push_native(out, AstKind::SpreadElement(spread), Field::Elements, len);
            }
            ArrayExpressionElement::Elision(_) => {}
            match_expression!(ArrayExpressionElement) => {
                push_expr(out, elem.to_expression(), Field::Elements, len);
            }
        }
    }
}

/// Push children of an `ObjectExpression`.
fn push_object_expr<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    obj: &'ast ObjectExpression<'ast>,
    len: Offset,
) {
    let total = obj.properties.len();
    for (i, prop) in obj.properties.iter().enumerate() {
        out.sib_edges = list_sib_edges(i, total, false);
        match prop {
            ObjectPropertyKind::ObjectProperty(obj_prop) => {
                push_native(
                    out,
                    AstKind::ObjectProperty(obj_prop),
                    Field::Properties,
                    len,
                );
            }
            ObjectPropertyKind::SpreadProperty(spread) => {
                push_native(out, AstKind::SpreadElement(spread), Field::Properties, len);
            }
        }
    }
    out.sib_edges = SiblingEdges::Both;
}

/// Push key/value pair in source order.
fn push_object_prop<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    prop: &'ast ObjectProperty<'ast>,
    len: Offset,
) {
    if source_order(prop.value.span(), prop.key.span()) == Ordering::Less {
        push_expr(out, &prop.value, Field::Value, len);
        push_prop_key(out, &prop.key, Field::Key, len);
    } else {
        push_prop_key(out, &prop.key, Field::Key, len);
        push_expr(out, &prop.value, Field::Value, len);
    }
}

/// Push interleaved template quasis and expressions.
fn push_template_lit<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    tpl: &'ast TemplateLiteral<'ast>,
    len: Offset,
) {
    let mut exprs = tpl.expressions.iter();
    for quasi in &tpl.quasis {
        push_native(out, AstKind::TemplateElement(quasi), Field::Quasis, len);
        push_opt_expr(out, exprs.next(), Field::Expressions, len);
    }
}

/// Push callee, type arguments, and call/new arguments.
fn push_invocation<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    callee: &'ast Expression<'ast>,
    type_args: Option<&'ast TSTypeParameterInstantiation<'ast>>,
    args: &'ast [Argument<'ast>],
    len: Offset,
) {
    push_expr(out, callee, Field::Callee, len);
    push_opt_native(
        out,
        type_args.map(AstKind::TSTypeParameterInstantiation),
        Field::TypeArguments,
        len,
    );
    if out.wants(Field::Arguments) {
        for arg in args {
            push_arg(out, arg, Field::Arguments, len);
        }
    }
}

/// Push children of a `ChainExpression`.
fn push_chain_expr<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    chain: &'ast ChainExpression<'ast>,
    len: Offset,
) {
    match &chain.expression {
        ChainElement::CallExpression(call) => {
            push_native(out, AstKind::CallExpression(call), Field::Expression, len);
        }
        ChainElement::TSNonNullExpression(non_null) => {
            push_native(
                out,
                AstKind::TSNonNullExpression(non_null),
                Field::Expression,
                len,
            );
        }
        match_member_expression!(ChainElement) => {
            push_member(
                out,
                chain.expression.to_member_expression(),
                Field::Expression,
                len,
            );
        }
    }
}

/// Push children of an `ArrowFunctionExpression`.
fn push_arrow_fn<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    func: &'ast ArrowFunctionExpression<'ast>,
    len: Offset,
) {
    push_opt_native(
        out,
        func.type_parameters
            .as_deref()
            .map(AstKind::TSTypeParameterDeclaration),
        Field::TypeParameters,
        len,
    );
    push_params(out, &func.params, Field::Params);
    push_opt_native(
        out,
        func.return_type.as_deref().map(AstKind::TSTypeAnnotation),
        Field::ReturnType,
        len,
    );
    if let Some(expr) = func.get_expression() {
        push_expr(out, expr, Field::Body, len);
    } else {
        push_native(out, AstKind::FunctionBody(&func.body), Field::Body, len);
    }
}

/// Push children of a `Function`.
fn push_function<'ast, S: ChildSink<'ast>, const FILTERED: bool>(out: &mut ChildOut<'_, 'ast, S, FILTERED>, func: &'ast Function<'ast>, len: Offset) {
    push_opt_native(
        out,
        func.id.as_ref().map(AstKind::BindingIdentifier),
        Field::Id,
        len,
    );
    push_opt_native(
        out,
        func.type_parameters
            .as_deref()
            .map(AstKind::TSTypeParameterDeclaration),
        Field::TypeParameters,
        len,
    );
    push_opt_native(
        out,
        func.this_param.as_deref().map(AstKind::TSThisParameter),
        Field::Params,
        len,
    );
    push_params(out, &func.params, Field::Params);
    push_opt_native(
        out,
        func.return_type.as_deref().map(AstKind::TSTypeAnnotation),
        Field::ReturnType,
        len,
    );
    push_opt_native(
        out,
        func.body.as_deref().map(AstKind::FunctionBody),
        Field::Body,
        len,
    );
}

/// Push children of a `Class`.
fn push_class<'ast, S: ChildSink<'ast>, const FILTERED: bool>(out: &mut ChildOut<'_, 'ast, S, FILTERED>, class: &'ast Class<'ast>, len: Offset) {
    push_decorators(out, &class.decorators, len);
    push_opt_native(
        out,
        class.id.as_ref().map(AstKind::BindingIdentifier),
        Field::Id,
        len,
    );
    push_opt_native(
        out,
        class
            .type_parameters
            .as_deref()
            .map(AstKind::TSTypeParameterDeclaration),
        Field::TypeParameters,
        len,
    );
    push_opt_expr(out, class.super_class.as_ref(), Field::SuperClass, len);
    push_opt_native(
        out,
        class
            .super_type_arguments
            .as_deref()
            .map(AstKind::TSTypeParameterInstantiation),
        Field::SuperTypeArguments,
        len,
    );
    for imp in &class.implements {
        push_native(out, AstKind::TSClassImplements(imp), Field::Implements, len);
    }
    push_native(out, AstKind::ClassBody(&class.body), Field::Body, len);
}

/// Push children of a `ClassBody`.
fn push_class_body<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    body: &'ast ClassBody<'ast>,
    len: Offset,
) {
    if !out.wants(Field::Body) {
        return;
    }
    let total = body.body.len();
    for (i, elem) in body.body.iter().enumerate() {
        out.sib_edges = list_sib_edges(i, total, false);
        let child = match elem {
            ClassElement::StaticBlock(item) => AstKind::StaticBlock(item),
            ClassElement::MethodDefinition(item) => AstKind::MethodDefinition(item),
            ClassElement::PropertyDefinition(item) => AstKind::PropertyDefinition(item),
            ClassElement::AccessorProperty(item) => AstKind::AccessorProperty(item),
            ClassElement::TSIndexSignature(item) => AstKind::TSIndexSignature(item),
        };
        push_native(out, child, Field::Body, len);
    }
    out.sib_edges = SiblingEdges::Both;
}

/// Push children of an `ImportDeclaration`.
fn push_import_decl<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    decl: &'ast ImportDeclaration<'ast>,
    len: Offset,
) {
    if let Some(specs) = &decl.specifiers {
        for spec in specs {
            let child = match spec {
                ImportDeclarationSpecifier::ImportSpecifier(item) => AstKind::ImportSpecifier(item),
                ImportDeclarationSpecifier::ImportDefaultSpecifier(item) => {
                    AstKind::ImportDefaultSpecifier(item)
                }
                ImportDeclarationSpecifier::ImportNamespaceSpecifier(item) => {
                    AstKind::ImportNamespaceSpecifier(item)
                }
            };
            push_native(out, child, Field::Specifiers, len);
        }
    }
    push_native(
        out,
        AstKind::StringLiteral(&decl.source),
        Field::Source,
        len,
    );
    push_with_clause(out, decl.with_clause.as_deref(), len);
}

/// Push children of an `ExportDefaultDeclaration`.
fn push_export_default<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    decl: &'ast ExportDefaultDeclaration<'ast>,
    len: Offset,
) {
    match &decl.declaration {
        ExportDefaultDeclarationKind::FunctionDeclaration(item) => {
            push_native(out, AstKind::Function(item), Field::Declaration, len);
        }
        ExportDefaultDeclarationKind::ClassDeclaration(item) => {
            push_native(out, AstKind::Class(item), Field::Declaration, len);
        }
        ExportDefaultDeclarationKind::TSInterfaceDeclaration(item) => {
            push_native(
                out,
                AstKind::TSInterfaceDeclaration(item),
                Field::Declaration,
                len,
            );
        }
        match_expression!(ExportDefaultDeclarationKind) => {
            push_expr(
                out,
                decl.declaration.to_expression(),
                Field::Declaration,
                len,
            );
        }
    }
}

/// Push children of an `ExportNamedDeclaration`.
fn push_export_named<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    decl: &'ast ExportNamedDeclaration<'ast>,
    len: Offset,
) {
    if let Some(inner) = &decl.declaration {
        push_decl(out, inner, Field::Declaration, len);
    }
    for spec in &decl.specifiers {
        push_native(out, AstKind::ExportSpecifier(spec), Field::Specifiers, len);
    }
    push_opt_native(
        out,
        decl.source.as_ref().map(AstKind::StringLiteral),
        Field::Source,
        len,
    );
    push_with_clause(out, decl.with_clause.as_deref(), len);
}

/// Push children of `ExportSpecifier` in source order.
fn push_export_spec<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    spec: &'ast ExportSpecifier<'ast>,
    len: Offset,
) {
    if spec.local.span().start == spec.exported.span().start {
        push_export_name(out, &spec.local, Field::Exported, len);
        push_export_name(out, &spec.exported, Field::Local, len);
    } else {
        push_export_name(out, &spec.local, Field::Local, len);
        push_export_name(out, &spec.exported, Field::Exported, len);
    }
}

/// Push `ESTree` children of shorthand destructuring `({ x } = obj)` or `({ x = 1 } = obj)`.
fn push_assign_ident_prop<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    prop: &'ast AssignmentTargetPropertyIdentifier<'ast>,
    len: Offset,
) {
    // Property key is a non-binding identifier; only the value holds the writable reference.
    out.push(OxcNode {
        kind: OxcKind::SyntheticIdentifier(prop.binding.span),
        node: Node::Identifier,
        field: FieldCode::from(Field::Key),
        span: schemas::byte_span(prop.binding.span),
        tag_raw: u16::MAX,
        context: LexicalContext::Normal,
        leaf: Flag::Raised,
                sib_edges: SiblingEdges::Both,
    });
    if prop.init.is_some() {
        out.push(OxcNode {
            kind: OxcKind::AssignTargetDefault(prop),
            node: Node::AssignmentPattern,
            field: FieldCode::from(Field::Value),
            span: schemas::byte_span(prop.span),
            tag_raw: u16::MAX,
            context: LexicalContext::Normal,
            leaf: Flag::Lowered,
                sib_edges: SiblingEdges::Both,
        });
    } else {
        push_native(
            out,
            AstKind::IdentifierReference(&prop.binding),
            Field::Value,
            len,
        );
    }
}

/// Push children of an `ObjectAssignmentTarget`.
fn push_object_assign_target<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    obj: &'ast ObjectAssignmentTarget<'ast>,
    len: Offset,
) {
    for prop in &obj.properties {
        match prop {
            AssignmentTargetProperty::AssignmentTargetPropertyIdentifier(item) => {
                push_native(
                    out,
                    AstKind::AssignmentTargetPropertyIdentifier(item),
                    Field::Properties,
                    len,
                );
            }
            AssignmentTargetProperty::AssignmentTargetPropertyProperty(item) => {
                push_native(
                    out,
                    AstKind::AssignmentTargetPropertyProperty(item),
                    Field::Properties,
                    len,
                );
            }
        }
    }
    push_opt_native(
        out,
        obj.rest.as_deref().map(AstKind::AssignmentTargetRest),
        Field::Properties,
        len,
    );
}

/// Push children of a `JSXOpeningElement`.
fn push_jsx_opening<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    open: &'ast JSXOpeningElement<'ast>,
    len: Offset,
) {
    push_jsx_name(out, &open.name, Field::Name, len);
    push_opt_native(
        out,
        open.type_arguments
            .as_deref()
            .map(AstKind::TSTypeParameterInstantiation),
        Field::TypeArguments,
        len,
    );
    for attr in &open.attributes {
        match attr {
            JSXAttributeItem::Attribute(item) => {
                push_native(out, AstKind::JSXAttribute(item), Field::Attributes, len);
            }
            JSXAttributeItem::SpreadAttribute(item) => {
                push_native(
                    out,
                    AstKind::JSXSpreadAttribute(item),
                    Field::Attributes,
                    len,
                );
            }
        }
    }
}

/// Push children of a `JSXAttribute`.
fn push_jsx_attr<'ast, S: ChildSink<'ast>, const FILTERED: bool>(out: &mut ChildOut<'_, 'ast, S, FILTERED>, attr: &'ast JSXAttribute<'ast>, len: Offset) {
    match &attr.name {
        JSXAttributeName::Identifier(ident) => {
            push_jsx_ident(out, AstKind::JSXIdentifier(ident), Field::Name);
        }
        JSXAttributeName::NamespacedName(ns) => {
            push_native(out, AstKind::JSXNamespacedName(ns), Field::Name, len);
        }
    }
    if let Some(val) = &attr.value {
        let child = match val {
            JSXAttributeValue::StringLiteral(item) => AstKind::StringLiteral(item),
            JSXAttributeValue::ExpressionContainer(item) => AstKind::JSXExpressionContainer(item),
            JSXAttributeValue::Element(item) => AstKind::JSXElement(item),
            JSXAttributeValue::Fragment(item) => AstKind::JSXFragment(item),
        };
        push_native(out, child, Field::Value, len);
    }
}

/// Push children of a `JSXMemberExpression`.
fn push_jsx_member<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    expr: &'ast JSXMemberExpression<'ast>,
    len: Offset,
) {
    match &expr.object {
        JSXMemberExpressionObject::IdentifierReference(ident) => {
            push_jsx_ident(out, AstKind::IdentifierReference(ident), Field::Object);
        }
        JSXMemberExpressionObject::MemberExpression(member) => {
            push_native(
                out,
                AstKind::JSXMemberExpression(member),
                Field::Object,
                len,
            );
        }
        JSXMemberExpressionObject::ThisExpression(this_e) => {
            push_native(out, AstKind::ThisExpression(this_e), Field::Object, len);
        }
    }
    push_jsx_ident(out, AstKind::JSXIdentifier(&expr.property), Field::Property);
}

/// Push children of a `SwitchCase`.
fn push_switch_case<'ast, S: ChildSink<'ast>, const FILTERED: bool>(out: &mut ChildOut<'_, 'ast, S, FILTERED>, case: &'ast SwitchCase<'ast>, len: Offset) {
    push_opt_expr(out, case.test.as_ref(), Field::Test, len);
    let total = case.consequent.len();
    let has_test = case.test.is_some();
    for (i, stmt) in case.consequent.iter().enumerate() {
        out.sib_edges = list_sib_edges(i, total, has_test);
        push_stmt(out, stmt, Field::Consequent, len);
    }
    out.sib_edges = SiblingEdges::Both;
}

/// Push a slice of `SwitchCase`s.
fn push_switch_cases<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    branches: &'ast [SwitchCase<'ast>],
    len: Offset,
) {
    for branch in branches {
        push_native(out, AstKind::SwitchCase(branch), Field::Cases, len);
    }
}

/// Push a slice of `Expression`s in one field.
fn push_expr_slice<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    exprs: &'ast [Expression<'ast>],
    field: Field,
    len: Offset,
) {
    for expr in exprs {
        push_expr(out, expr, field, len);
    }
}

/// Push children of a `VariableDeclaration`.
fn push_var_decl<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    decl: &'ast VariableDeclaration<'ast>,
    len: Offset,
) {
    for item in &decl.declarations {
        push_native(
            out,
            AstKind::VariableDeclarator(item),
            Field::Declarations,
            len,
        );
    }
}

/// Push children of a `VariableDeclarator`.
fn push_var_declarator<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    decl: &'ast VariableDeclarator<'ast>,
    len: Offset,
) {
    let annotated = decl
        .type_annotation
        .is_some()
        .then_some(OxcKind::AnnotatedVarDecl(decl));
    let end = decl.type_annotation.as_ref().map_or(0, |ty| ty.span.end);
    push_binding(
        out,
        binding_kind(&decl.id),
        annotated,
        end.into(),
        Field::Id,
    );
    push_opt_expr(out, decl.init.as_ref(), Field::Init, len);
}

/// Push children of an `ImportAttribute`.
fn push_import_attr<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    attr: &'ast ImportAttribute<'ast>,
    len: Offset,
) {
    let key = match &attr.key {
        ImportAttributeKey::Identifier(ident) => AstKind::IdentifierName(ident),
        ImportAttributeKey::StringLiteral(lit) => AstKind::StringLiteral(lit),
    };
    push_native(out, key, Field::Key, len);
    push_native(out, AstKind::StringLiteral(&attr.value), Field::Value, len);
}

/// Push children of an `ArrayAssignmentTarget`.
fn push_array_assign_target<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    arr: &'ast ArrayAssignmentTarget<'ast>,
    len: Offset,
) {
    for elem in arr.elements.iter().flatten() {
        push_target_default(out, elem, Field::Elements, len);
    }
    push_opt_native(
        out,
        arr.rest.as_deref().map(AstKind::AssignmentTargetRest),
        Field::Elements,
        len,
    );
}

/// Push children of an `AssignmentTargetPropertyProperty`.
fn push_assign_prop<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    prop: &'ast AssignmentTargetPropertyProperty<'ast>,
    len: Offset,
) {
    if source_order(prop.binding.span(), prop.name.span()) == Ordering::Less {
        push_target_default(out, &prop.binding, Field::Value, len);
        push_prop_key(out, &prop.name, Field::Key, len);
    } else {
        push_prop_key(out, &prop.name, Field::Key, len);
        push_target_default(out, &prop.binding, Field::Value, len);
    }
}

/// Push children of a `BindingProperty`.
fn push_binding_prop<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    prop: &'ast BindingProperty<'ast>,
    len: Offset,
) {
    if source_order(prop.value.span(), prop.key.span()) == Ordering::Less {
        push_native(out, binding_kind(&prop.value), Field::Value, len);
        push_prop_key(out, &prop.key, Field::Key, len);
    } else {
        push_prop_key(out, &prop.key, Field::Key, len);
        push_native(out, binding_kind(&prop.value), Field::Value, len);
    }
}

/// Push children of an `ObjectPattern`.
fn push_object_pattern<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    obj: &'ast ObjectPattern<'ast>,
    len: Offset,
) {
    for prop in &obj.properties {
        push_native(out, AstKind::BindingProperty(prop), Field::Properties, len);
    }
    push_opt_native(
        out,
        obj.rest.as_deref().map(AstKind::BindingRestElement),
        Field::Properties,
        len,
    );
}

/// Push children of an `ArrayPattern`.
fn push_array_pattern<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    arr: &'ast ArrayPattern<'ast>,
    len: Offset,
) {
    for elem in arr.elements.iter().flatten() {
        push_native(out, binding_kind(elem), Field::Elements, len);
    }
    push_opt_native(
        out,
        arr.rest.as_deref().map(AstKind::BindingRestElement),
        Field::Elements,
        len,
    );
}

/// Push children of a `JSXElement`.
fn push_jsx_element<'ast, S: ChildSink<'ast>, const FILTERED: bool>(out: &mut ChildOut<'_, 'ast, S, FILTERED>, elem: &'ast JSXElement<'ast>, len: Offset) {
    push_native(
        out,
        AstKind::JSXOpeningElement(&elem.opening_element),
        Field::OpeningElement,
        len,
    );
    for child in &elem.children {
        push_jsx_child(out, child, Field::Children, len);
    }
    push_opt_native(
        out,
        elem.closing_element
            .as_deref()
            .map(AstKind::JSXClosingElement),
        Field::ClosingElement,
        len,
    );
}

/// Push children of a `JSXFragment`.
fn push_jsx_fragment<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    frag: &'ast JSXFragment<'ast>,
    len: Offset,
) {
    push_native(
        out,
        AstKind::JSXOpeningFragment(&frag.opening_fragment),
        Field::OpeningFragment,
        len,
    );
    for child in &frag.children {
        push_jsx_child(out, child, Field::Children, len);
    }
    push_native(
        out,
        AstKind::JSXClosingFragment(&frag.closing_fragment),
        Field::ClosingFragment,
        len,
    );
}

/// Push children of a `JSXExpressionContainer`.
fn push_jsx_expr_container<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    out: &mut ChildOut<'_, 'ast, S, FILTERED>,
    container: &'ast JSXExpressionContainer<'ast>,
    len: Offset,
) {
    match &container.expression {
        JSXExpression::EmptyExpression(empty) => {
            push_native(
                out,
                AstKind::JSXEmptyExpression(empty),
                Field::Expression,
                len,
            );
        }
        match_expression!(JSXExpression) => {
            push_expr(
                out,
                container.expression.to_expression(),
                Field::Expression,
                len,
            );
        }
    }
}

/// Exhaustive O(k) direct child enumeration across all 189 `AstKind` variants (zero wildcards).
macro_rules! push_ast_children {
    ($kind:expr, $len:expr, $out:expr) => {
        match $kind {
            AstKind::Program(it) => push_body_stmts($out, &it.directives, &it.body, $len),
            AstKind::Directive(it) => push_native(
                $out,
                AstKind::StringLiteral(&it.expression),
                Field::Expression,
                $len,
            ),
            AstKind::BlockStatement(it) => push_body_stmts($out, &[], &it.body, $len),
            AstKind::FunctionBody(it) => {
                push_body_stmts($out, &it.directives, &it.statements, $len)
            }
            AstKind::StaticBlock(it) => push_body_stmts($out, &[], &it.body, $len),
            AstKind::ExpressionStatement(it) => {
                push_expr($out, &it.expression, Field::Expression, $len)
            }
            AstKind::IfStatement(it) => {
                push_expr($out, &it.test, Field::Test, $len);
                push_stmt($out, &it.consequent, Field::Consequent, $len);
                push_opt_stmt($out, it.alternate.as_ref(), Field::Alternate, $len);
            }
            AstKind::DoWhileStatement(it) => {
                push_stmt($out, &it.body, Field::Body, $len);
                push_expr($out, &it.test, Field::Test, $len);
            }
            AstKind::WhileStatement(it) => {
                push_expr($out, &it.test, Field::Test, $len);
                push_stmt($out, &it.body, Field::Body, $len);
            }
            AstKind::ForStatement(it) => push_for_stmt($out, it, $len),
            AstKind::ForInStatement(it) => {
                push_for_left($out, &it.left, $len);
                push_expr($out, &it.right, Field::Right, $len);
                push_stmt($out, &it.body, Field::Body, $len);
            }
            AstKind::ForOfStatement(it) => {
                push_for_left($out, &it.left, $len);
                push_expr($out, &it.right, Field::Right, $len);
                push_stmt($out, &it.body, Field::Body, $len);
            }
            AstKind::ContinueStatement(it) => push_opt_native(
                $out,
                it.label.as_ref().map(AstKind::LabelIdentifier),
                Field::Label,
                $len,
            ),
            AstKind::BreakStatement(it) => push_opt_native(
                $out,
                it.label.as_ref().map(AstKind::LabelIdentifier),
                Field::Label,
                $len,
            ),
            AstKind::ReturnStatement(it) => {
                push_opt_expr($out, it.argument.as_ref(), Field::Argument, $len)
            }
            AstKind::WithStatement(it) => {
                push_expr($out, &it.object, Field::Object, $len);
                push_stmt($out, &it.body, Field::Body, $len);
            }
            AstKind::SwitchStatement(it) => {
                push_expr($out, &it.discriminant, Field::Discriminant, $len);
                push_switch_cases($out, &it.cases, $len);
            }
            AstKind::SwitchCase(it) => push_switch_case($out, it, $len),
            AstKind::LabeledStatement(it) => {
                push_native(
                    $out,
                    AstKind::LabelIdentifier(&it.label),
                    Field::Label,
                    $len,
                );
                push_stmt($out, &it.body, Field::Body, $len);
            }
            AstKind::ThrowStatement(it) => push_expr($out, &it.argument, Field::Argument, $len),
            AstKind::TryStatement(it) => {
                push_native($out, AstKind::BlockStatement(&it.block), Field::Block, $len);
                push_opt_native(
                    $out,
                    it.handler.as_deref().map(AstKind::CatchClause),
                    Field::Handler,
                    $len,
                );
                push_opt_native(
                    $out,
                    it.finalizer.as_deref().map(AstKind::BlockStatement),
                    Field::Finalizer,
                    $len,
                );
            }
            AstKind::CatchClause(it) => push_catch_clause($out, it, $len),
            AstKind::ArrayExpression(it) => push_array_expr($out, it, $len),
            AstKind::ObjectExpression(it) => push_object_expr($out, it, $len),
            AstKind::ObjectProperty(it) => push_object_prop($out, it, $len),
            AstKind::TemplateLiteral(it) => push_template_lit($out, it, $len),
            AstKind::TaggedTemplateExpression(it) => {
                push_expr($out, &it.tag, Field::Tag, $len);
                push_opt_native(
                    $out,
                    it.type_arguments
                        .as_deref()
                        .map(AstKind::TSTypeParameterInstantiation),
                    Field::TypeArguments,
                    $len,
                );
                push_native(
                    $out,
                    AstKind::TemplateLiteral(&it.quasi),
                    Field::Quasi,
                    $len,
                );
            }
            AstKind::ComputedMemberExpression(it) => {
                push_expr($out, &it.object, Field::Object, $len);
                push_expr($out, &it.expression, Field::Property, $len);
            }
            AstKind::StaticMemberExpression(it) => {
                push_expr($out, &it.object, Field::Object, $len);
                push_native(
                    $out,
                    AstKind::IdentifierName(&it.property),
                    Field::Property,
                    $len,
                );
            }
            AstKind::PrivateFieldExpression(it) => {
                push_expr($out, &it.object, Field::Object, $len);
                push_native(
                    $out,
                    AstKind::PrivateIdentifier(&it.field),
                    Field::Property,
                    $len,
                );
            }
            AstKind::CallExpression(it) => push_invocation(
                $out,
                &it.callee,
                it.type_arguments.as_deref(),
                &it.arguments,
                $len,
            ),
            AstKind::NewExpression(it) => push_invocation(
                $out,
                &it.callee,
                it.type_arguments.as_deref(),
                &it.arguments,
                $len,
            ),
            AstKind::ImportMeta(it) => push_meta($out, it.span, IMPORT_META),
            AstKind::NewTarget(it) => push_meta($out, it.span, NEW_TARGET),
            AstKind::SpreadElement(it) => push_expr($out, &it.argument, Field::Argument, $len),
            AstKind::UpdateExpression(it) => {
                push_simple_target($out, &it.argument, Field::Argument, $len)
            }
            AstKind::UnaryExpression(it) => push_expr($out, &it.argument, Field::Argument, $len),
            AstKind::BinaryExpression(it) => {
                push_expr($out, &it.left, Field::Left, $len);
                push_expr($out, &it.right, Field::Right, $len);
            }
            AstKind::PrivateInExpression(it) => {
                push_native(
                    $out,
                    AstKind::PrivateIdentifier(&it.left),
                    Field::Left,
                    $len,
                );
                push_expr($out, &it.right, Field::Right, $len);
            }
            AstKind::LogicalExpression(it) => {
                push_expr($out, &it.left, Field::Left, $len);
                push_expr($out, &it.right, Field::Right, $len);
            }
            AstKind::ConditionalExpression(it) => {
                push_expr($out, &it.test, Field::Test, $len);
                push_expr($out, &it.consequent, Field::Consequent, $len);
                push_expr($out, &it.alternate, Field::Alternate, $len);
            }
            AstKind::AssignmentExpression(it) => {
                push_target($out, &it.left, Field::Left, $len);
                push_expr($out, &it.right, Field::Right, $len);
            }
            AstKind::SequenceExpression(it) => {
                push_expr_slice($out, &it.expressions, Field::Expressions, $len)
            }
            AstKind::AwaitExpression(it) => push_expr($out, &it.argument, Field::Argument, $len),
            AstKind::YieldExpression(it) => {
                push_opt_expr($out, it.argument.as_ref(), Field::Argument, $len)
            }
            AstKind::ChainExpression(it) => push_chain_expr($out, it, $len),
            AstKind::ImportExpression(it) => {
                push_expr($out, &it.source, Field::Source, $len);
                push_opt_expr($out, it.options.as_ref(), Field::Options, $len);
            }
            AstKind::ArrowFunctionExpression(it) => push_arrow_fn($out, it, $len),
            AstKind::VariableDeclaration(it) => push_var_decl($out, it, $len),
            AstKind::VariableDeclarator(it) => push_var_declarator($out, it, $len),
            AstKind::Function(it) => push_function($out, it, $len),
            AstKind::Class(it) => push_class($out, it, $len),
            AstKind::ClassBody(it) => push_class_body($out, it, $len),
            AstKind::MethodDefinition(it) => {
                push_decorators($out, &it.decorators, $len);
                push_prop_key($out, &it.key, Field::Key, $len);
                push_native($out, AstKind::Function(&it.value), Field::Value, $len);
            }
            AstKind::PropertyDefinition(it) => {
                push_decorators($out, &it.decorators, $len);
                push_prop_key($out, &it.key, Field::Key, $len);
                push_opt_native(
                    $out,
                    it.type_annotation.as_deref().map(AstKind::TSTypeAnnotation),
                    Field::TypeAnnotation,
                    $len,
                );
                push_opt_expr($out, it.value.as_ref(), Field::Value, $len);
            }
            AstKind::AccessorProperty(it) => {
                push_decorators($out, &it.decorators, $len);
                push_prop_key($out, &it.key, Field::Key, $len);
                push_opt_native(
                    $out,
                    it.type_annotation.as_deref().map(AstKind::TSTypeAnnotation),
                    Field::TypeAnnotation,
                    $len,
                );
                push_opt_expr($out, it.value.as_ref(), Field::Value, $len);
            }
            AstKind::ImportDeclaration(it) => push_import_decl($out, it, $len),
            AstKind::ImportSpecifier(it) => {
                push_export_name($out, &it.imported, Field::Imported, $len);
                push_native(
                    $out,
                    AstKind::BindingIdentifier(&it.local),
                    Field::Local,
                    $len,
                );
            }
            AstKind::ImportDefaultSpecifier(it) => push_native(
                $out,
                AstKind::BindingIdentifier(&it.local),
                Field::Local,
                $len,
            ),
            AstKind::ImportNamespaceSpecifier(it) => push_native(
                $out,
                AstKind::BindingIdentifier(&it.local),
                Field::Local,
                $len,
            ),
            AstKind::ImportAttribute(it) => push_import_attr($out, it, $len),
            AstKind::ExportNamedDeclaration(it) => push_export_named($out, it, $len),
            AstKind::ExportDefaultDeclaration(it) => push_export_default($out, it, $len),
            AstKind::ExportAllDeclaration(it) => {
                if let Some(exported) = &it.exported {
                    push_export_name($out, exported, Field::Exported, $len);
                }
                push_native(
                    $out,
                    AstKind::StringLiteral(&it.source),
                    Field::Source,
                    $len,
                );
                push_with_clause($out, it.with_clause.as_deref(), $len);
            }
            AstKind::ExportSpecifier(it) => push_export_spec($out, it, $len),
            AstKind::ArrayAssignmentTarget(it) => push_array_assign_target($out, it, $len),
            AstKind::ObjectAssignmentTarget(it) => push_object_assign_target($out, it, $len),
            AstKind::AssignmentTargetRest(it) => {
                push_target($out, &it.target, Field::Argument, $len)
            }
            AstKind::AssignmentTargetWithDefault(it) => {
                push_target($out, &it.binding, Field::Left, $len);
                push_expr($out, &it.init, Field::Right, $len);
            }
            AstKind::AssignmentTargetPropertyIdentifier(it) => {
                push_assign_ident_prop($out, it, $len)
            }
            AstKind::AssignmentTargetPropertyProperty(it) => push_assign_prop($out, it, $len),
            AstKind::AssignmentPattern(it) => {
                push_native($out, binding_kind(&it.left), Field::Left, $len);
                push_expr($out, &it.right, Field::Right, $len);
            }
            AstKind::ObjectPattern(it) => push_object_pattern($out, it, $len),
            AstKind::BindingProperty(it) => push_binding_prop($out, it, $len),
            AstKind::ArrayPattern(it) => push_array_pattern($out, it, $len),
            AstKind::BindingRestElement(it) => {
                push_native($out, binding_kind(&it.argument), Field::Argument, $len)
            }
            AstKind::JSXElement(it) => push_jsx_element($out, it, $len),
            AstKind::JSXOpeningElement(it) => push_jsx_opening($out, it, $len),
            AstKind::JSXClosingElement(it) => push_jsx_name($out, &it.name, Field::Name, $len),
            AstKind::JSXFragment(it) => push_jsx_fragment($out, it, $len),
            AstKind::JSXNamespacedName(it) => {
                push_jsx_ident(
                    $out,
                    AstKind::JSXIdentifier(&it.namespace),
                    Field::Namespace,
                );
                push_jsx_ident($out, AstKind::JSXIdentifier(&it.name), Field::Name);
            }
            AstKind::JSXMemberExpression(it) => push_jsx_member($out, it, $len),
            AstKind::JSXExpressionContainer(it) => push_jsx_expr_container($out, it, $len),
            AstKind::JSXAttribute(it) => push_jsx_attr($out, it, $len),
            AstKind::JSXSpreadAttribute(it) => push_expr($out, &it.argument, Field::Argument, $len),
            AstKind::JSXSpreadChild(it) => push_expr($out, &it.expression, Field::Expression, $len),
            AstKind::TSThisParameter(_)
            | AstKind::TSIndexSignatureName(_)
            | AstKind::TSEnumDeclaration(_)
            | AstKind::TSEnumBody(_)
            | AstKind::TSEnumMember(_)
            | AstKind::TSTypeAnnotation(_)
            | AstKind::TSLiteralType(_)
            | AstKind::TSConditionalType(_)
            | AstKind::TSUnionType(_)
            | AstKind::TSIntersectionType(_)
            | AstKind::TSTypeOperator(_)
            | AstKind::TSArrayType(_)
            | AstKind::TSIndexedAccessType(_)
            | AstKind::TSTupleType(_)
            | AstKind::TSNamedTupleMember(_)
            | AstKind::TSOptionalType(_)
            | AstKind::TSRestType(_)
            | AstKind::TSTypeReference(_)
            | AstKind::TSQualifiedName(_)
            | AstKind::TSTypeParameterInstantiation(_)
            | AstKind::TSTypeParameter(_)
            | AstKind::TSTypeParameterDeclaration(_)
            | AstKind::TSTypeAliasDeclaration(_)
            | AstKind::TSClassImplements(_)
            | AstKind::TSInterfaceDeclaration(_)
            | AstKind::TSInterfaceBody(_)
            | AstKind::TSPropertySignature(_)
            | AstKind::TSIndexSignature(_)
            | AstKind::TSCallSignatureDeclaration(_)
            | AstKind::TSMethodSignature(_)
            | AstKind::TSConstructSignatureDeclaration(_)
            | AstKind::TSInterfaceHeritage(_)
            | AstKind::TSTypePredicate(_)
            | AstKind::TSModuleDeclaration(_)
            | AstKind::TSGlobalDeclaration(_)
            | AstKind::TSModuleBlock(_)
            | AstKind::TSTypeLiteral(_)
            | AstKind::TSInferType(_)
            | AstKind::TSTypeQuery(_)
            | AstKind::TSImportType(_)
            | AstKind::TSImportTypeQualifiedName(_)
            | AstKind::TSFunctionType(_)
            | AstKind::TSConstructorType(_)
            | AstKind::TSMappedType(_)
            | AstKind::TSTemplateLiteralType(_)
            | AstKind::TSAsExpression(_)
            | AstKind::TSSatisfiesExpression(_)
            | AstKind::TSTypeAssertion(_)
            | AstKind::TSImportEqualsDeclaration(_)
            | AstKind::TSExternalModuleReference(_)
            | AstKind::TSNonNullExpression(_)
            | AstKind::Decorator(_)
            | AstKind::TSExportAssignment(_)
            | AstKind::TSNamespaceExportDeclaration(_)
            | AstKind::TSInstantiationExpression(_) => push_ts_decl_children($kind, $len, $out),
            AstKind::IdentifierName(_)
            | AstKind::IdentifierReference(_)
            | AstKind::BindingIdentifier(_)
            | AstKind::LabelIdentifier(_)
            | AstKind::ThisExpression(_)
            | AstKind::Elision(_)
            | AstKind::TemplateElement(_)
            | AstKind::Super(_)
            | AstKind::ParenthesizedExpression(_)
            | AstKind::Hashbang(_)
            | AstKind::EmptyStatement(_)
            | AstKind::DebuggerStatement(_)
            | AstKind::CatchParameter(_)
            | AstKind::FormalParameters(_)
            | AstKind::FormalParameter(_)
            | AstKind::FormalParameterRest(_)
            | AstKind::PrivateIdentifier(_)
            | AstKind::WithClause(_)
            | AstKind::V8IntrinsicExpression(_)
            | AstKind::BooleanLiteral(_)
            | AstKind::NullLiteral(_)
            | AstKind::NumericLiteral(_)
            | AstKind::StringLiteral(_)
            | AstKind::BigIntLiteral(_)
            | AstKind::RegExpLiteral(_)
            | AstKind::JSXOpeningFragment(_)
            | AstKind::JSXClosingFragment(_)
            | AstKind::JSXEmptyExpression(_)
            | AstKind::JSXIdentifier(_)
            | AstKind::JSXText(_)
            | AstKind::TSParenthesizedType(_)
            | AstKind::TSAnyKeyword(_)
            | AstKind::TSStringKeyword(_)
            | AstKind::TSBooleanKeyword(_)
            | AstKind::TSNumberKeyword(_)
            | AstKind::TSNeverKeyword(_)
            | AstKind::TSIntrinsicKeyword(_)
            | AstKind::TSUnknownKeyword(_)
            | AstKind::TSNullKeyword(_)
            | AstKind::TSUndefinedKeyword(_)
            | AstKind::TSVoidKeyword(_)
            | AstKind::TSSymbolKeyword(_)
            | AstKind::TSThisType(_)
            | AstKind::TSObjectKeyword(_)
            | AstKind::TSBigIntKeyword(_)
            | AstKind::JSDocNullableType(_)
            | AstKind::JSDocNonNullableType(_)
            | AstKind::JSDocUnknownType(_) => {}
        }
    };
}

/// Propagate parent-owned lexical token contexts (`JsxString`, `ImportOptions`) to direct children.
/// Push direct `ESTree` children of any `OxcNode` in O(k) source order with zero shadow tree.
pub(in super::super) fn push_children<'ast>(
    node: OxcNode<'ast>,
    len: Offset,
    out: &mut Vec<OxcNode<'ast>>,
) {
    let mut sink = VecSink(out);
    visit_children_sink::<_, false>(node, len, FieldCode::NO_FIELD, &mut sink);
}

pub(in super::super) fn push_field_children<'ast>(
    node: OxcNode<'ast>,
    wanted: FieldCode,
    len: Offset,
    out: &mut Vec<OxcNode<'ast>>,
) {
    let mut sink = VecSink(out);
    visit_children_sink::<_, true>(node, len, wanted, &mut sink);
}

/// Zero-copy preorder walk directly over Oxc's arena AST honoring engine `NodeInterest` and `WalkDecision`.
pub(in super::super) fn walk_preorder<'ast, V: PreorderVisitor<OxcNode<'ast>>>(
    root: OxcNode<'ast>,
    len: Offset,
    visitor: &mut V,
) -> Result<(), WalkError> {
    let mut sink = WalkSink {
        len,
        visitor,
        err: None,
        _marker: core::marker::PhantomData,
    };
    sink.accept(root);
    match sink.err {
        Some(err) => Err(err),
        None => Ok(()),
    }
}

#[inline]
fn make_native<'ast>(kind: AstKind<'ast>, field: Field, len: Offset) -> Option<OxcNode<'ast>> {
    let NodeFormSchema::Emit(node) = schemas::map_node_kind(kind) else {
        return None;
    };
    let mut span = kind.span();
    if let AstKind::TemplateElement(elem) = kind {
        span.start = span.start.saturating_sub(1);
        span.end = (span.end + if elem.tail { 1 } else { 2 }).min(u32::from(len));
    }
    let oxc_kind = OxcKind::Native(kind);
    let tag_raw = match schemas::operator_tag(node, oxc_kind) {
        OperatorTag::Absent => u16::MAX,
        OperatorTag::Kind(bits) => {
            u16::from(bits)
        }
    };
    Some(OxcNode {
        kind: oxc_kind,
        node,
        field: FieldCode::from(field),
        span: schemas::byte_span(span),
        tag_raw,
        context: LexicalContext::Normal,
        leaf: is_native_leaf(kind),
                sib_edges: SiblingEdges::Both,
    })
}

fn expr_single_node<'ast>(
    expr: &'ast Expression<'ast>,
    field: Field,
    len: Offset,
) -> FieldChild<OxcNode<'ast>> {
    let inner = expr.without_parentheses();
    let fc = FieldCode::from(field);
    match inner {
        Expression::Identifier(id) => FieldChild::Single(OxcNode {
            kind: OxcKind::Native(AstKind::IdentifierReference(id)),
            node: Node::Identifier,
            field: fc,
            span: schemas::byte_span(id.span),
            tag_raw: u16::MAX,
            context: LexicalContext::Normal,
            leaf: Flag::Raised,
                sib_edges: SiblingEdges::Both,
        }),
        Expression::StringLiteral(lit) => FieldChild::Single(OxcNode {
            kind: OxcKind::Native(AstKind::StringLiteral(lit)),
            node: Node::Literal,
            field: fc,
            span: schemas::byte_span(lit.span),
            tag_raw: u16::MAX,
            context: LexicalContext::Normal,
            leaf: Flag::Raised,
                sib_edges: SiblingEdges::Both,
        }),
        Expression::NumericLiteral(lit) => FieldChild::Single(OxcNode {
            kind: OxcKind::Native(AstKind::NumericLiteral(lit)),
            node: Node::Literal,
            field: fc,
            span: schemas::byte_span(lit.span),
            tag_raw: u16::MAX,
            context: LexicalContext::Normal,
            leaf: Flag::Raised,
                sib_edges: SiblingEdges::Both,
        }),
        Expression::BooleanLiteral(lit) => FieldChild::Single(OxcNode {
            kind: OxcKind::Native(AstKind::BooleanLiteral(lit)),
            node: Node::Literal,
            field: fc,
            span: schemas::byte_span(lit.span),
            tag_raw: u16::MAX,
            context: LexicalContext::Normal,
            leaf: Flag::Raised,
                sib_edges: SiblingEdges::Both,
        }),
        Expression::NullLiteral(lit) => FieldChild::Single(OxcNode {
            kind: OxcKind::Native(AstKind::NullLiteral(lit)),
            node: Node::Literal,
            field: fc,
            span: schemas::byte_span(lit.span),
            tag_raw: u16::MAX,
            context: LexicalContext::Normal,
            leaf: Flag::Raised,
                sib_edges: SiblingEdges::Both,
        }),
        Expression::ThisExpression(e) => FieldChild::Single(OxcNode {
            kind: OxcKind::Native(AstKind::ThisExpression(e)),
            node: Node::ThisExpression,
            field: fc,
            span: schemas::byte_span(e.span),
            tag_raw: u16::MAX,
            context: LexicalContext::Normal,
            leaf: Flag::Raised,
                sib_edges: SiblingEdges::Both,
        }),
        Expression::StaticMemberExpression(m) => FieldChild::Single(OxcNode {
            kind: OxcKind::Native(AstKind::StaticMemberExpression(m)),
            node: Node::MemberExpression,
            field: fc,
            span: schemas::byte_span(m.span),
            tag_raw: u16::MAX,
            context: LexicalContext::Normal,
            leaf: Flag::Lowered,
                sib_edges: SiblingEdges::Both,
        }),
        Expression::CallExpression(c) => FieldChild::Single(OxcNode {
            kind: OxcKind::Native(AstKind::CallExpression(c)),
            node: Node::CallExpression,
            field: fc,
            span: schemas::byte_span(c.span),
            tag_raw: u16::MAX,
            context: LexicalContext::Normal,
            leaf: Flag::Lowered,
                sib_edges: SiblingEdges::Both,
        }),
        Expression::ObjectExpression(o) => FieldChild::Single(OxcNode {
            kind: OxcKind::Native(AstKind::ObjectExpression(o)),
            node: Node::ObjectExpression,
            field: fc,
            span: schemas::byte_span(o.span),
            tag_raw: u16::MAX,
            context: LexicalContext::Normal,
            leaf: Flag::Lowered,
                sib_edges: SiblingEdges::Both,
        }),
        Expression::ArrayExpression(a) => FieldChild::Single(OxcNode {
            kind: OxcKind::Native(AstKind::ArrayExpression(a)),
            node: Node::ArrayExpression,
            field: fc,
            span: schemas::byte_span(a.span),
            tag_raw: u16::MAX,
            context: LexicalContext::Normal,
            leaf: Flag::Lowered,
                sib_edges: SiblingEdges::Both,
        }),
        Expression::V8IntrinsicExpression(_) => FieldChild::Multiple,
        _ => match make_native(AstKind::from_expression(inner), field, len) {
            Some(n) => FieldChild::Single(n),
            None => FieldChild::Absent,
        },
    }
}

/// Zero-allocation singleton child lookup for the hottest ESTree parent-field pairs.
#[inline]
fn prop_key_single_node<'ast>(
    key: &'ast PropertyKey<'ast>,
    field: Field,
    len: Offset,
) -> FieldChild<OxcNode<'ast>> {
    match key {
        PropertyKey::StaticIdentifier(ident) => FieldChild::Single(OxcNode {
            kind: OxcKind::Native(AstKind::IdentifierName(ident)),
            node: Node::Identifier,
            field: FieldCode::from(field),
            span: schemas::byte_span(ident.span),
            tag_raw: u16::MAX,
            context: LexicalContext::Normal,
            leaf: Flag::Raised,
                sib_edges: SiblingEdges::Both,
        }),
        PropertyKey::PrivateIdentifier(ident) => FieldChild::Single(OxcNode {
            kind: OxcKind::Native(AstKind::PrivateIdentifier(ident)),
            node: Node::PrivateIdentifier,
            field: FieldCode::from(field),
            span: schemas::byte_span(ident.span),
            tag_raw: u16::MAX,
            context: LexicalContext::Normal,
            leaf: Flag::Raised,
                sib_edges: SiblingEdges::Both,
        }),
        match_expression!(PropertyKey) => expr_single_node(key.to_expression(), field, len),
    }
}

pub(in super::super) fn single_field_child<'ast>(
    node: OxcNode<'ast>,
    wanted: FieldCode,
    len: Offset,
) -> FieldChild<OxcNode<'ast>> {
    if node.leaf == Flag::Raised {
        return FieldChild::Absent;
    }
    if node.context != LexicalContext::Normal {
        return FieldChild::Multiple;
    }
    let OxcKind::Native(kind) = node.kind else {
        return FieldChild::Multiple;
    };
    match kind {
        AstKind::CallExpression(call) => {
            if wanted == FieldCode::from(Field::Callee) {
                expr_single_node(&call.callee, Field::Callee, len)
            } else if wanted == FieldCode::from(Field::Arguments) && call.arguments.is_empty() {
                FieldChild::Absent
            } else {
                FieldChild::Multiple
            }
        }
        AstKind::NewExpression(expr) => {
            if wanted == FieldCode::from(Field::Callee) {
                expr_single_node(&expr.callee, Field::Callee, len)
            } else if wanted == FieldCode::from(Field::Arguments) && expr.arguments.is_empty() {
                FieldChild::Absent
            } else {
                FieldChild::Multiple
            }
        }
        AstKind::StaticMemberExpression(m) => {
            if wanted == FieldCode::from(Field::Property) {
                FieldChild::Single(OxcNode {
                    kind: OxcKind::Native(AstKind::IdentifierName(&m.property)),
                    node: Node::Identifier,
                    field: wanted,
                    span: schemas::byte_span(m.property.span),
                    tag_raw: u16::MAX,
                    context: LexicalContext::Normal,
                    leaf: Flag::Raised,
                sib_edges: SiblingEdges::Both,
                })
            } else if wanted == FieldCode::from(Field::Object) {
                expr_single_node(&m.object, Field::Object, len)
            } else {
                FieldChild::Absent
            }
        }
        AstKind::ComputedMemberExpression(m) => {
            if wanted == FieldCode::from(Field::Property) {
                expr_single_node(&m.expression, Field::Property, len)
            } else if wanted == FieldCode::from(Field::Object) {
                expr_single_node(&m.object, Field::Object, len)
            } else {
                FieldChild::Absent
            }
        }
        AstKind::PrivateFieldExpression(m) => {
            if wanted == FieldCode::from(Field::Property) {
                FieldChild::Single(OxcNode {
                    kind: OxcKind::Native(AstKind::PrivateIdentifier(&m.field)),
                    node: Node::PrivateIdentifier,
                    field: wanted,
                    span: schemas::byte_span(m.field.span),
                    tag_raw: u16::MAX,
                    context: LexicalContext::Normal,
                    leaf: Flag::Raised,
                sib_edges: SiblingEdges::Both,
                })
            } else if wanted == FieldCode::from(Field::Object) {
                expr_single_node(&m.object, Field::Object, len)
            } else {
                FieldChild::Absent
            }
        }
        AstKind::BinaryExpression(b) => {
            if wanted == FieldCode::from(Field::Left) {
                expr_single_node(&b.left, Field::Left, len)
            } else if wanted == FieldCode::from(Field::Right) {
                expr_single_node(&b.right, Field::Right, len)
            } else {
                FieldChild::Absent
            }
        }
        AstKind::LogicalExpression(b) => {
            if wanted == FieldCode::from(Field::Left) {
                expr_single_node(&b.left, Field::Left, len)
            } else if wanted == FieldCode::from(Field::Right) {
                expr_single_node(&b.right, Field::Right, len)
            } else {
                FieldChild::Absent
            }
        }
        AstKind::AssignmentExpression(a) => {
            if wanted == FieldCode::from(Field::Right) {
                expr_single_node(&a.right, Field::Right, len)
            } else if wanted == FieldCode::from(Field::Left) {
                match &a.left {
                    AssignmentTarget::AssignmentTargetIdentifier(id) => {
                        FieldChild::Single(OxcNode {
                            kind: OxcKind::Native(AstKind::IdentifierReference(id)),
                            node: Node::Identifier,
                            field: wanted,
                            span: schemas::byte_span(id.span),
                            tag_raw: u16::MAX,
                            context: LexicalContext::Normal,
                            leaf: Flag::Raised,
                sib_edges: SiblingEdges::Both,
                        })
                    }
                    AssignmentTarget::StaticMemberExpression(m) => FieldChild::Single(OxcNode {
                        kind: OxcKind::Native(AstKind::StaticMemberExpression(m)),
                        node: Node::MemberExpression,
                        field: wanted,
                        span: schemas::byte_span(m.span),
                        tag_raw: u16::MAX,
                        context: LexicalContext::Normal,
                        leaf: Flag::Lowered,
                sib_edges: SiblingEdges::Both,
                    }),
                    AssignmentTarget::ComputedMemberExpression(m) => FieldChild::Single(OxcNode {
                        kind: OxcKind::Native(AstKind::ComputedMemberExpression(m)),
                        node: Node::MemberExpression,
                        field: wanted,
                        span: schemas::byte_span(m.span),
                        tag_raw: u16::MAX,
                        context: LexicalContext::Normal,
                        leaf: Flag::Lowered,
                sib_edges: SiblingEdges::Both,
                    }),
                    AssignmentTarget::PrivateFieldExpression(m) => FieldChild::Single(OxcNode {
                        kind: OxcKind::Native(AstKind::PrivateFieldExpression(m)),
                        node: Node::MemberExpression,
                        field: wanted,
                        span: schemas::byte_span(m.span),
                        tag_raw: u16::MAX,
                        context: LexicalContext::Normal,
                        leaf: Flag::Lowered,
                sib_edges: SiblingEdges::Both,
                    }),
                    _ => FieldChild::Multiple,
                }
            } else {
                FieldChild::Absent
            }
        }
        AstKind::UnaryExpression(u) if wanted == FieldCode::from(Field::Argument) => {
            expr_single_node(&u.argument, Field::Argument, len)
        }
        AstKind::ChainExpression(c) if wanted == FieldCode::from(Field::Expression) => {
            match &c.expression {
                ChainElement::CallExpression(call) => FieldChild::Single(OxcNode {
                    kind: OxcKind::Native(AstKind::CallExpression(call)),
                    node: Node::CallExpression,
                    field: wanted,
                    span: schemas::byte_span(call.span),
                    tag_raw: u16::MAX,
                    context: LexicalContext::Normal,
                    leaf: Flag::Lowered,
                sib_edges: SiblingEdges::Both,
                }),
                ChainElement::StaticMemberExpression(m) => FieldChild::Single(OxcNode {
                    kind: OxcKind::Native(AstKind::StaticMemberExpression(m)),
                    node: Node::MemberExpression,
                    field: wanted,
                    span: schemas::byte_span(m.span),
                    tag_raw: u16::MAX,
                    context: LexicalContext::Normal,
                    leaf: Flag::Lowered,
                sib_edges: SiblingEdges::Both,
                }),
                ChainElement::ComputedMemberExpression(m) => FieldChild::Single(OxcNode {
                    kind: OxcKind::Native(AstKind::ComputedMemberExpression(m)),
                    node: Node::MemberExpression,
                    field: wanted,
                    span: schemas::byte_span(m.span),
                    tag_raw: u16::MAX,
                    context: LexicalContext::Normal,
                    leaf: Flag::Lowered,
                sib_edges: SiblingEdges::Both,
                }),
                ChainElement::PrivateFieldExpression(m) => FieldChild::Single(OxcNode {
                    kind: OxcKind::Native(AstKind::PrivateFieldExpression(m)),
                    node: Node::MemberExpression,
                    field: wanted,
                    span: schemas::byte_span(m.span),
                    tag_raw: u16::MAX,
                    context: LexicalContext::Normal,
                    leaf: Flag::Lowered,
                sib_edges: SiblingEdges::Both,
                }),
                ChainElement::TSNonNullExpression(e) => {
                    match make_native(AstKind::TSNonNullExpression(e), Field::Expression, len) {
                        Some(n) => FieldChild::Single(n),
                        None => FieldChild::Absent,
                    }
                }
            }
        }
        AstKind::ExpressionStatement(s) if wanted == FieldCode::from(Field::Expression) => {
            expr_single_node(&s.expression, Field::Expression, len)
        }
        AstKind::ReturnStatement(s) if wanted == FieldCode::from(Field::Argument) => {
            match &s.argument {
                Some(arg) => expr_single_node(arg, Field::Argument, len),
                None => FieldChild::Absent,
            }
        }
        AstKind::ThrowStatement(s) if wanted == FieldCode::from(Field::Argument) => {
            expr_single_node(&s.argument, Field::Argument, len)
        }
        AstKind::TSTypeReference(t) if wanted == FieldCode::from(Field::TypeName) => {
            match &t.type_name {
                oxc_ast::ast::TSTypeName::IdentifierReference(id) => FieldChild::Single(OxcNode {
                    kind: OxcKind::Native(AstKind::IdentifierReference(id)),
                    node: Node::Identifier,
                    field: wanted,
                    span: schemas::byte_span(id.span),
                    tag_raw: u16::MAX,
                    context: LexicalContext::Normal,
                    leaf: Flag::Raised,
                    sib_edges: SiblingEdges::Both,
                }),
                _ => FieldChild::Multiple,
            }
        }
        AstKind::TSInterfaceHeritage(h) if wanted == FieldCode::from(Field::Expression) => {
            expr_single_node(&h.expression, Field::Expression, len)
        }
        AstKind::TSClassImplements(h) if wanted == FieldCode::from(Field::Expression) => {
            match &h.expression {
                oxc_ast::ast::TSTypeName::IdentifierReference(id) => FieldChild::Single(OxcNode {
                    kind: OxcKind::Native(AstKind::IdentifierReference(id)),
                    node: Node::Identifier,
                    field: wanted,
                    span: schemas::byte_span(id.span),
                    tag_raw: u16::MAX,
                    context: LexicalContext::Normal,
                    leaf: Flag::Raised,
                    sib_edges: SiblingEdges::Both,
                }),
                _ => FieldChild::Multiple,
            }
        }
        AstKind::ImportSpecifier(s) if wanted == FieldCode::from(Field::Local) => {
            FieldChild::Single(OxcNode {
                kind: OxcKind::Native(AstKind::BindingIdentifier(&s.local)),
                node: Node::Identifier,
                field: wanted,
                span: schemas::byte_span(s.local.span),
                tag_raw: u16::MAX,
                context: LexicalContext::Normal,
                leaf: Flag::Raised,
                sib_edges: SiblingEdges::Both,
            })
        }
        AstKind::ImportDefaultSpecifier(s) if wanted == FieldCode::from(Field::Local) => {
            FieldChild::Single(OxcNode {
                kind: OxcKind::Native(AstKind::BindingIdentifier(&s.local)),
                node: Node::Identifier,
                field: wanted,
                span: schemas::byte_span(s.local.span),
                tag_raw: u16::MAX,
                context: LexicalContext::Normal,
                leaf: Flag::Raised,
                sib_edges: SiblingEdges::Both,
            })
        }
        AstKind::ImportNamespaceSpecifier(s) if wanted == FieldCode::from(Field::Local) => {
            FieldChild::Single(OxcNode {
                kind: OxcKind::Native(AstKind::BindingIdentifier(&s.local)),
                node: Node::Identifier,
                field: wanted,
                span: schemas::byte_span(s.local.span),
                tag_raw: u16::MAX,
                context: LexicalContext::Normal,
                leaf: Flag::Raised,
                sib_edges: SiblingEdges::Both,
            })
        }
        AstKind::AwaitExpression(s) if wanted == FieldCode::from(Field::Argument) => {
            expr_single_node(&s.argument, Field::Argument, len)
        }
        AstKind::IfStatement(s) => {
            if wanted == FieldCode::from(Field::Test) {
                expr_single_node(&s.test, Field::Test, len)
            } else if wanted == FieldCode::from(Field::Alternate) {
                match &s.alternate {
                    None => FieldChild::Absent,
                    Some(Statement::BlockStatement(b)) => {
                        match make_native(AstKind::BlockStatement(b), Field::Alternate, len) {
                            Some(n) => FieldChild::Single(n),
                            None => FieldChild::Multiple,
                        }
                    }
                    Some(Statement::IfStatement(i)) => {
                        match make_native(AstKind::IfStatement(i), Field::Alternate, len) {
                            Some(n) => FieldChild::Single(n),
                            None => FieldChild::Multiple,
                        }
                    }
                    Some(_) => FieldChild::Multiple,
                }
            } else {
                FieldChild::Multiple
            }
        }
        AstKind::VariableDeclarator(d) => {
            if wanted == FieldCode::from(Field::Init) {
                match &d.init {
                    Some(init) => expr_single_node(init, Field::Init, len),
                    None => FieldChild::Absent,
                }
            } else if wanted == FieldCode::from(Field::Id)
                && d.type_annotation.is_none()
                && let BindingPattern::BindingIdentifier(id) = &d.id
            {
                FieldChild::Single(OxcNode {
                    kind: OxcKind::Native(AstKind::BindingIdentifier(id)),
                    node: Node::Identifier,
                    field: wanted,
                    span: schemas::byte_span(id.span),
                    tag_raw: u16::MAX,
                    context: LexicalContext::Normal,
                    leaf: Flag::Raised,
                sib_edges: SiblingEdges::Both,
                })
            } else {
                FieldChild::Multiple
            }
        }
        AstKind::Class(c) if wanted == FieldCode::from(Field::SuperClass) => match &c.super_class {
            Some(sc) => expr_single_node(sc, Field::SuperClass, len),
            None => FieldChild::Absent,
        },
        AstKind::WhileStatement(s) if wanted == FieldCode::from(Field::Test) => {
            expr_single_node(&s.test, Field::Test, len)
        }
        AstKind::DoWhileStatement(s) if wanted == FieldCode::from(Field::Test) => {
            expr_single_node(&s.test, Field::Test, len)
        }
        AstKind::ForStatement(s) if wanted == FieldCode::from(Field::Test) => match &s.test {
            Some(test) => expr_single_node(test, Field::Test, len),
            None => FieldChild::Absent,
        },
        AstKind::ConditionalExpression(s) => {
            if wanted == FieldCode::from(Field::Test) {
                expr_single_node(&s.test, Field::Test, len)
            } else if wanted == FieldCode::from(Field::Consequent) {
                expr_single_node(&s.consequent, Field::Consequent, len)
            } else if wanted == FieldCode::from(Field::Alternate) {
                expr_single_node(&s.alternate, Field::Alternate, len)
            } else {
                FieldChild::Absent
            }
        }
        AstKind::ImportSpecifier(it) if wanted == FieldCode::from(Field::Local) => {
            FieldChild::Single(OxcNode {
                kind: OxcKind::Native(AstKind::BindingIdentifier(&it.local)),
                node: Node::Identifier,
                field: wanted,
                span: schemas::byte_span(it.local.span),
                tag_raw: u16::MAX,
                context: LexicalContext::Normal,
                leaf: Flag::Raised,
                sib_edges: SiblingEdges::Both,
            })
        }
        AstKind::ImportDefaultSpecifier(it) if wanted == FieldCode::from(Field::Local) => {
            FieldChild::Single(OxcNode {
                kind: OxcKind::Native(AstKind::BindingIdentifier(&it.local)),
                node: Node::Identifier,
                field: wanted,
                span: schemas::byte_span(it.local.span),
                tag_raw: u16::MAX,
                context: LexicalContext::Normal,
                leaf: Flag::Raised,
                sib_edges: SiblingEdges::Both,
            })
        }
        AstKind::ImportNamespaceSpecifier(it) if wanted == FieldCode::from(Field::Local) => {
            FieldChild::Single(OxcNode {
                kind: OxcKind::Native(AstKind::BindingIdentifier(&it.local)),
                node: Node::Identifier,
                field: wanted,
                span: schemas::byte_span(it.local.span),
                tag_raw: u16::MAX,
                context: LexicalContext::Normal,
                leaf: Flag::Raised,
                sib_edges: SiblingEdges::Both,
            })
        }
        AstKind::ObjectProperty(p) => {
            if wanted == FieldCode::from(Field::Key) {
                prop_key_single_node(&p.key, Field::Key, len)
            } else if wanted == FieldCode::from(Field::Value) {
                expr_single_node(&p.value, Field::Value, len)
            } else {
                FieldChild::Absent
            }
        }
        AstKind::MethodDefinition(m) => {
            if wanted == FieldCode::from(Field::Key) {
                prop_key_single_node(&m.key, Field::Key, len)
            } else if wanted == FieldCode::from(Field::Value) {
                match make_native(AstKind::Function(&m.value), Field::Value, len) {
                    Some(n) => FieldChild::Single(n),
                    None => FieldChild::Multiple,
                }
            } else {
                FieldChild::Multiple
            }
        }
        AstKind::Function(f)
            if wanted == FieldCode::from(Field::Params)
                && f.params.items.is_empty()
                && f.params.rest.is_none()
                && f.this_param.is_none() =>
        {
            FieldChild::Absent
        }
        AstKind::ArrowFunctionExpression(f)
            if wanted == FieldCode::from(Field::Params)
                && f.params.items.is_empty()
                && f.params.rest.is_none() =>
        {
            FieldChild::Absent
        }
        AstKind::ArrayExpression(a)
            if wanted == FieldCode::from(Field::Elements) && a.elements.is_empty() =>
        {
            FieldChild::Absent
        }
        _ => FieldChild::Multiple,
    }
}

fn visit_children_sink<'ast, S: ChildSink<'ast>, const FILTERED: bool>(
    node: OxcNode<'ast>,
    len: Offset,
    wanted: FieldCode,
    dest: &mut S,
) {
    let mut sink = ChildOut::<S, FILTERED> {
        sink: dest,
        wanted,
        parent_ctx: parent_context_of(node),
        sib_edges: SiblingEdges::Both,
        _marker: core::marker::PhantomData,
    };
    let out = &mut sink;
    match node.kind {
        OxcKind::SyntheticIdentifier(_) => {}
        OxcKind::ParameterProperty(param) => {
            push_decorators(out, &param.decorators, len);
            push_param_inner(out, param, Field::Parameter, false);
        }
        OxcKind::ParameterDefault(param) => {
            if param.accessibility.is_none() && !param.readonly && !param.r#override {
                push_decorators(out, &param.decorators, len);
            }
            let annotated = param
                .type_annotation
                .is_some()
                .then_some(OxcKind::AnnotatedParamBare(param));
            let end = param
                .type_annotation
                .as_ref()
                .map(|ty| ty.span.end)
                .or_else(|| param.optional.then_some(param.pattern.span().end + 1))
                .unwrap_or(0);
            push_binding(
                out,
                binding_kind(&param.pattern),
                annotated,
                end.into(),
                Field::Left,
            );
            push_opt_expr(out, param.initializer.as_deref(), Field::Right, len);
        }
        OxcKind::AssignTargetDefault(prop) => {
            push_native(
                out,
                AstKind::IdentifierReference(&prop.binding),
                Field::Left,
                len,
            );
            push_opt_expr(out, prop.init.as_ref(), Field::Right, len);
        }
        OxcKind::AnnotatedParam(param) => {
            push_decorators(out, &param.decorators, len);
            let inner = binding_kind(&param.pattern);
            push_ast_children!(inner, len, out);
            if let Some(ty) = param.type_annotation.as_deref() {
                push_native(
                    out,
                    AstKind::TSTypeAnnotation(ty),
                    Field::TypeAnnotation,
                    len,
                );
            }
        }
        OxcKind::AnnotatedParamBare(param) => {
            let inner = binding_kind(&param.pattern);
            push_ast_children!(inner, len, out);
            if let Some(ty) = param.type_annotation.as_deref() {
                push_native(
                    out,
                    AstKind::TSTypeAnnotation(ty),
                    Field::TypeAnnotation,
                    len,
                );
            }
        }
        OxcKind::AnnotatedRest(rest) => {
            push_decorators(out, &rest.decorators, len);
            let inner = AstKind::BindingRestElement(&rest.rest);
            push_ast_children!(inner, len, out);
            if let Some(ty) = rest.type_annotation.as_deref() {
                push_native(
                    out,
                    AstKind::TSTypeAnnotation(ty),
                    Field::TypeAnnotation,
                    len,
                );
            }
        }
        OxcKind::AnnotatedCatch(param) => {
            let inner = binding_kind(&param.pattern);
            push_ast_children!(inner, len, out);
            if let Some(ty) = param.type_annotation.as_deref() {
                push_native(
                    out,
                    AstKind::TSTypeAnnotation(ty),
                    Field::TypeAnnotation,
                    len,
                );
            }
        }
        OxcKind::AnnotatedVarDecl(decl) => {
            let inner = binding_kind(&decl.id);
            push_ast_children!(inner, len, out);
            if let Some(ty) = decl.type_annotation.as_deref() {
                push_native(
                    out,
                    AstKind::TSTypeAnnotation(ty),
                    Field::TypeAnnotation,
                    len,
                );
            }
        }
        OxcKind::Native(kind) => {
            if node.leaf == Flag::Raised {
                return;
            }
            push_ast_children!(kind, len, out);
        }
    }
}
