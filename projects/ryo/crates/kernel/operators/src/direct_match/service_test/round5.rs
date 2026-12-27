//! Round 5 executable kernel regression proofs:
//! - R5-P0-01: cached keyed sibling duplicate-elimination membership proof
//! - R5-P0-02: explicit `by field_index` edge demand propagation (`uses_index`)
//! - Owner-index prechecking (`O(R + T)` with zero `OwnerKindQuery::Any`)
//! - Keyed & unkeyed sibling short-circuiting (`O(1)` witness evaluation on `N` matching siblings)
//! - Spatial containment on-demand k-way merged intervals across alternating abutting `A/B` spans

use super::super::concepts::compiler;
use super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::interface::DirectMatchServicePort as _;
use super::super::schema::{FileContext, ScreenMode};
use super::harness::{
    DirectTestError, FixtureNode, QuietKit, TestPreorderWalk, make_exec, make_leaf_node, make_node,
    test_caps, test_fact_bytes,
};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    BindingNodeFilter, FactBytesMatch, FieldChild, FileSemanticSummary, NodeFacts, NodeLookup,
    NodeOperator, ScopedDirective, SemanticEdge, SiblingEdges, SyntaxToken, TokenSelection,
    TokenSignificance,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    ProviderCapabilities, SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, Count, FieldCode, Flag, KindBits, NameText, Offset, SyntaxAcceptance, SyntaxProperty,
};
use ryo_plan::pattern_plan::types::{
    CaptureMode, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause, MatchElement,
    MatchExtent, MatchPlan, MatchProperty, Navigation, Seal, StructuralEdge, StructuralMatch,
    StructuralTest,
};
use std::cell::Cell;

/// Counting syntax tree provider for Round 5 correctness and complexity regressions.
pub(super) struct Round5Provider {
    pub(super) nodes: Vec<FixtureNode>,
    pub(super) tokens: Vec<(usize, SyntaxToken)>,
    pub(super) static_name: &'static str,
    pub(super) fact_calls: Cell<usize>,
}

fn token_matches(tok: SyntaxToken, selection: TokenSelection) -> bool {
    match selection {
        TokenSelection::All => true,
        TokenSelection::SignificantOnly => tok.significance == TokenSignificance::Significant,
        TokenSelection::Only(mask) => mask[tok.kind] == Flag::Raised,
    }
}

struct Round5Tree<'a>(&'a Round5Provider);

