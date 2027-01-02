//! Pure language-fact schema tests.

use super::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use super::schema::{
    AbsentNodeMask, BindingNodeFilter, DiagnosticSpanList, FieldChild, FileSemanticSummary,
    NodeFacts, NodeInterest, NodeList, NodeLookup, NodeOperator, OperatorTag, ScopedDirectiveList,
    SemanticEdge, SiblingEdges, SyntaxFactBytes, SyntaxToken, SyntaxTokenList, TokenKindMasks,
    TokenSelection, TokenSignificance, UNSUPPORTED_TOKEN_KIND_MASKS, WalkDecision,
};
#[cfg(test)]
use super::schema::{
    DirectiveEffect, DirectiveTarget, EMPTY_KIND_MASK, MaskAvailability, SEMANTIC_SUMMARY_EMPTY,
    SEMANTIC_SUMMARY_HAS_ALT_DECL_BINDING, SEMANTIC_SUMMARY_HAS_IMPLICIT_RETURN,
    SEMANTIC_SUMMARY_HAS_SHADOWED_BINDING, SEMANTIC_SUMMARY_HAS_SINGLE_READ_BINDING,
    SEMANTIC_SUMMARY_HAS_UNBOUND_NAME, SEMANTIC_SUMMARY_HAS_UNREACHABLE_FLOW,
    SEMANTIC_SUMMARY_HAS_WRITE_WITHOUT_READ, SEMANTIC_SUMMARY_HAS_ZERO_READ_BINDING,
    SEMANTIC_SUMMARY_HAS_ZERO_VALUE_READ_BINDING, ScopedDirective, SemanticSummaryMask,
    SyntaxFactBytesView, SyntaxFactOwnedBytes, TokenProbe,
};
use crate::author::types::ByteSlice;
use crate::connection::errors::WalkError;
use crate::walk::concepts::syntax_stream::schema::{FileFlow, FlowRegion, RawComment, SyntaxValue};
use crate::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use crate::{
    ByteSpan, Count, FieldCode, Flag, KindBits, NameText, Offset, SyntaxAcceptance, SyntaxProperty,
};
use std::rc::Rc;

#[test]
fn node_facts_and_syntax_token_preserve_typed_fields() {
    let facts = NodeFacts {
        kind: KindBits(4),
        field: FieldCode(2),
        tag: OperatorTag::Kind(KindBits(7)),
        span: ByteSpan {
            start: 10_u32.into(),
            end: 20_u32.into(),
        },
    };
    let token = SyntaxToken {
        kind: KindBits(9),
        field: FieldCode(3),
        span: ByteSpan {
            start: 12_u32.into(),
            end: 15_u32.into(),
        },
        significance: TokenSignificance::Significant,
    };
    let trivia = SyntaxToken {
        kind: KindBits(10),
        field: FieldCode::NO_FIELD,
        span: ByteSpan {
            start: 10_u32.into(),
            end: 12_u32.into(),
        },
        significance: TokenSignificance::Trivia,
    };
    assert_eq!(facts.kind, KindBits(4));
    assert_eq!(facts.field, FieldCode(2));
    assert_eq!(facts.tag, OperatorTag::Kind(KindBits(7)));
    assert_ne!(OperatorTag::Absent, OperatorTag::Kind(KindBits(7)));
    assert_eq!(token.field, FieldCode(3));
    assert_eq!(token.significance, TokenSignificance::Significant);
    assert_eq!(trivia.significance, TokenSignificance::Trivia);
    assert_eq!(AbsentNodeMask::Unsupported, AbsentNodeMask::Unsupported);
    assert_ne!(
        AbsentNodeMask::Supported(EMPTY_KIND_MASK),
        AbsentNodeMask::Unsupported
    );
    assert_eq!(
        UNSUPPORTED_TOKEN_KIND_MASKS.availability,
        MaskAvailability::Unsupported
    );
    assert_eq!(
        TokenKindMasks {
            availability: MaskAvailability::Supported,
            present: EMPTY_KIND_MASK,
            adjacent: EMPTY_KIND_MASK,
        }
        .availability,
        MaskAvailability::Supported
    );
}

