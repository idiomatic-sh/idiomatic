//! End-to-end execution parity tests for nested `Field -> Split`, `Parent` ascent, and `StringDecoded` screening.

use super::super as parent;
use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use crate::direct_match::concepts::{
    compiler, decision_dag, evaluator, flow_reachability, matcher, screener, token_roots,
};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::interface::DirectMatchServicePort as _;
use crate::direct_match::schema::FileContext;
use crate::factory as root_factory;
use crate::walk_runner;
use instrumentation::Off;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, DiagnosticSpanList, FieldChild, FileSemanticSummary,
    NodeFacts, NodeInterest, NodeList, NodeLookup, NodeOperator, OperatorTag, ScopedDirectiveList,
    SemanticEdge, SiblingEdges, SyntaxFactBytes, SyntaxToken, SyntaxTokenList, TokenKindMasks,
    TokenSelection, WalkDecision,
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
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    ProviderCapabilities, RawNameNormalization, StringDecodedSource,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, KindBits, NameText, Offset, SyntaxAcceptance, SyntaxProperty,
};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchCondition, MatchElement, MatchExtent, MatchPlan, MatchProperty, MatchValue, Navigation,
    Seal, StructuralEdge, StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::WordText;
use ryo_relations::description::types::{MultiValuedFields, SyntaxPropertyMask};
use ryo_relations::table::types::Count;
use std::cell::Cell;

#[derive(Clone)]
struct MiniNode {
    facts: NodeFacts,
    children: Vec<usize>,
    static_name: Option<String>,
    decoded: Option<String>,
}

struct MiniProvider {
    nodes: Vec<MiniNode>,
    escape_introducers: EscapeIntroducers,
    parses: Cell<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct MiniNodeId(usize);

struct MiniWalk<'a, T, V>(&'a T, &'a mut V);

impl<'a, T, V> From<(&'a T, &'a mut V)> for MiniWalk<'a, T, V> {
    fn from((tree, visitor): (&'a T, &'a mut V)) -> Self {
        Self(tree, visitor)
    }
}

impl<T: SyntaxTreeServicePort, V: PreorderVisitorServicePort<T::Node>> PreorderWalkServicePort
    for MiniWalk<'_, T, V>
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

struct MiniTree<'a>(&'a MiniProvider);

impl SyntaxTreeServicePort for MiniTree<'_> {
    type Node = MiniNodeId;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = MiniWalk<'a, Self, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        MiniNodeId(0)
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
                .map(MiniNodeId),
        );
    }
    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut NodeList<Self::Node>) {
        for &child in &self.0.nodes[node.0].children {
            if self.0.nodes[child].facts.field == field {
                out.0.push(MiniNodeId(child));
            }
        }
    }
    fn tokens(&self, _node: Self::Node, _sel: TokenSelection, _out: &mut SyntaxTokenList) {}
    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        let rec = &self.0.nodes[node.0];
        if property == SyntaxProperty::StaticName {
            return Ok(rec
                .static_name
                .as_deref()
                .map_or(SyntaxValue::Absent, |text| SyntaxValue::Text(text.into())));
        }
        if property == SyntaxProperty::StringDecoded {
            return Ok(rec
                .decoded
                .as_deref()
                .map_or(SyntaxValue::Absent, |text| SyntaxValue::Text(text.into())));
        }
        Err(WalkError::Unsupported)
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
    fn has_token_kind(&self, _kind: KindBits) -> Flag {
        Flag::Lowered
    }
    fn flow_region(&self, _entry: Self::Node) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Unsupported)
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

struct MiniSession<'a, C>(&'a MiniProvider, &'a mut C);