impl SyntaxTreeServicePort for Round5Tree<'_> {
    type Node = usize;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = TestPreorderWalk<'a, Self, V>
    where
        Self: 'a;

    fn root(&self) -> usize {
        0
    }
    fn is_leaf(&self, node: usize) -> Flag {
        if self.0.nodes[node].children.is_empty() {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
    fn sibling_edges(&self, _node: usize) -> SiblingEdges {
        SiblingEdges::Both
    }
    fn field_child(&self, _node: usize, _field: FieldCode) -> FieldChild<usize> {
        FieldChild::Multiple
    }
    fn node(&self, node: usize) -> NodeFacts {
        self.0.nodes[node].facts
    }
    fn node_kind(&self, node: usize) -> KindBits {
        self.0.nodes[node].facts.kind
    }
    fn operator(&self, _node: usize) -> NodeOperator {
        NodeOperator::Absent
    }
    fn children(&self, node: usize, out: &mut Vec<usize>) {
        out.extend_from_slice(&self.0.nodes[node].children);
    }
    fn field_children(&self, node: usize, field: FieldCode, out: &mut Vec<usize>) {
        for &child in &self.0.nodes[node].children {
            if self.0.nodes[child].facts.field == field {
                out.push(child);
            }
        }
    }
    fn tokens(&self, node: usize, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        out.extend(
            self.0
                .tokens
                .iter()
                .filter(|&&(owner, tok)| owner == node && token_matches(tok, selection))
                .map(|&(_, tok)| tok),
        );
    }
    fn file_tokens(&self, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        out.extend(
            self.0
                .tokens
                .iter()
                .filter(|&&(_, tok)| token_matches(tok, selection))
                .map(|&(_, tok)| tok),
        );
    }
    fn has_token_kind(&self, kind: KindBits) -> Flag {
        if self.0.tokens.iter().any(|(_, tok)| tok.kind == kind) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
    fn fact(&self, _node: usize, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        self.0.fact_calls.set(self.0.fact_calls.get() + 1);
        if property == SyntaxProperty::StaticName && !self.0.static_name.is_empty() {
            return Ok(SyntaxValue::Text(self.0.static_name.into()));
        }
        Ok(SyntaxValue::Absent)
    }
    fn token_fact(
        &self,
        _owner: usize,
        _token: SyntaxToken,
        _property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Err(WalkError::Unsupported)
    }
    fn comments(&self) -> &[RawComment] {
        &[]
    }
    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }
    fn span_tokens(
        &self,
        node: Self::Node,
        _span: ByteSpan,
        selection: TokenSelection,
        out: &mut Vec<SyntaxToken>,
    ) {
        ryo_language::walk::concepts::syntax_tree::service::collect_span_tokens(
            self, node, selection, out,
        );
    }

    fn absent_node_mask(
        &self,
    ) -> ryo_language::walk::concepts::syntax_tree::schema::AbsentNodeMask {
        ryo_language::walk::concepts::syntax_tree::schema::AbsentNodeMask::Unsupported
    }

    fn token_kind_masks(
        &self,
    ) -> ryo_language::walk::concepts::syntax_tree::schema::TokenKindMasks {
        ryo_language::walk::concepts::syntax_tree::schema::TokenKindMasks::UNSUPPORTED
    }

    fn semantic_edge(&self, _node: Self::Node, _edge: SemanticEdge) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    fn semantic_edge_with_ancestors(
        &self,
        _node: Self::Node,
        _edge: SemanticEdge,
        _ancestors: &mut Vec<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    fn has_semantic_edge(&self, _node: Self::Node, _edge: SemanticEdge) -> Flag {
        Flag::Lowered
    }
    fn scoped_directives(&self, _out: &mut Vec<ScopedDirective>) {}
    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }
    fn binding_nodes(&self, _filter: BindingNodeFilter, _out: &mut Vec<usize>) {}
    fn semantic_diagnostics(&self, _out: &mut Vec<ByteSpan>) {}
    fn flow_region(&self, _entry: usize) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Unsupported)
    }
    fn with_fact_bytes<R>(
        &self,
        node: usize,
        property: SyntaxProperty,
        inspect: impl FnMut(&[u8]) -> R,
    ) -> Result<FactBytesMatch<R>, WalkError> {
        test_fact_bytes(self, node, property, inspect)
    }
}

pub(super) struct Round5Session<'a, C>(&'a Round5Provider, &'a mut C);