#[test]
fn token_selection_accepts_filters_by_kind_and_significance() {
    let ident = KindBits(3);
    let comment = KindBits(12);
    let mut mask = EMPTY_KIND_MASK;
    mask.extend([comment]);

    assert_eq!(
        TokenSelection::All[TokenProbe {
            kind: ident,
            significance: TokenSignificance::Significant,
        }],
        Flag::Raised
    );
    assert_eq!(
        TokenSelection::All[TokenProbe {
            kind: comment,
            significance: TokenSignificance::Trivia,
        }],
        Flag::Raised
    );
    assert_eq!(
        TokenSelection::SignificantOnly[TokenProbe {
            kind: ident,
            significance: TokenSignificance::Significant,
        }],
        Flag::Raised
    );
    assert_eq!(
        TokenSelection::SignificantOnly[TokenProbe {
            kind: comment,
            significance: TokenSignificance::Trivia,
        }],
        Flag::Lowered
    );
    assert_eq!(
        TokenSelection::Only(mask)[TokenProbe {
            kind: ident,
            significance: TokenSignificance::Significant,
        }],
        Flag::Lowered
    );
    assert_eq!(
        TokenSelection::Only(mask)[TokenProbe {
            kind: comment,
            significance: TokenSignificance::Trivia,
        }],
        Flag::Raised
    );
}

#[test]
fn scoped_directives_and_semantic_summary_contracts() {
    let directive = ScopedDirective {
        scope: ByteSpan {
            start: 4_u32.into(),
            end: 20_u32.into(),
        },
        target: DirectiveTarget::Named(String::from("dead_code")),
        effect: DirectiveEffect::Suppress,
    };
    assert_eq!(directive.effect, DirectiveEffect::Suppress);
    assert_ne!(directive.target, DirectiveTarget::AllWarnings);
    let (DirectiveEffect::Suppress | DirectiveEffect::Warn | DirectiveEffect::Deny) =
        directive.effect;
    let (DirectiveTarget::Named(_) | DirectiveTarget::AllWarnings) = DirectiveTarget::AllWarnings;

    assert_eq!(u32::from(SEMANTIC_SUMMARY_EMPTY), 0_u32);
    let all_flags = [
        (SEMANTIC_SUMMARY_HAS_ZERO_READ_BINDING, 1_u32 << 0_u32),
        (SEMANTIC_SUMMARY_HAS_ZERO_VALUE_READ_BINDING, 1_u32 << 1_u32),
        (SEMANTIC_SUMMARY_HAS_SINGLE_READ_BINDING, 1_u32 << 2_u32),
        (SEMANTIC_SUMMARY_HAS_UNBOUND_NAME, 1_u32 << 3_u32),
        (SEMANTIC_SUMMARY_HAS_ALT_DECL_BINDING, 1_u32 << 4_u32),
        (SEMANTIC_SUMMARY_HAS_SHADOWED_BINDING, 1_u32 << 5_u32),
        (SEMANTIC_SUMMARY_HAS_UNREACHABLE_FLOW, 1_u32 << 6_u32),
        (SEMANTIC_SUMMARY_HAS_IMPLICIT_RETURN, 1_u32 << 7_u32),
        (SEMANTIC_SUMMARY_HAS_WRITE_WITHOUT_READ, 1_u32 << 8_u32),
    ];
    let mut combined = SEMANTIC_SUMMARY_EMPTY.0;
    for (flag, expected_bit) in all_flags {
        assert_eq!(u32::from(flag), expected_bit);
        assert_ne!(flag, SEMANTIC_SUMMARY_EMPTY);
        combined |= flag.0;
    }
    assert_eq!(combined, (1_u32 << 9_u32) - 1_u32);
    let pair = SemanticSummaryMask(
        SEMANTIC_SUMMARY_HAS_ZERO_READ_BINDING.0 | SEMANTIC_SUMMARY_HAS_UNREACHABLE_FLOW.0,
    );
    assert_eq!(combined & pair.0, pair.0);
    assert_ne!(
        pair.0 & SEMANTIC_SUMMARY_HAS_SHADOWED_BINDING.0,
        SEMANTIC_SUMMARY_HAS_SHADOWED_BINDING.0
    );
    assert_ne!(
        pair.0 & SEMANTIC_SUMMARY_HAS_UNREACHABLE_FLOW.0,
        SEMANTIC_SUMMARY_EMPTY.0
    );
    assert_eq!(
        pair.0 & SEMANTIC_SUMMARY_HAS_SHADOWED_BINDING.0,
        SEMANTIC_SUMMARY_EMPTY.0
    );
    let narrowed = SemanticSummaryMask(combined & pair.0);
    assert_eq!(narrowed, pair);

    assert_ne!(
        FileSemanticSummary::Unsupported,
        FileSemanticSummary::Supported(pair)
    );
    let (BindingNodeFilter::ZeroRead
    | BindingNodeFilter::ZeroValueRead
    | BindingNodeFilter::SingleRead
    | BindingNodeFilter::Unbound
    | BindingNodeFilter::AlternativeDeclarations
    | BindingNodeFilter::Shadowed
    | BindingNodeFilter::WriteWithoutRead
    | BindingNodeFilter::AllBindings) = BindingNodeFilter::AllBindings;
}