impl<'a, C> From<(&'a MiniProvider, TreeSessionContext<'a, C, ()>)> for MiniSession<'a, C> {
    fn from(
        (
            provider,
            TreeSessionContext {
                consumer,
                storage: _,
            },
        ): (&'a MiniProvider, TreeSessionContext<'a, C, ()>),
    ) -> Self {
        Self(provider, consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for MiniSession<'_, C> {
    fn open_tree(
        &mut self,
        _file: NameText<'_>,
        _source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        self.0.parses.set(self.0.parses.get() + 1);
        let tree = MiniTree(self.0);
        C::Walk::from((&mut *self.1, &tree)).run()?;
        Ok(SyntaxAcceptance::Accepted)
    }
}

impl SyntaxTreeProviderServicePort for MiniProvider {
    type Storage = ();
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = MiniSession<'a, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {}
    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from(String::from("compiler-exec-parity-provider"))
    }
    fn grammar(&self) -> WalkVocabulary {
        WalkVocabulary::empty()
    }
    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            supported_properties: SyntaxPropertyMask::ALL,
            token_properties: SyntaxPropertyMask::ALL,
            static_name_raw_bytes: RawNameNormalization::Normalized,
            string_decoded_source: StringDecodedSource::LocalSpan,
            escape_introducers: self.escape_introducers,
            binding_target_source: BindingTargetSource::Verbatim,
            scoped_directives: DirectiveSupport::Unsupported,
            binding_root_axis: BindingRootSupport::Unsupported,
            multi_valued_fields: MultiValuedFields::EMPTY,
        }
    }
}

fn run_plans(
    provider: &MiniProvider,
    plans: &[MatchPlan],
    source: &[u8],
) -> Result<Vec<(usize, u32, u32)>, DirectCompileError> {
    let comp = compiler::factory::new(Off);
    let program = comp.compile_with_capabilities(&[], provider.capabilities(), plans)?;
    let sc_eval = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let eval = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let pass = walk_runner::concepts::walk_pass::factory::new(
        screener::factory::new(sc_eval, Off),
        token_roots::factory::new(Off),
        Off,
    );
    let runner = walk_runner::factory::new(
        pass,
        matcher::factory::new(Off),
        decision_dag::factory::new(Off),
        eval,
        Off,
    );
    let mut exec = root_factory::new(provider, runner, Off);
    let hits = exec
        .execute(
            &program,
            FileContext::from("sample.src"),
            ByteSlice::from(source),
        )
        .expect("execute")
        .hits;
    Ok(hits
        .into_iter()
        .map(|hit| (hit.rule.0, hit.start.0, hit.end.0))
        .collect())
}

#[test]
fn nested_field_split_pack_matches_unsplit_individual_evaluation() -> Result<(), DirectCompileError>
{
    let source = b"enum description other $ref font-family unknown eval";
    let words: [(&str, u32, u32); 7] = [
        ("enum", 0, 4),
        ("description", 5, 16),
        ("other", 17, 22),
        ("$ref", 23, 27),
        ("font-family", 28, 39),
        ("unknown", 40, 47),
        ("eval", 48, 52),
    ];
    let mut nodes = vec![MiniNode {
        facts: NodeFacts {
            kind: KindBits(9),
            field: FieldCode(0),
            tag: OperatorTag::Absent,
            span: ByteSpan {
                start: Offset(0),
                end: Offset(52),
            },
        },
        children: Vec::new(),
        static_name: None,
        decoded: None,
    }];
    for (name, start, end) in words {
        let member_idx = nodes.len();
        let key_idx = member_idx + 1;
        nodes[0].children.push(member_idx);
        nodes.push(MiniNode {
            facts: NodeFacts {
                kind: KindBits(1),
                field: FieldCode(0),
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset(start),
                    end: Offset(end),
                },
            },
            children: vec![key_idx],
            static_name: None,
            decoded: None,
        });
        nodes.push(MiniNode {
            facts: NodeFacts {
                kind: KindBits(2),
                field: FieldCode(1),
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset(start),
                    end: Offset(end),
                },
            },
            children: Vec::new(),
            static_name: Some(name.to_owned()),
            decoded: None,
        });
    }
    let provider = MiniProvider {
        nodes,
        escape_introducers: EscapeIntroducers::Backslash,
        parses: Cell::new(0),
    };
    let rule_keys = ["enum", "description", "$ref", "font-family", "eval"];

    for by_static_name in [false, true] {
        let plans: Vec<MatchPlan> = rule_keys
            .iter()
            .map(|key| parent::member_key_plan(key, by_static_name, true))
            .collect();
        let mut pack_hits = run_plans(&provider, &plans, source)?;
        pack_hits.sort_unstable();

        let mut single_hits = Vec::new();
        for (rule_idx, plan) in plans.iter().enumerate() {
            for (_, start, end) in run_plans(&provider, std::slice::from_ref(plan), source)? {
                single_hits.push((rule_idx, start, end));
            }
        }
        single_hits.sort_unstable();
        assert_eq!(pack_hits, single_hits);
        assert_eq!(pack_hits.len(), 5);
    }
    Ok(())
}