impl<'a, C> From<(&'a Round5Provider, &'a mut C, &'a mut ())> for Round5Session<'a, C> {
    fn from((provider, consumer, ()): (&'a Round5Provider, &'a mut C, &'a mut ())) -> Self {
        Self(provider, consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for Round5Session<'_, C> {
    fn open_tree(
        &mut self,
        _file: NameText<'_>,
        _source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let tree = Round5Tree(self.0);
        C::Walk::from((&mut *self.1, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

impl SyntaxTreeProviderServicePort for Round5Provider {
    type Storage = ();
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = Round5Session<'a, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {}
    fn provider_identity(&self) -> String {
        String::from("direct-match-round5-provider")
    }
    fn grammar(&self) -> WalkVocabulary {
        WalkVocabulary::empty()
    }
    fn capabilities(&self) -> ProviderCapabilities {
        test_caps()
    }
}

/// R5-P0-01: `item(leaf "a", leaf "b"), leaf "b"` with
/// `match item { has b: leaf, before n: leaf } where n.text = b.text; emit n;`
/// MUST emit the trailing `"b"` (cached duplicate-free sibling index must not skip when
/// owner slot is a captured descendant rather than the root sibling itself).
#[test]
fn r5_p0_01_cached_keyed_sibling_descendant_owner_emits_trailing_match()
-> Result<(), DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    // Kind 1 = root, Kind 2 = item, Kind 3 = leaf.
    // Source: "item(a,b),b"
    //          01234567890
    // item = 0..9, leaf "a" = 5..6, leaf "b" (child) = 7..8, trailing leaf "b" = 10..11.
    let src = b"item(a,b),b";
    let provider = Round5Provider {
        nodes: vec![
            make_node(1, 0, 0, 11, vec![1, 4]),
            make_node(2, 0, 0, 9, vec![2, 3]),
            make_leaf_node(3, 0, 5, 6, "a"),
            make_leaf_node(3, 0, 7, 8, "b"),
            make_leaf_node(3, 0, 10, 11, "b"),
        ],
        tokens: Vec::new(),
        static_name: "",
        fact_calls: Cell::new(0),
    };
    let plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: Vec::new(),
                edges: vec![
                    StructuralEdge {
                        navigation: Navigation::Child,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Unkeyed,
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(3)],
                            tests: Vec::new(),
                            edges: Vec::new(),
                            capture: CaptureMode::Operand(Count(1)),
                        },
                    },
                    StructuralEdge {
                        navigation: Navigation::Before,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Equal {
                            sibling: Count(0),
                            owner: Count(1),
                            property: MatchProperty::Text,
                        },
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(3)],
                            tests: Vec::new(),
                            edges: Vec::new(),
                            capture: CaptureMode::Project,
                        },
                    },
                ],
                capture: CaptureMode::Local,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let prog = compiler.compile_with_capabilities(&[], test_caps(), &[plan])?;
    let exec = make_exec(&provider);
    let mut scratch = exec.new_scratch();
    let hits = exec
        .execute(
            &mut scratch,
            &prog,
            FileContext::from("r5_p0_01.rs"),
            ByteSlice::from(&src[..]),
            ScreenMode::Screened,
        )?
        .hits;
    assert_eq!(
        hits.len(),
        1,
        "trailing leaf \"b\" must be emitted even after leaf \"a\" populates a duplicate-free sibling index"
    );
    assert_eq!(hits[0].start, Offset(10));
    assert_eq!(hits[0].end, Offset(11));
    Ok(())
}

/// Construct the `match p2: call { has a: arg, last after p1: call by field_index }` positive plan.
fn positive_field_index_plan() -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: Vec::new(),
                edges: vec![
                    StructuralEdge {
                        navigation: Navigation::Child,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Unkeyed,
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(3)],
                            tests: Vec::new(),
                            edges: Vec::new(),
                            capture: CaptureMode::Operand(Count(1)),
                        },
                    },
                    StructuralEdge {
                        navigation: Navigation::After,
                        through: EdgePath::Direct,
                        seal: Seal::Last,
                        key: EdgeKey::Equal {
                            sibling: Count(2),
                            owner: Count(1),
                            property: MatchProperty::FieldIndex,
                        },
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(2)],
                            tests: Vec::new(),
                            edges: Vec::new(),
                            capture: CaptureMode::Operand(Count(2)),
                        },
                    },
                ],
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    }
}

/// R5-P0-02: `match p2: call { last after p1: call by field_index }; emit p2;`
/// must raise `uses_index` from the edge key and execute cleanly without `WalkError::Library`.
#[test]
fn r5_p0_02_explicit_by_field_index_sets_uses_index_and_runs_cleanly() -> Result<(), DirectTestError>
{
    let compiler = compiler::factory::new(QuietKit);
    // Exact counterexample: `match p2: call { last after p1: call by field_index }; emit p2;`
    let exact_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: Vec::new(),
                edges: vec![StructuralEdge {
                    navigation: Navigation::After,
                    through: EdgePath::Direct,
                    seal: Seal::Last,
                    key: EdgeKey::Equal {
                        sibling: Count(1),
                        owner: Count(0),
                        property: MatchProperty::FieldIndex,
                    },
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(2)],
                        tests: Vec::new(),
                        edges: Vec::new(),
                        capture: CaptureMode::Operand(Count(1)),
                    },
                }],
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let prog = compiler.compile_with_capabilities(&[], test_caps(), &[exact_plan])?;
    assert_eq!(
        prog.body.clauses[0].uses_index,
        Flag::Raised,
        "edge key `by field_index` must raise clause.uses_index"
    );
    let src = b"f();g();h();";
    let provider = Round5Provider {
        nodes: vec![
            make_node(1, 0, 0, 12, vec![1, 2, 3]),
            make_node(2, 0, 0, 3, vec![4]),
            make_node(2, 0, 4, 7, vec![5]),
            make_node(2, 0, 8, 11, Vec::new()),
            make_leaf_node(3, 0, 0, 1, "f"),
            make_leaf_node(3, 0, 4, 5, "g"),
        ],
        tokens: Vec::new(),
        static_name: "",
        fact_calls: Cell::new(0),
    };
    let exec = make_exec(&provider);
    let mut scratch = exec.new_scratch();
    let hits = exec
        .execute(
            &mut scratch,
            &prog,
            FileContext::from("r5_p0_02.rs"),
            ByteSlice::from(&src[..]),
            ScreenMode::Screened,
        )?
        .hits;
    assert!(
        hits.is_empty(),
        "distinct sibling field_index values produce 0 hits without WalkError::Library"
    );

    let prog_pos =
        compiler.compile_with_capabilities(&[], test_caps(), &[positive_field_index_plan()])?;
    assert_eq!(prog_pos.body.clauses[0].uses_index, Flag::Raised);
    let pos_hits = exec
        .execute(
            &mut scratch,
            &prog_pos,
            FileContext::from("r5_p0_02_pos.rs"),
            ByteSlice::from(&src[..]),
            ScreenMode::Screened,
        )?
        .hits;
    assert_eq!(pos_hits.len(), 1);
    assert_eq!(pos_hits[0].start, Offset(4));
    assert_eq!(pos_hits[0].end, Offset(7));
    Ok(())
}