#[test]
fn fact_bytes_variants_project_to_borrowed_views() {
    let borrowed = SyntaxFactBytes::Borrowed(ByteSlice::from(b"alpha".as_slice()));
    let text = SyntaxFactBytes::Text("beta".into());
    let owned = SyntaxFactBytes::Owned(SyntaxFactOwnedBytes(b"gamma".as_slice().into()));
    let absent = SyntaxFactBytes::Absent;
    assert_eq!(
        SyntaxFactBytesView::from(&borrowed),
        SyntaxFactBytesView::Bytes(ByteSlice::from(b"alpha".as_slice()))
    );
    assert_eq!(
        SyntaxFactBytesView::from(&text),
        SyntaxFactBytesView::Bytes(ByteSlice::from(b"beta".as_slice()))
    );
    assert_eq!(
        SyntaxFactBytesView::from(&owned),
        SyntaxFactBytesView::Bytes(ByteSlice::from(b"gamma".as_slice()))
    );
    assert_eq!(
        SyntaxFactBytesView::from(&absent),
        SyntaxFactBytesView::Absent
    );
    assert_eq!(owned_as_slice(&owned), b"gamma");
}

#[cfg(test)]
fn owned_as_slice<'a>(value: &'a SyntaxFactBytes<'a>) -> &'a [u8] {
    match value {
        SyntaxFactBytes::Owned(bytes) => bytes.as_ref(),
        SyntaxFactBytes::Borrowed(_) | SyntaxFactBytes::Text(_) | SyntaxFactBytes::Absent => b"",
    }
}

#[test]
fn domain_list_newtypes_preserve_elements() {
    let span = ByteSpan {
        start: 1_u32.into(),
        end: 4_u32.into(),
    };
    let nodes = NodeList(vec![KindBits(1_u16)]);
    let tokens = SyntaxTokenList(vec![SyntaxToken {
        kind: KindBits(2_u16),
        field: FieldCode::NO_FIELD,
        span,
        significance: TokenSignificance::Significant,
    }]);
    let diagnostics = DiagnosticSpanList(vec![span]);
    let directives = ScopedDirectiveList(vec![ScopedDirective {
        scope: span,
        target: DirectiveTarget::AllWarnings,
        effect: DirectiveEffect::Suppress,
    }]);
    assert_eq!(nodes.0.len(), 1_usize);
    assert_eq!(tokens.0.len(), 1_usize);
    assert_eq!(diagnostics.0, vec![span]);
    assert_eq!(directives.0.len(), 1_usize);
}

/// Fact-query refusal behavior of a [`FakeSyntaxTree`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FakeFactPolicy {
    /// Refuse every `fact` query with `Err(WalkError::Unsupported)`.
    RefuseAll,
    /// Refuse only the named property with `Err(WalkError::Unsupported)`, returning `Absent` otherwise.
    RefuseProperty(SyntaxProperty),
}

/// Control-flow query behavior of a [`FakeSyntaxTree`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FakeFlowPolicy {
    /// Refuse `flow_region` with `Err(WalkError::Unsupported)`.
    Unsupported,
    /// Return an empty `FlowRegion`.
    EmptyRegion,
}

/// Invalid-UTF-8 rejection return convention of a fake provider session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FakeRejection {
    /// Return `Ok(SyntaxAcceptance::Rejected)`.
    AcceptanceRejected,
    /// Return `Err(WalkError::Rejected)`.
    WalkErrorRejected,
}

/// Optional second direct child node kind for a [`FakeSyntaxTree`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FakeSecondChild {
    /// Root has a single direct child node.
    None,
    /// Root has a second direct child node of this kind.
    Kind(KindBits),
}

/// Language-specific parameters for opening a deterministic two-node [`FakeSyntaxTree`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FakeSyntaxTreeSpec {
    /// Root node vocabulary kind code.
    pub root_kind: KindBits,
    /// Single direct child node vocabulary kind code.
    pub child_kind: KindBits,
    /// Optional second direct child node vocabulary kind code.
    pub second_child_kind: FakeSecondChild,
    /// Field code on the first direct child node.
    pub child_field: FieldCode,
    /// Synthetic token vocabulary kind code.
    pub token_kind: KindBits,
    /// Significance of the synthetic token.
    pub token_significance: TokenSignificance,
    /// Refusal behavior for `fact(...)` queries.
    pub fact_policy: FakeFactPolicy,
    /// Behavior for `flow_region(...)` queries.
    pub flow_policy: FakeFlowPolicy,
    /// Whether NUL bytes in `file` return `Err(WalkError::Library)`.
    pub reject_nul_file: bool,
    /// Return value on invalid UTF-8 input.
    pub rejection: FakeRejection,
}

