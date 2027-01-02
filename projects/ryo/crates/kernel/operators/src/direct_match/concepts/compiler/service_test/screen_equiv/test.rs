//! Execution-level Stage-0 screening equivalence tests across mixed emit, exclude, exclude-span, keyed, token, and CFG clauses.

use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use crate::direct_match::concepts::{
    compiler, decision_dag, evaluator, flow_reachability, matcher, screener, token_roots,
};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::interface::DirectMatchServicePort as _;
use crate::direct_match::schema::{DirectProgram, FileContext};
use crate::factory as root_factory;
use crate::walk_runner;
use instrumentation::Off;
use ryo_language::author::types::{ByteSlice, FixedNames};
use ryo_language::connection::concepts::vocabulary::types::{
    FieldNames, WalkKinds, WalkVocabulary,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    FileFlow, FlowBlock, FlowEnd, FlowRegion, RawComment, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, DiagnosticSpanList, FieldChild, FileSemanticSummary,
    NodeFacts, NodeInterest, NodeList, NodeLookup, NodeOperator, OperatorTag, ScopedDirectiveList,
    SemanticEdge, SiblingEdges, SyntaxFactBytes, SyntaxToken, SyntaxTokenList, TokenKindMasks,
    TokenSelection, TokenSignificance, WalkDecision,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::syntax_tree_provider::types::{
    ProviderIdentity, TreeSessionContext,
};
use ryo_language::walk::concepts::token_collector::factory as token_collector_factory;
use ryo_language::walk::concepts::token_collector::interface::TokenCollectorServicePort;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    BindingRootSupport, BindingTargetSource, ByteSpan, DirectiveSupport, EscapeIntroducers,
    FieldCode, Flag, KindBits, NameText, Offset, ProviderCapabilities, RawNameNormalization,
    StringDecodedSource, SyntaxAcceptance, SyntaxProperty,
};
use ryo_plan::pattern_plan::types::{
    BoundPathQuery, CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter,
    MatchClause, MatchCondition, MatchElement, MatchExtent, MatchPlan, MatchProperty, MatchValue,
    Navigation, OrBranches, Seal, StructuralEdge, StructuralMatch, StructuralTest,
};
use ryo_relations::cells::types::Integer;
use ryo_relations::description::types::{MultiValuedFields, SyntaxPropertyMask, WordText};
use ryo_relations::table::types::Count;
use std::cell::Cell;
use std::rc::Rc;

#[derive(Clone)]
struct ScreenNode {
    facts: NodeFacts,
    children: Vec<usize>,
    static_name: Option<String>,
    tokens: Vec<SyntaxToken>,
    void_flow: bool,
}

struct ScreenProvider {
    nodes: Vec<ScreenNode>,
    parses: Cell<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct ScreenNodeId(usize);

struct ScreenWalk<'a, T, V>(&'a T, &'a mut V);

impl<'a, T, V> From<(&'a T, &'a mut V)> for ScreenWalk<'a, T, V> {
    fn from((tree, visitor): (&'a T, &'a mut V)) -> Self {
        Self(tree, visitor)
    }
}

impl<T: SyntaxTreeServicePort, V: PreorderVisitorServicePort<T::Node>> PreorderWalkServicePort
    for ScreenWalk<'_, T, V>
{
    fn run(self) -> Result<(), WalkError> {
        let mut stack = vec![(self.0.root(), false)];
        let mut kids = NodeList(Vec::new());
        while let Some((node, leaving)) = stack.pop() {
            if leaving {
                self.1.leave(node);
                continue;
            }
            let facts = self.0.node(node);
            let leaf = self.0.is_leaf(node);
            let descend = match self.1.interest(facts.kind) {
                NodeInterest::SkipSubtree => false,
                NodeInterest::DescendOnly => leaf == Flag::Lowered,
                NodeInterest::AncestorsOnly if leaf == Flag::Raised => false,
                NodeInterest::Visit if leaf == Flag::Raised => {
                    self.1.visit_leaf(node, facts)?;
                    false
                }
                NodeInterest::AncestorsOnly | NodeInterest::Visit => {
                    let ok = self.1.enter(node, facts)? != WalkDecision::SkipSubtree;
                    if ok && leaf == Flag::Lowered {
                        stack.push((node, true));
                    }
                    ok && leaf == Flag::Lowered
                }
            };
            if descend {
                kids.0.clear();
                self.0.children(node, &mut kids);
                for &child in kids.0.iter().rev() {
                    stack.push((child, false));
                }
            }
        }
        Ok(())
    }
}

struct ScreenTree<'a>(&'a ScreenProvider);

