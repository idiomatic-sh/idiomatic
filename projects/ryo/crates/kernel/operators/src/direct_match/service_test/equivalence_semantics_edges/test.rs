//! Codex Round 2 semantic edge-case tests: collection rebinding on nonzero root slots,
//! narrowed token captures, and normalized `StaticName` / `NumericExact(0)` screening safety.

#![cfg(test)]

use super::super::super::concepts::compiler;
use super::super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::super::interface::DirectMatchServicePort as _;
use super::super::super::schema::FileContext;
use super::super::harness::fixtures::{
    self as harness, DirectTestError, FixtureNode, QuietKit, TestPreorderWalk,
};
use instrumentation::Off;
use ryo_language::ProviderCapabilities;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    FlowRegion, RawComment, SyntaxItem, SyntaxItemKey, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, DiagnosticSpanList, FieldChild, FileSemanticSummary,
    NodeFacts, NodeList, NodeLookup, NodeOperator, ScopedDirectiveList, SemanticEdge, SiblingEdges,
    SyntaxFactBytes, SyntaxToken, SyntaxTokenList, TokenKindMasks, TokenSelection,
    TokenSignificance,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::syntax_tree_provider::types::ProviderIdentity;
use ryo_language::walk::concepts::syntax_tree_provider::types::TreeSessionContext;
use ryo_language::walk::concepts::token_collector::factory as token_collector_factory;
use ryo_language::walk::concepts::token_collector::interface::TokenCollectorServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, KindBits, NameText, Offset, SyntaxAcceptance, SyntaxProperty,
};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, MatchCondition, MatchElement, MatchProperty,
    MatchValue, Navigation, Seal, StructuralEdge, StructuralFactValue, StructuralTest,
};
use ryo_relations::description::types::WordText;
use ryo_relations::table::types::Count;

/// Provider exposing `BindingDeclaration` items, `StaticName`, and `NumericExact` for R2-P0-05/06 tests.
struct SemanticEdgeCaseProvider {
    nodes: Vec<FixtureNode>,
    tokens: Vec<(usize, SyntaxToken)>,
    decl_items: Vec<Option<(u32, u32, String)>>,
    numeric_exact: Vec<Option<i64>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct SemanticEdgeNodeId(usize);

struct SemanticEdgeCaseTree<'a>(&'a SemanticEdgeCaseProvider);

impl SyntaxTreeServicePort for SemanticEdgeCaseTree<'_> {
    type Node = SemanticEdgeNodeId;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = TestPreorderWalk<'a, Self, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        SemanticEdgeNodeId(0)
    }
    fn is_leaf(&self, node: Self::Node) -> Flag {
        if self.0.nodes[node.0].children.is_empty() {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
    fn sibling_edges(&self, _node: Self::Node) -> SiblingEdges {
        SiblingEdges::Both
    }
    fn field_child(&self, _node: Self::Node, _field: FieldCode) -> FieldChild<Self::Node> {
        FieldChild::Multiple
    }
    fn node(&self, node: Self::Node) -> NodeFacts {
        self.0.nodes[node.0].facts
    }
    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }
    fn children(&self, node: Self::Node, out: &mut NodeList<Self::Node>) {
        out.0.extend(
            self.0.nodes[node.0]
                .children
                .iter()
                .copied()
                .map(SemanticEdgeNodeId),
        );
    }
    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut NodeList<Self::Node>) {
        for &child in &self.0.nodes[node.0].children {
            if self.0.nodes[child].facts.field == field {
                out.0.push(SemanticEdgeNodeId(child));
            }
        }
    }
    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut SyntaxTokenList) {
        for &(owner, tok) in &self.0.tokens {
            if owner == node.0 {
                let keep = match selection {
                    TokenSelection::All => true,
                    TokenSelection::SignificantOnly => {
                        tok.significance == TokenSignificance::Significant
                    }
                    TokenSelection::Only(mask) => mask[tok.kind] == Flag::Raised,
                };
                if keep {
                    out.0.push(tok);
                }
            }
        }
    }
    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        if property == SyntaxProperty::BindingDeclaration {
            Ok(self.0.decl_items[node.0].as_ref().map_or(
                SyntaxValue::Absent,
                |(start, end, label)| {
                    SyntaxValue::Items(Box::new([SyntaxItem {
                        span: ByteSpan {
                            start: Offset(*start),
                            end: Offset(*end),
                        },
                        key: SyntaxItemKey::Text(label.as_str().into()),
                    }]))
                },
            ))
        } else if property == SyntaxProperty::StaticName {
            Ok(self.0.nodes[node.0]
                .fact_name
                .as_ref()
                .map_or(SyntaxValue::Absent, |name| {
                    SyntaxValue::Text(name.as_str().into())
                }))
        } else if property == SyntaxProperty::NumericExact {
            Ok(self.0.numeric_exact[node.0]
                .map_or(SyntaxValue::Absent, |val| SyntaxValue::Number(val.into())))
        } else {
            Ok(SyntaxValue::Absent)
        }
    }
    fn token_fact(
        &self,
        _owner: Self::Node,
        _tok: SyntaxToken,
        _prop: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Ok(SyntaxValue::Absent)
    }
    fn semantic_diagnostics(&self, _out: &mut DiagnosticSpanList) {}
    fn has_token_kind(&self, kind: KindBits) -> Flag {
        if self.0.tokens.iter().any(|&(_, tok)| tok.kind == kind) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
    fn comments(&self) -> &[RawComment] {
        &[]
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
        TokenCollectorServicePort::collect_span_tokens(
            &token_collector_factory::new(Off, self),
            node,
            selection,
            out,
        );
    }
    fn file_tokens(&self, selection: TokenSelection, out: &mut SyntaxTokenList) {
        TokenCollectorServicePort::collect_file_tokens(
            &token_collector_factory::new(Off, self),
            selection,
            out,
        );
    }
    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }
    fn token_kind_masks(&self) -> TokenKindMasks {
        TokenKindMasks::UNSUPPORTED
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
    fn scoped_directives(&self, _out: &mut ScopedDirectiveList) {}
    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }
    fn binding_nodes(&self, _filter: BindingNodeFilter, _out: &mut NodeList<Self::Node>) {}
    fn flow_region(&self, _entry: Self::Node) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Unsupported)
    }
    fn fact_bytes(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        harness::test_fact_bytes(self, node, property)
    }
}