/// Opaque node handle for [`FakeSyntaxTree`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FakeNode(pub u8);

/// Minimal two-node fake syntax tree satisfying [`SyntaxTreeServicePort`].
#[derive(Clone, Copy, Debug)]
pub struct FakeSyntaxTree {
    /// Specification controlling kinds, tokens, and refusal policies.
    spec: FakeSyntaxTreeSpec,
    /// Single synthetic token emitted on demand.
    tokens: [SyntaxToken; 1],
    /// Single synthetic comment.
    comments: [RawComment; 1],
}

/// Bound preorder traversal over [`FakeSyntaxTree`].
#[derive(Debug)]
pub struct FakePreorderWalk<'a, V>(&'a FakeSyntaxTree, &'a mut V);

impl<'a, V> From<(&'a FakeSyntaxTree, &'a mut V)> for FakePreorderWalk<'a, V> {
    fn from((tree, visitor): (&'a FakeSyntaxTree, &'a mut V)) -> Self {
        Self(tree, visitor)
    }
}

impl<V: PreorderVisitorServicePort<FakeNode>> PreorderWalkServicePort for FakePreorderWalk<'_, V> {
    fn run(self) -> Result<(), WalkError> {
        let FakePreorderWalk(tree, visitor) = self;
        let root = tree.root();
        let facts = tree.node(root);
        match visitor.interest(facts.kind) {
            NodeInterest::SkipSubtree | NodeInterest::DescendOnly => Ok(()),
            NodeInterest::AncestorsOnly => {
                let decision = visitor.enter_ancestor(root, facts.kind)?;
                if matches!(
                    decision,
                    WalkDecision::Descend | WalkDecision::DescendStructuralOnly
                ) {
                    visitor.leave(root);
                }
                Ok(())
            }
            NodeInterest::Visit => {
                let decision = visitor.enter(root, facts)?;
                if matches!(
                    decision,
                    WalkDecision::Descend | WalkDecision::DescendStructuralOnly
                ) {
                    visitor.leave(root);
                }
                Ok(())
            }
        }
    }
}