impl SyntaxTreeServicePort for ScreenTree<'_> {
    type Node = ScreenNodeId;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = ScreenWalk<'a, Self, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        ScreenNodeId(0)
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
    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        self.0.nodes[node.0]
            .children
            .iter()
            .copied()
            .find(|&child| self.0.nodes[child].facts.field == field)
            .map_or(FieldChild::Absent, |child| {
                FieldChild::Single(ScreenNodeId(child))
            })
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
                .map(ScreenNodeId),
        );
    }
    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut NodeList<Self::Node>) {
        for &child in &self.0.nodes[node.0].children {
            if self.0.nodes[child].facts.field == field {
                out.0.push(ScreenNodeId(child));
            }
        }
    }
    fn tokens(&self, node: Self::Node, _sel: TokenSelection, out: &mut SyntaxTokenList) {
        out.0.extend(self.0.nodes[node.0].tokens.iter().copied());
    }
    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        let rec = &self.0.nodes[node.0];
        if property == SyntaxProperty::StaticName {
            return Ok(rec
                .static_name
                .as_deref()
                .map_or(SyntaxValue::Absent, |text| SyntaxValue::Text(text.into())));
        }
        if property == SyntaxProperty::FlowPath && rec.void_flow {
            return Ok(SyntaxValue::Number(Integer::from(0_i64)));
        }
        Ok(SyntaxValue::Absent)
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
    fn token_fact(
        &self,
        _owner: Self::Node,
        _tok: SyntaxToken,
        _prop: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Err(WalkError::Unsupported)
    }
    fn semantic_diagnostics(&self, _out: &mut DiagnosticSpanList) {}
    fn has_token_kind(&self, kind: KindBits) -> Flag {
        if self
            .0
            .nodes
            .iter()
            .any(|node| node.tokens.iter().any(|tok| tok.kind == kind))
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
    fn flow_region(&self, entry: Self::Node) -> Result<FlowRegion, WalkError> {
        if !self.0.nodes[entry.0].void_flow {
            return Err(WalkError::Unsupported);
        }
        Ok(FlowRegion {
            graph: Rc::new(FileFlow {
                blocks: vec![FlowBlock {
                    reachable: Flag::Raised,
                    edges: Vec::new(),
                    instructions: Vec::new(),
                    end: FlowEnd::Implicit,
                    members: Vec::new(),
                }],
                sites: Vec::new(),
            }),
            entry: Count::ZERO,
        })
    }
    fn fact_bytes(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        match self.fact(node, property)? {
            SyntaxValue::Text(text) => Ok(SyntaxFactBytes::Text(text)),
            SyntaxValue::Expression(expr) => Ok(SyntaxFactBytes::from(expr.shape.as_ref())),
            SyntaxValue::Absent
            | SyntaxValue::Number(_)
            | SyntaxValue::PatternStatus(_)
            | SyntaxValue::BindingState(_)
            | SyntaxValue::BindingAccess(_)
            | SyntaxValue::FloatOrder { .. }
            | SyntaxValue::Items(_) => Ok(SyntaxFactBytes::Absent),
        }
    }
}

struct ScreenSession<'a, C>(&'a ScreenProvider, &'a mut C);