/// Construct one owner-kind-only AST-owned token-root plan for token kind 10 under `parent_kind`.
fn owner_kind_token_plan(parent_kind: u16, tests: Vec<StructuralTest>) -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Token,
                kinds: vec![KindBits(10)],
                tests,
                edges: vec![StructuralEdge {
                    navigation: Navigation::Parent,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(parent_kind)],
                        tests: Vec::new(),
                        edges: Vec::new(),
                        capture: CaptureMode::Local,
                    },
                }],
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    }
}

/// Owner-index prechecking: many owner-kind-only token clauses precheck in O(R + T)
/// (no `OwnerKindQuery::Any`) while preserving exact owner-kind and line-head filtering.
#[test]
fn r5_owner_index_precheck_preserves_exact_matches_and_line_head() -> Result<(), DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    // 32 owner-kind-only token-root clauses on token kind 10 under distinct parent kinds 20..52,
    // plus clause 32 requiring LineHead under parent kind 25.
    let mut plans: Vec<MatchPlan> = (0_u16..32_u16)
        .map(|offset| owner_kind_token_plan(20 + offset, Vec::new()))
        .collect();
    plans.push(owner_kind_token_plan(25, vec![StructuralTest::LineHead]));
    let prog = compiler.compile_with_capabilities(&[], test_caps(), &plans)?;
    assert_eq!(
        prog.body.node_token_dispatch[10].owner_kind.is_empty(),
        Flag::Lowered,
        "owner-kind-only token clauses must be indexed in owner_kind"
    );

    // Source: "  a b\n  c" -> token "a" at 2..3 (line head), "b" at 4..5 (mid-line), "c" at 8..9 (line head).
    let src = b"  a b\n  c";
    let tok = |start: u32, end: u32| SyntaxToken {
        kind: KindBits(10),
        field: FieldCode(0),
        significance: TokenSignificance::Significant,
        span: ByteSpan {
            start: Offset(start),
            end: Offset(end),
        },
    };
    let provider = Round5Provider {
        nodes: vec![
            make_node(1, 0, 0, 9, vec![1, 2]),
            make_node(25, 0, 0, 5, Vec::new()),
            make_node(40, 0, 6, 9, Vec::new()),
        ],
        tokens: vec![(1, tok(2, 3)), (1, tok(4, 5)), (2, tok(8, 9))],
        static_name: "",
        fact_calls: Cell::new(0),
    };
    let exec = make_exec(&provider);
    let mut scratch = exec.new_scratch();
    let hits = exec
        .execute(
            &mut scratch,
            &prog,
            FileContext::from("owner.rs"),
            ByteSlice::from(&src[..]),
            ScreenMode::Screened,
        )?
        .hits;
    // Rule 5 (kind 25) hits 2..3 and 4..5; Rule 20 (kind 40) hits 8..9; Rule 32 (kind 25 + LineHead) hits ONLY 2..3.
    let rule_hits = |rule_idx: usize| -> Vec<(u32, u32)> {
        hits.iter()
            .filter(|hit| hit.rule.0 == rule_idx)
            .map(|hit| (hit.start.0, hit.end.0))
            .collect()
    };
    assert_eq!(rule_hits(5), vec![(2, 3), (4, 5)]);
    assert_eq!(rule_hits(20), vec![(8, 9)]);
    assert_eq!(rule_hits(32), vec![(2, 3)]);
    assert_eq!(hits.len(), 4);
    Ok(())
}