impl SyntaxTreeServicePort for FakeSyntaxTree {
    type Node = FakeNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = FakePreorderWalk<'a, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        FakeNode(0_u8)
    }

    fn node(&self, node: Self::Node) -> NodeFacts {
        let (kind, field) = match node.0 {
            0_u8 => (self.spec.root_kind, FieldCode::NO_FIELD),
            1_u8 => (self.spec.child_kind, self.spec.child_field),
            _ => (
                match self.spec.second_child_kind {
                    FakeSecondChild::Kind(kind) => kind,
                    FakeSecondChild::None => self.spec.child_kind,
                },
                FieldCode::NO_FIELD,
            ),
        };
        NodeFacts {
            kind,
            field,
            tag: OperatorTag::Absent,
            span: ByteSpan {
                start: 0_u32.into(),
                end: 1_u32.into(),
            },
        }
    }

    fn is_leaf(&self, node: Self::Node) -> Flag {
        if node.0 > 0_u8 {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    fn sibling_edges(&self, _node: Self::Node) -> SiblingEdges {
        SiblingEdges::Neither
    }

    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }

    fn children(&self, node: Self::Node, out: &mut NodeList<Self::Node>) {
        if node.0 == 0_u8 {
            out.0.push(FakeNode(1_u8));
            if matches!(self.spec.second_child_kind, FakeSecondChild::Kind(_)) {
                out.0.push(FakeNode(2_u8));
            }
        }
    }

    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut NodeList<Self::Node>) {
        if node.0 == 0_u8 && self.spec.child_field == field {
            out.0.push(FakeNode(1_u8));
        }
    }

    fn field_child(&self, _node: Self::Node, _field: FieldCode) -> FieldChild<Self::Node> {
        FieldChild::Multiple
    }

    fn tokens(&self, _node: Self::Node, _selection: TokenSelection, out: &mut SyntaxTokenList) {
        out.0.extend_from_slice(&self.tokens);
    }

    fn fact_bytes(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        Ok(SyntaxFactBytes::from(self.fact(node, property)?))
    }

    fn fact(&self, _node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        match self.spec.fact_policy {
            FakeFactPolicy::RefuseAll => Err(WalkError::Unsupported),
            FakeFactPolicy::RefuseProperty(denied) if property == denied => {
                Err(WalkError::Unsupported)
            }
            FakeFactPolicy::RefuseProperty(_) => Ok(SyntaxValue::Absent),
        }
    }

    fn comments(&self) -> &[RawComment] {
        &self.comments
    }

    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }

    fn node_kind(&self, node: Self::Node) -> KindBits {
        self.node(node).kind
    }

    fn span_tokens(
        &self,
        node: Self::Node,
        _span: ByteSpan,
        selection: TokenSelection,
        out: &mut SyntaxTokenList,
    ) {
        let mut stack = vec![node];
        let mut children = NodeList(Vec::new());
        while let Some(cur) = stack.pop() {
            self.tokens(cur, selection, out);
            if self.is_leaf(cur) == Flag::Lowered {
                children.0.clear();
                self.children(cur, &mut children);
                stack.extend(children.0.iter().rev().copied());
            }
        }
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut SyntaxTokenList) {
        self.span_tokens(
            self.root(),
            ByteSpan {
                start: Offset::from(0_u32),
                end: Offset::from(0_u32),
            },
            selection,
            out,
        );
    }

    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }

    fn token_kind_masks(&self) -> TokenKindMasks {
        UNSUPPORTED_TOKEN_KIND_MASKS
    }

    fn semantic_edge(&self, _node: Self::Node, _edge: SemanticEdge) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    fn semantic_edge_with_ancestors(
        &self,
        _node: Self::Node,
        _edge: SemanticEdge,
        _ancestors: &mut NodeList<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    fn has_semantic_edge(&self, _node: Self::Node, _edge: SemanticEdge) -> Flag {
        Flag::Lowered
    }

    fn scoped_directives(&self, out: &mut ScopedDirectiveList) {
        out.0.clear();
    }

    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }

    fn binding_nodes(&self, _filter: BindingNodeFilter, out: &mut NodeList<Self::Node>) {
        out.0.clear();
    }

    fn token_fact(
        &self,
        _owner: Self::Node,
        _token: SyntaxToken,
        _property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Err(WalkError::Unsupported)
    }

    fn semantic_diagnostics(&self, out: &mut DiagnosticSpanList) {
        out.0.clear();
    }

    fn has_token_kind(&self, _kind: KindBits) -> Flag {
        Flag::Raised
    }

    fn flow_region(&self, _entry: Self::Node) -> Result<FlowRegion, WalkError> {
        match self.spec.flow_policy {
            FakeFlowPolicy::Unsupported => Err(WalkError::Unsupported),
            FakeFlowPolicy::EmptyRegion => Ok(FlowRegion {
                graph: Rc::new(FileFlow {
                    blocks: Vec::new(),
                    sites: Vec::new(),
                }),
                entry: Count::ZERO,
            }),
        }
    }
}

/// Open a deterministic two-node [`FakeSyntaxTree`] and drive `consumer` through `C::Walk`.
///
/// # Errors
/// Propagates `WalkError::Library` on NUL paths (when configured), `WalkError::Rejected` on
/// invalid UTF-8 (when configured), or any consumer error.
pub fn open_fake_tree<C>(
    consumer: &mut C,
    file: NameText<'_>,
    source: ByteSlice<'_>,
    spec: FakeSyntaxTreeSpec,
) -> Result<SyntaxAcceptance, WalkError>
where
    C: TreeConsumerServicePort,
{
    if spec.reject_nul_file && file.0.as_bytes().contains(&0_u8) {
        return Err(WalkError::Library);
    }
    if let Err(_utf8) = str::from_utf8(source.into()) {
        return match spec.rejection {
            FakeRejection::AcceptanceRejected => Ok(SyntaxAcceptance::Rejected),
            FakeRejection::WalkErrorRejected => Err(WalkError::Rejected),
        };
    }
    let span = ByteSpan {
        start: 0_u32.into(),
        end: 1_u32.into(),
    };
    let tree = FakeSyntaxTree {
        spec,
        tokens: [SyntaxToken {
            kind: spec.token_kind,
            field: FieldCode::NO_FIELD,
            span,
            significance: spec.token_significance,
        }],
        comments: [RawComment { span, body: span }],
    };
    C::Walk::from((consumer, &tree)).run()?;
    Ok(SyntaxAcceptance::Accepted)
}