struct SemanticEdgeCaseSession<'a, C>(&'a SemanticEdgeCaseProvider, &'a mut C);

impl<'a, C> From<(&'a SemanticEdgeCaseProvider, TreeSessionContext<'a, C, ()>)>
    for SemanticEdgeCaseSession<'a, C>
{
    fn from(
        (
            provider,
            TreeSessionContext {
                consumer,
                storage: _,
            },
        ): (&'a SemanticEdgeCaseProvider, TreeSessionContext<'a, C, ()>),
    ) -> Self {
        Self(provider, consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for SemanticEdgeCaseSession<'_, C> {
    fn open_tree(
        &mut self,
        _file: NameText<'_>,
        _source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let tree = SemanticEdgeCaseTree(self.0);
        C::Walk::from((&mut *self.1, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

impl SyntaxTreeProviderServicePort for SemanticEdgeCaseProvider {
    type Storage = ();
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = SemanticEdgeCaseSession<'a, C>
    where
        Self: 'a;
    fn storage(&self) -> Self::Storage {}
    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from(String::from("direct-match-semantic-edge-provider"))
    }
    fn grammar(&self) -> WalkVocabulary {
        WalkVocabulary::empty()
    }
    fn capabilities(&self) -> ProviderCapabilities {
        harness::test_caps()
    }
}

#[test]
fn collection_rebinding_on_nonzero_root_slot_and_narrowed_token_capture_end_bound()
-> Result<(), DirectTestError> {
    // Source: "x=1\nprint(x)" (len 12): owner call is 4..12, read `x` is 10..11, declaration is 0..1.
    let src = b"x=1\nprint(x)";
    let provider = SemanticEdgeCaseProvider {
        nodes: vec![
            harness::make_node(1, 0, 0, 12, vec![1]),
            harness::make_node(10, 0, 4, 12, vec![2]),
            harness::make_leaf_node(2, 1, 10, 11, "x"),
        ],
        tokens: vec![(
            0,
            SyntaxToken {
                kind: KindBits(9),
                field: FieldCode(0),
                span: ByteSpan {
                    start: Offset(0),
                    end: Offset(6),
                },
                significance: TokenSignificance::Significant,
            },
        )],
        decl_items: vec![None, None, Some((0, 1, "x".to_owned()))],
        numeric_exact: vec![None, None, None],
    };

    // Rule 0 (R2-P0-06): root `x` bound in NON-ZERO operand slot 1, parent owner emitted in slot 0.
    // `BindingDeclaration` rebinds slot 1's end from 11 -> 1; condition `slot1.end <= 1` MUST match.
    let rebind_plan = super::fixtures::single_clause_match(
        super::fixtures::shape_with(
            MatchElement::Node,
            2,
            Vec::new(),
            vec![StructuralEdge {
                navigation: Navigation::Parent,
                through: EdgePath::Direct,
                seal: Seal::Exists,
                key: EdgeKey::Unkeyed,
                target: super::fixtures::shape_with(
                    MatchElement::Node,
                    10,
                    Vec::new(),
                    Vec::new(),
                    CaptureMode::Project,
                ),
            }],
            CaptureMode::Operand(Count(1)),
        ),
        vec![
            MatchCondition {
                left: MatchValue::Read(
                    Count(1),
                    MatchProperty::Fact(SyntaxProperty::BindingDeclaration),
                ),
                comparison: Comparison::Equal,
                right: MatchValue::Bytes(WordText::from("x")),
            },
            MatchCondition {
                left: MatchValue::Read(Count(1), MatchProperty::End),
                comparison: Comparison::AtMost,
                right: MatchValue::Number(1_i64.into()),
            },
        ],
    );

    // Rule 1 (R2-P0-06): token at 0..6 (`"x=1\npr"`), narrowed capture `(x=1)` has end 3 <= 3.
    let narrowed_tok_plan = super::fixtures::single_clause_match(
        super::fixtures::shape_with(
            MatchElement::Token,
            9,
            vec![StructuralTest::Capture(WordText::from("(x=1)"))],
            Vec::new(),
            CaptureMode::Project,
        ),
        vec![MatchCondition {
            left: MatchValue::Read(Count(0), MatchProperty::End),
            comparison: Comparison::AtMost,
            right: MatchValue::Number(3_i64.into()),
        }],
    );

    let mut exec = harness::make_exec(&provider);
    let hits = exec
        .execute(
            &compiler::factory::new(QuietKit).compile_with_capabilities(
                &[],
                harness::test_caps(),
                &[rebind_plan, narrowed_tok_plan],
            )?,
            FileContext::from("rebind.py"),
            ByteSlice::from(&src[..]),
        )?
        .hits;
    let got: Vec<(usize, u32, u32)> = hits
        .iter()
        .map(|hit| (hit.rule.0, hit.start.0, hit.end.0))
        .collect();
    assert_eq!(got, vec![(0, 4, 12), (1, 0, 3)]);
    Ok(())
}

#[test]
fn normalized_static_name_and_numeric_exact_zero_do_not_falsely_prune_source_spellings()
-> Result<(), DirectTestError> {
    // R2-P0-05: `f(0xff)` has StaticName "255" (no '2' or '5' in source); `ZERO` has NumericExact 0.
    let src = b"f(0xff) ZERO";
    let provider = SemanticEdgeCaseProvider {
        nodes: vec![
            harness::make_node(1, 0, 0, 12, vec![1, 3]),
            harness::make_node(10, 0, 0, 7, vec![2]),
            harness::make_leaf_node(2, 1, 2, 6, "255"),
            harness::make_node(3, 0, 8, 12, Vec::new()),
        ],
        tokens: Vec::new(),
        decl_items: vec![None, None, None, None],
        numeric_exact: vec![None, None, None, Some(0)],
    };
    let hex_static_name_plan = super::fixtures::single_clause_match(
        super::fixtures::shape_with(
            MatchElement::Node,
            10,
            Vec::new(),
            vec![StructuralEdge {
                navigation: Navigation::Descendant,
                through: EdgePath::Direct,
                seal: Seal::Exists,
                key: EdgeKey::Unkeyed,
                target: super::fixtures::shape_with(
                    MatchElement::Node,
                    2,
                    vec![StructuralTest::Fact {
                        property: SyntaxProperty::StaticName,
                        comparison: Comparison::Equal,
                        value: StructuralFactValue::Bytes(WordText::from("255")),
                    }],
                    Vec::new(),
                    CaptureMode::Local,
                ),
            }],
            CaptureMode::Project,
        ),
        Vec::new(),
    );
    let num_zero_plan = super::fixtures::single_clause_match(
        super::fixtures::shape_with(
            MatchElement::Node,
            3,
            vec![StructuralTest::Fact {
                property: SyntaxProperty::NumericExact,
                comparison: Comparison::Equal,
                value: StructuralFactValue::Number(0_i64.into()),
            }],
            Vec::new(),
            CaptureMode::Project,
        ),
        Vec::new(),
    );
    let mut exec = harness::make_exec(&provider);
    let hits = exec
        .execute(
            &compiler::factory::new(QuietKit).compile_with_capabilities(
                &[],
                harness::test_caps(),
                &[hex_static_name_plan, num_zero_plan],
            )?,
            FileContext::from("norm.ts"),
            ByteSlice::from(&src[..]),
        )?
        .hits;
    let got: Vec<_> = hits
        .iter()
        .map(|hit| (hit.rule.0, hit.start.0, hit.end.0))
        .collect();
    assert_eq!(got, [(0, 0, 7), (1, 8, 12)]);
    Ok(())
}