impl<'a, C> From<(&'a ScreenProvider, TreeSessionContext<'a, C, ()>)> for ScreenSession<'a, C> {
    fn from(
        (
            provider,
            TreeSessionContext {
                consumer,
                storage: _,
            },
        ): (&'a ScreenProvider, TreeSessionContext<'a, C, ()>),
    ) -> Self {
        Self(provider, consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for ScreenSession<'_, C> {
    fn open_tree(
        &mut self,
        _file: NameText<'_>,
        _source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        self.0.parses.set(self.0.parses.get() + 1);
        let tree = ScreenTree(self.0);
        C::Walk::from((&mut *self.1, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

impl SyntaxTreeProviderServicePort for ScreenProvider {
    type Storage = ();
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = ScreenSession<'a, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {}
    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from(String::from("screen-equiv-provider"))
    }
    fn grammar(&self) -> WalkVocabulary {
        WalkVocabulary {
            grammar: Vec::new(),
            roots: vec![NameText("root")],
            node_kinds: Count(5),
            kinds: WalkKinds(vec![
                NameText("root"),
                NameText("wrap"),
                NameText("item"),
                NameText("fn_node"),
                NameText("pair"),
                NameText("tok_kw"),
            ]),
            fields: FieldNames(vec![NameText(""), NameText("lhs"), NameText("rhs")]),
            fixed: FixedNames(Vec::new()),
        }
    }
    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            supported_properties: SyntaxPropertyMask::ALL,
            token_properties: SyntaxPropertyMask::ALL,
            static_name_raw_bytes: RawNameNormalization::Normalized,
            string_decoded_source: StringDecodedSource::LocalSpan,
            escape_introducers: EscapeIntroducers::None,
            binding_target_source: BindingTargetSource::Verbatim,
            scoped_directives: DirectiveSupport::Unsupported,
            binding_root_axis: BindingRootSupport::Unsupported,
            multi_valued_fields: MultiValuedFields::EMPTY,
        }
    }
}

/// Build an unscreenable `or_groups` equivalent of `EndsWith(needle)` on `slot` (cannot be Stage-0 screened).
fn unscreened_ends_with(slot: Count, needle: &str) -> OrBranches {
    OrBranches(vec![
        vec![MatchCondition {
            left: MatchValue::Read(slot, MatchProperty::Text),
            comparison: Comparison::EndsWith,
            right: MatchValue::Bytes(WordText::from(needle.to_owned())),
        }],
        vec![MatchCondition {
            left: MatchValue::Read(slot, MatchProperty::Start),
            comparison: Comparison::Equal,
            right: MatchValue::Number(Integer::from(999_999_i64)),
        }],
    ])
}

/// Build the 5-rule mixed pack in either Stage-0 screened or unscreened oracle form.
fn build_mixed_pack(screened: bool) -> Vec<MatchPlan> {
    let make_test = |needle: &str| {
        if screened {
            (
                vec![StructuralTest::EndsWith(WordText::from(needle.to_owned()))],
                Vec::new(),
            )
        } else {
            (Vec::new(), vec![unscreened_ends_with(Count(0), needle)])
        }
    };

    // Rule 0: emit + Exclude (emit item ending in "boom", exclude if ending in "safe_boom").
    let (r0_tests, r0_or) = make_test("boom");
    let (r0_ex_tests, r0_ex_or) = make_test("safe_boom");
    let rule0 = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: r0_tests,
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: Vec::new(),
            or_groups: r0_or,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: r0_ex_tests,
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Exclude(Count(0)),
            conditions: Vec::new(),
            or_groups: r0_ex_or,
            suppression: EmissionPolicy::Unconditional,
        }],
    };