#[test]
fn string_decoded_rare_byte_screen_skips_plain_files_and_preserves_escaped_hits()
-> Result<(), DirectCompileError> {
    let plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: Vec::new(),
                edges: vec![StructuralEdge {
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
                }],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: vec![MatchCondition {
                left: MatchValue::Read(
                    Count(1),
                    MatchProperty::Fact(SyntaxProperty::StringDecoded),
                ),
                comparison: Comparison::Matches,
                right: MatchValue::Bytes(WordText::from(r"eval\(".to_owned())),
            }],
            or_groups: Vec::new(),
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let make_provider =
        |len: u32, decoded: &str, escape_introducers: EscapeIntroducers| MiniProvider {
            nodes: vec![
                MiniNode {
                    facts: NodeFacts {
                        kind: KindBits(1),
                        field: FieldCode(0),
                        tag: OperatorTag::Absent,
                        span: ByteSpan {
                            start: Offset(0),
                            end: Offset(len),
                        },
                    },
                    children: vec![1],
                    static_name: None,
                    decoded: None,
                },
                MiniNode {
                    facts: NodeFacts {
                        kind: KindBits(2),
                        field: FieldCode(1),
                        tag: OperatorTag::Absent,
                        span: ByteSpan {
                            start: Offset(0),
                            end: Offset(len),
                        },
                    },
                    children: Vec::new(),
                    static_name: None,
                    decoded: Some(decoded.to_owned()),
                },
            ],
            escape_introducers,
            parses: Cell::new(0),
        };

    // 1. Plain file without `(`, `\`, or `&` is screened out with 0 parses.
    let raw_src = b"plain description text";
    let plain_prov = make_provider(22, "plain description text", EscapeIntroducers::Backslash);
    let plain_hits = run_plans(&plain_prov, std::slice::from_ref(&plan), raw_src)?;
    assert_eq!(plain_hits.len(), 0);
    assert_eq!(plain_prov.parses.get(), 0);

    // 2. Backslash unicode escape `\u0028` bypasses literal `(` via `\` sentinel -> 1 hit!
    let esc_src = br"eval\u0028x";
    let esc_prov = make_provider(11, "eval(x", EscapeIntroducers::Backslash);
    let esc_hits = run_plans(&esc_prov, std::slice::from_ref(&plan), esc_src)?;
    assert_eq!(esc_prov.parses.get(), 1);
    assert_eq!(esc_hits.len(), 1);

    // 3. Under EscapeIntroducers::Backslash (no `&` sentinel), `&` alone screens out cleanly!
    let amp_only = b"a && b";
    let amp_prov = make_provider(6, "a && b", EscapeIntroducers::Backslash);
    let amp_hits = run_plans(&amp_prov, std::slice::from_ref(&plan), amp_only)?;
    assert_eq!(amp_prov.parses.get(), 0);
    assert_eq!(amp_hits.len(), 0);

    // 4. Under EscapeIntroducers::BackslashAndAmpersand, character entity `&#40;` hits via `&` sentinel!
    let entity_src = b"eval&#40;x";
    let entity_prov = make_provider(10, "eval(x", EscapeIntroducers::BackslashAndAmpersand);
    let entity_hits = run_plans(&entity_prov, &[plan], entity_src)?;
    assert_eq!(entity_prov.parses.get(), 1);
    assert_eq!(entity_hits.len(), 1);
    Ok(())
}