    // Rule 1: emit Span + ExcludeSpan (emit wrap ending in "warn" spanning to child item; exclude when wrap ends in "suppress_warn").
    let (r1_tests, r1_or) = make_test("warn");
    let (r1_ex_tests, r1_ex_or) = make_test("suppress_warn");
    let r1_child = StructuralEdge {
        navigation: Navigation::Child,
        through: EdgePath::Direct,
        seal: Seal::Exists,
        key: EdgeKey::Unkeyed,
        target: StructuralMatch {
            line_spatial: LineSpatialFilter::Any,
            element: MatchElement::Node,
            kinds: vec![KindBits(2)],
            tests: Vec::new(),
            edges: Vec::new(),
            capture: CaptureMode::Operand(Count(1)),
        },
    };
    let rule1 = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: r1_tests,
                edges: vec![r1_child.clone()],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Span(Count(1)),
            conditions: Vec::new(),
            or_groups: r1_or,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: vec![MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: r1_ex_tests,
                edges: vec![r1_child],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::ExcludeSpan(Count(1)),
            conditions: Vec::new(),
            or_groups: r1_ex_or,
            suppression: EmissionPolicy::Unconditional,
        }],
    };

    // Rule 2: keyed emit (pair node ending in "dup_item" with keyed Field(2) matching Field(1) on StaticName).
    let (r2_tests, r2_or) = make_test("dup_item");
    let rule2 = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(4)],
                tests: r2_tests,
                edges: vec![
                    StructuralEdge {
                        navigation: Navigation::Field(FieldCode(1)),
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Unkeyed,
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(2)],
                            tests: Vec::new(),
                            edges: Vec::new(),
                            capture: CaptureMode::Operand(Count(1)),
                        },
                    },
                    StructuralEdge {
                        navigation: Navigation::Field(FieldCode(2)),
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Equal {
                            sibling: Count(2),
                            owner: Count(1),
                            property: MatchProperty::Fact(SyntaxProperty::StaticName),
                        },
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(2)],
                            tests: Vec::new(),
                            edges: Vec::new(),
                            capture: CaptureMode::KeyOnly(Count(2)),
                        },
                    },
                ],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: Vec::new(),
            or_groups: r2_or,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };

    // Rule 3: token root clause (KindBits(5) token ending in "tok_hit").
    let (r3_tests, r3_or) = make_test("tok_hit");
    let rule3 = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Token,
                kinds: vec![KindBits(5)],
                tests: r3_tests,
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: Vec::new(),
            or_groups: r3_or,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };

    // Rule 4: CFG/flow clause (fn_node ending in "cfg_fn" with FlowPath matching BoundPathQuery::Void).
    let (r4_tests, r4_or) = make_test("cfg_fn");
    let rule4 = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(3)],
                tests: r4_tests,
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::Fact(SyntaxProperty::FlowPath)),
                comparison: Comparison::Equal,
                right: MatchValue::Path(BoundPathQuery::Void),
            }],
            or_groups: r4_or,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };

    vec![rule0, rule1, rule2, rule3, rule4]
}

fn execute_pack(
    provider: &ScreenProvider,
    program: &DirectProgram,
    source: &[u8],
    diagnosed: bool,
) -> Vec<(usize, u32, u32)> {
    let pass = walk_runner::concepts::walk_pass::factory::new(
        screener::factory::new(
            evaluator::factory::new(flow_reachability::factory::new(Off), Off),
            Off,
        ),
        token_roots::factory::new(Off),
        Off,
    );
    let runner = walk_runner::factory::new(
        pass,
        matcher::factory::new(Off),
        decision_dag::factory::new(Off),
        evaluator::factory::new(flow_reachability::factory::new(Off), Off),
        Off,
    );
    let mut svc = root_factory::new(provider, runner, Off);
    let outcome = if diagnosed {
        svc.execute_diagnosed(
            program,
            FileContext::from("sample.src"),
            ByteSlice::from(source),
        )
    } else {
        svc.execute(
            program,
            FileContext::from("sample.src"),
            ByteSlice::from(source),
        )
    }
    .expect("execute direct program");
    let mut hits: Vec<(usize, u32, u32)> = outcome
        .hits
        .into_iter()
        .map(|hit| (hit.rule.0, u32::from(hit.start), u32::from(hit.end)))
        .collect();
    hits.sort_unstable();
    hits
}