#[test]
fn keyed_child_with_sibling_pos_filter_rejects_and_unkeyed_join_enforces_equality()
-> Result<(), DirectCompileError> {
    let make_child_plan = |child_key: EdgeKey, keep_inline_join: bool| MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: Vec::new(),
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
                        navigation: Navigation::Child,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: child_key,
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(3)],
                            tests: Vec::new(),
                            edges: vec![
                                StructuralEdge {
                                    navigation: Navigation::After,
                                    through: EdgePath::Direct,
                                    seal: Seal::First,
                                    key: EdgeKey::Unkeyed,
                                    target: StructuralMatch {
                                        line_spatial: LineSpatialFilter::Any,
                                        element: MatchElement::Node,
                                        kinds: Vec::new(),
                                        tests: Vec::new(),
                                        edges: Vec::new(),
                                        capture: CaptureMode::Local,
                                    },
                                },
                                StructuralEdge {
                                    navigation: Navigation::Field(FieldCode(2)),
                                    through: EdgePath::Direct,
                                    seal: Seal::Exists,
                                    key: EdgeKey::Unkeyed,
                                    target: StructuralMatch {
                                        line_spatial: LineSpatialFilter::Any,
                                        element: MatchElement::Node,
                                        kinds: vec![KindBits(4)],
                                        tests: if keep_inline_join {
                                            vec![StructuralTest::Join {
                                                other_slot: Count(1),
                                                other_prop: MatchProperty::Fact(
                                                    SyntaxProperty::StaticName,
                                                ),
                                                self_prop: MatchProperty::Fact(
                                                    SyntaxProperty::StaticName,
                                                ),
                                                comparison: Comparison::Equal,
                                            }]
                                        } else {
                                            Vec::new()
                                        },
                                        edges: Vec::new(),
                                        capture: if keep_inline_join {
                                            CaptureMode::Local
                                        } else {
                                            CaptureMode::Operand(Count(2))
                                        },
                                    },
                                },
                            ],
                            capture: CaptureMode::Local,
                        },
                    },
                ],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: Vec::new(),
            or_groups: Vec::new(),
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };

    let build_provider = |lhs_name: &str, rhs_name: &str| MiniProvider {
        nodes: vec![
            // 0: root (kind 1) with children: [1 (field 1, kind 2), 2 (kind 3)]
            MiniNode {
                facts: NodeFacts {
                    kind: KindBits(1),
                    field: FieldCode(0),
                    tag: OperatorTag::Absent,
                    span: ByteSpan {
                        start: Offset(0),
                        end: Offset(10),
                    },
                },
                children: vec![1, 2],
                static_name: None,
                decoded: None,
            },
            // 1: earlier sibling (field 1, kind 2) with static_name = lhs_name
            MiniNode {
                facts: NodeFacts {
                    kind: KindBits(2),
                    field: FieldCode(1),
                    tag: OperatorTag::Absent,
                    span: ByteSpan {
                        start: Offset(0),
                        end: Offset(3),
                    },
                },
                children: Vec::new(),
                static_name: Some(lhs_name.to_owned()),
                decoded: None,
            },
            // 2: later sibling (kind 3) -> positional After(First) holds because node 1 precedes it!
            MiniNode {
                facts: NodeFacts {
                    kind: KindBits(3),
                    field: FieldCode(0),
                    tag: OperatorTag::Absent,
                    span: ByteSpan {
                        start: Offset(4),
                        end: Offset(10),
                    },
                },
                children: vec![3],
                static_name: None,
                decoded: None,
            },
            // 3: nested child (field 2, kind 4) with static_name = rhs_name
            MiniNode {
                facts: NodeFacts {
                    kind: KindBits(4),
                    field: FieldCode(2),
                    tag: OperatorTag::Absent,
                    span: ByteSpan {
                        start: Offset(5),
                        end: Offset(9),
                    },
                },
                children: Vec::new(),
                static_name: Some(rhs_name.to_owned()),
                decoded: None,
            },
        ],
        escape_introducers: EscapeIntroducers::None,
        parses: Cell::new(0),
    };

    // 1. Compiler MUST refuse a keyed Child edge when pos_filter != SibPosFilter::Any (never silently drop key).
    let invalid_keyed = make_child_plan(
        EdgeKey::Equal {
            sibling: Count(2),
            owner: Count(1),
            property: MatchProperty::Fact(SyntaxProperty::StaticName),
        },
        false,
    );
    let reject_prov = build_provider("alpha", "alpha");
    let err = run_plans(&reject_prov, &[invalid_keyed], b"alpha alpha");
    assert_eq!(err.err(), Some(DirectCompileError::CyclicEdgeKey));

    // 2. Unkeyed Child with pos_filter + preserved inline Join enforces equality strictly at runtime.
    let valid_plan = make_child_plan(EdgeKey::Unkeyed, true);

    // Unequal names MUST produce 0 hits even though the positional sibling check is satisfied.
    let unequal_prov = build_provider("alpha", "beta");
    let unequal_hits = run_plans(
        &unequal_prov,
        std::slice::from_ref(&valid_plan),
        b"alpha beta",
    )?;
    assert_eq!(unequal_hits.len(), 0);

    // Equal names with satisfied positional sibling check MUST produce 1 hit.
    let equal_prov = build_provider("alpha", "alpha");
    let equal_hits = run_plans(&equal_prov, &[valid_plan], b"alpha alpha")?;
    assert_eq!(equal_hits.len(), 1);
    Ok(())
}