#[test]
fn stage0_screening_matches_unscreened_oracle_on_mixed_pack() -> Result<(), DirectCompileError> {
    let comp = compiler::factory::new(Off);
    let probe = ScreenProvider {
        nodes: Vec::new(),
        parses: Cell::new(0),
    };
    let screened_prog =
        comp.compile_with_capabilities(&[], probe.capabilities(), &build_mixed_pack(true))?;
    let unscreened_prog =
        comp.compile_with_capabilities(&[], probe.capabilities(), &build_mixed_pack(false))?;

    // Verify Stage-0 screening is genuinely active on every clause of the screened pack and absent on the oracle.
    assert_eq!(
        screened_prog.body.base_admit.any_unscreened,
        Flag::Lowered,
        "all 5 mixed emit clauses must be Stage-0 screened"
    );
    assert!(
        !screened_prog.body.base_admit.flat_lit_clauses.is_empty(),
        "screened pack must register literal screen entries"
    );
    assert_eq!(
        unscreened_prog.body.base_admit.any_unscreened,
        Flag::Raised,
        "unscreened oracle must keep clauses unscreened"
    );
    assert!(
        unscreened_prog.body.base_admit.flat_lit_clauses.is_empty()
            && unscreened_prog
                .body
                .base_admit
                .flat_regex_clauses
                .is_empty(),
        "unscreened oracle must have zero Stage-0 screened literal or regex clauses"
    );

    // Case 1: All 5 rules match (boom, warn, dup_item pair, tok_hit token, cfg_fn void flow).
    let src_all = b"boom warn dup_item tok_hit cfg_fn";
    let nodes_all = vec![
        ScreenNode {
            facts: NodeFacts {
                kind: KindBits(0),
                field: FieldCode(0),
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset(0),
                    end: Offset(33),
                },
            },
            children: vec![1, 2, 3, 6],
            static_name: None,
            tokens: vec![SyntaxToken {
                kind: KindBits(5),
                field: FieldCode(0),
                span: ByteSpan {
                    start: Offset(19),
                    end: Offset(26),
                },
                significance: TokenSignificance::Significant,
            }],
            void_flow: false,
        },
        ScreenNode {
            facts: NodeFacts {
                kind: KindBits(2),
                field: FieldCode(0),
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset(0),
                    end: Offset(4),
                },
            },
            children: Vec::new(),
            static_name: None,
            tokens: Vec::new(),
            void_flow: false,
        },
        ScreenNode {
            facts: NodeFacts {
                kind: KindBits(1),
                field: FieldCode(0),
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset(5),
                    end: Offset(9),
                },
            },
            children: vec![7],
            static_name: None,
            tokens: Vec::new(),
            void_flow: false,
        },
        ScreenNode {
            facts: NodeFacts {
                kind: KindBits(4),
                field: FieldCode(0),
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset(10),
                    end: Offset(18),
                },
            },
            children: vec![4, 5],
            static_name: None,
            tokens: Vec::new(),
            void_flow: false,
        },
        ScreenNode {
            facts: NodeFacts {
                kind: KindBits(2),
                field: FieldCode(1),
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset(10),
                    end: Offset(13),
                },
            },
            children: Vec::new(),
            static_name: Some("same".to_owned()),
            tokens: Vec::new(),
            void_flow: false,
        },
        ScreenNode {
            facts: NodeFacts {
                kind: KindBits(2),
                field: FieldCode(2),
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset(14),
                    end: Offset(18),
                },
            },
            children: Vec::new(),
            static_name: Some("same".to_owned()),
            tokens: Vec::new(),
            void_flow: false,
        },
        ScreenNode {
            facts: NodeFacts {
                kind: KindBits(3),
                field: FieldCode(0),
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset(27),
                    end: Offset(33),
                },
            },
            children: Vec::new(),
            static_name: None,
            tokens: Vec::new(),
            void_flow: true,
        },
        ScreenNode {
            facts: NodeFacts {
                kind: KindBits(2),
                field: FieldCode(0),
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset(5),
                    end: Offset(9),
                },
            },
            children: Vec::new(),
            static_name: None,
            tokens: Vec::new(),
            void_flow: false,
        },
    ];
    let p_all_s = ScreenProvider {
        nodes: nodes_all.clone(),
        parses: Cell::new(0),
    };
    let p_all_u = ScreenProvider {
        nodes: nodes_all,
        parses: Cell::new(0),
    };
    let hits_all_s = execute_pack(&p_all_s, &screened_prog, src_all, false);
    let hits_all_u = execute_pack(&p_all_u, &unscreened_prog, src_all, true);
    assert_eq!(hits_all_s.len(), 5, "expected 1 hit from each of 5 rules");
    assert_eq!(hits_all_s, hits_all_u);

    // Case 2: Exclude suppresses rule 0 (`safe_boom`) and ExcludeSpan suppresses rule 1 (`suppress_warn`).
    let src_excl = b"safe_boom suppress_warn";
    let nodes_excl = vec![
        ScreenNode {
            facts: NodeFacts {
                kind: KindBits(0),
                field: FieldCode(0),
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset(0),
                    end: Offset(23),
                },
            },
            children: vec![1, 2],
            static_name: None,
            tokens: Vec::new(),
            void_flow: false,
        },
        ScreenNode {
            facts: NodeFacts {
                kind: KindBits(2),
                field: FieldCode(0),
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset(0),
                    end: Offset(9),
                },
            },
            children: Vec::new(),
            static_name: None,
            tokens: Vec::new(),
            void_flow: false,
        },
        ScreenNode {
            facts: NodeFacts {
                kind: KindBits(1),
                field: FieldCode(0),
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset(10),
                    end: Offset(23),
                },
            },
            children: vec![3],
            static_name: None,
            tokens: Vec::new(),
            void_flow: false,
        },
        ScreenNode {
            facts: NodeFacts {
                kind: KindBits(2),
                field: FieldCode(0),
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset(10),
                    end: Offset(23),
                },
            },
            children: Vec::new(),
            static_name: None,
            tokens: Vec::new(),
            void_flow: false,
        },
    ];
    let p_excl_s = ScreenProvider {
        nodes: nodes_excl.clone(),
        parses: Cell::new(0),
    };
    let p_excl_u = ScreenProvider {
        nodes: nodes_excl,
        parses: Cell::new(0),
    };
    let hits_excl_s = execute_pack(&p_excl_s, &screened_prog, src_excl, false);
    let hits_excl_u = execute_pack(&p_excl_u, &unscreened_prog, src_excl, true);
    assert_eq!(
        hits_excl_s, hits_excl_u,
        "screened vs unscreened mismatch on Case 2"
    );
    assert!(
        hits_excl_s.is_empty(),
        "excluded rules must emit 0 hits, got {hits_excl_s:?}"
    );

    // Case 3: Non-matching file is skipped with 0 parses when screened, matching unscreened oracle (0 hits).
    let src_none = b"completely unrelated plain text";
    let nodes_none = vec![ScreenNode {
        facts: NodeFacts {
            kind: KindBits(0),
            field: FieldCode(0),
            tag: OperatorTag::Absent,
            span: ByteSpan {
                start: Offset(0),
                end: Offset(31),
            },
        },
        children: Vec::new(),
        static_name: None,
        tokens: Vec::new(),
        void_flow: false,
    }];
    let p_none_s = ScreenProvider {
        nodes: nodes_none.clone(),
        parses: Cell::new(0),
    };
    let p_none_u = ScreenProvider {
        nodes: nodes_none,
        parses: Cell::new(0),
    };
    let hits_none_s = execute_pack(&p_none_s, &screened_prog, src_none, false);
    let hits_none_u = execute_pack(&p_none_u, &unscreened_prog, src_none, true);
    assert_eq!(p_none_s.parses.get(), 0, "screened run must skip parsing");
    assert_eq!(p_none_u.parses.get(), 1, "unscreened oracle must parse");
    assert!(hits_none_s.is_empty());
    assert_eq!(hits_none_s, hits_none_u);
    Ok(())
}
