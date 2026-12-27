//! Multi-branch trie dispatch differential test and tree fixture.

use super::super::factory;
use super::super::interface::{
    TrieDispatchInput, TrieDispatchServicePort, TrieDispatchSessionServicePort as _,
};
use super::active_view;
use crate::direct_match::concepts::compiler;
use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use crate::direct_match::concepts::screener::types::ActiveScreenView;
use crate::direct_match::concepts::vm_ir::schema::{TRIE_EMPTY, TrieId};
use crate::direct_match::schema::{BitWord, ClauseId, DirectProgram, SourceBytes};
use crate::direct_walk::schema::AncestorFrame;
use instrumentation::Off;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, AnnotationKind, FactBytesMatch, FieldChild, NodeFacts, NodeLookup,
    NodeOperator, OperatorTag, SemanticEdge, SiblingEdges, SyntaxToken, TokenKindMasks,
    TokenSelection,
};
use ryo_language::walk::concepts::syntax_tree::service::{
    collect_file_tokens, collect_span_tokens,
};
use ryo_language::{ByteSpan, Count, FieldCode, Flag, KindBits, Offset, SyntaxProperty};

struct MultiDispatchReq<'a> {
    program: &'a DirectProgram,
    root_trie: TrieId,
    tree: &'a MultiTree,
    view: ActiveScreenView<'a>,
    anc: &'a [AncestorFrame<usize>],
    src: &'a [u8],
}

fn run_multi_dispatch<D>(svc: &mut D, req: &MultiDispatchReq<'_>, out: &mut Vec<ClauseId>)
where
    D: TrieDispatchServicePort,
{
    svc.reset_file(Count(8));
    let mut session = D::Session::from((svc, req.tree));
    session
        .dispatch(
            req.view,
            TrieDispatchInput {
                program: req.program,
                source: SourceBytes(req.src),
                ancestors: req.anc,
                root: 0,
                root_facts: req.tree.node(0),
                nbytes: SourceBytes(req.src),
                trie_id: req.root_trie,
            },
            out,
        )
        .expect("dispatch succeeds");
    out.sort_unstable();
}

fn compile_multi_branch_program() -> DirectProgram {
    use ryo_plan::pattern_plan::types::{
        CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
        MatchElement, MatchExtent, MatchPlan, Navigation, Seal, StructuralEdge,
        StructuralFactValue, StructuralMatch, StructuralTest,
    };
    use ryo_ryoql::query_tokens::types::WordText;

    let compiler = compiler::factory::new(Off);
    let make_parent_field_plan = |parent_kind: u16, field_kind: u16, name: &str| MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![StructuralTest::Fact {
                    property: SyntaxProperty::StaticName,
                    comparison: Comparison::Equal,
                    value: StructuralFactValue::Bytes(WordText::from(name)),
                }],
                edges: vec![
                    StructuralEdge {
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
                    },
                    StructuralEdge {
                        navigation: Navigation::Field(FieldCode(1)),
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Unkeyed,
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(field_kind)],
                            tests: Vec::new(),
                            edges: Vec::new(),
                            capture: CaptureMode::Local,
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
    };
    let plans = vec![
        make_parent_field_plan(10, 20, "alpha"),
        make_parent_field_plan(10, 21, "alpha"),
        make_parent_field_plan(11, 20, "beta"),
        MatchPlan {
            first: MatchClause {
                root: StructuralMatch {
                    line_spatial: LineSpatialFilter::Any,
                    element: MatchElement::Node,
                    kinds: vec![KindBits(2)],
                    tests: Vec::new(),
                    edges: Vec::new(),
                    capture: CaptureMode::Project,
                },
                conditions: Vec::new(),
                or_groups: Vec::new(),
                extent: MatchExtent::Single,
                suppression: EmissionPolicy::Unconditional,
            },
            alternatives: Vec::new(),
        },
    ];
    let caps = ryo_relations::description::types::ProviderCapabilities {
        supported_properties: ryo_relations::description::types::SyntaxPropertyMask::ALL,
        token_properties: ryo_relations::description::types::SyntaxPropertyMask::ALL,
        static_name_raw_bytes: ryo_relations::description::types::RawNameNormalization::Normalized,
        string_decoded_source: ryo_relations::description::types::StringDecodedSource::LocalSpan,
        multi_valued_fields: ryo_relations::description::types::MultiValuedFields::EMPTY,
    };
    compiler
        .compile_with_capabilities(&[], caps, &plans)
        .expect("compile multi-branch trie")
}

#[test]
fn unified_trie_loop_handles_compiled_multi_branch_shapes_and_repeated_reuse() {
    let program = compile_multi_branch_program();
    let root_trie = program.body.kind_tries[2];
    assert_ne!(root_trie, TRIE_EMPTY);

    let words_c = program.body.clauses.len().div_ceil(64).max(1);
    let words_t = program.body.trie_arena.len().div_ceil(64).max(1);
    let admitted_all = vec![BitWord(u64::MAX); words_c];
    let live_all = vec![BitWord(u64::MAX); words_t];
    let admitted_subset = vec![BitWord(0b1001_u64); words_c];
    let mut svc = factory::new(Off);
    let mut out = Vec::new();
    let span5 = ByteSpan {
        start: Offset::from(0_u32),
        end: Offset::from(5_u32),
    };
    let span4 = ByteSpan {
        start: Offset::from(0_u32),
        end: Offset::from(4_u32),
    };

    let tree_a = MultiTree {
        nodes: vec![
            (KindBits(2), FieldCode(0), span5, "alpha", vec![1]),
            (KindBits(20), FieldCode(1), span5, "", Vec::new()),
        ],
    };
    let anc_10 = [AncestorFrame {
        node: 99,
        kind: KindBits(10),
    }];
    run_multi_dispatch(
        &mut svc,
        &MultiDispatchReq {
            program: &program,
            root_trie,
            tree: &tree_a,
            view: active_view(&admitted_all, &live_all),
            anc: &anc_10,
            src: b"alpha",
        },
        &mut out,
    );
    assert_eq!(out, vec![ClauseId(0), ClauseId(3)]);

    let tree_b = MultiTree {
        nodes: vec![
            (KindBits(2), FieldCode(0), span5, "alpha", vec![1]),
            (KindBits(21), FieldCode(1), span5, "", Vec::new()),
        ],
    };
    run_multi_dispatch(
        &mut svc,
        &MultiDispatchReq {
            program: &program,
            root_trie,
            tree: &tree_b,
            view: active_view(&admitted_all, &live_all),
            anc: &anc_10,
            src: b"alpha",
        },
        &mut out,
    );
    assert_eq!(out, vec![ClauseId(1), ClauseId(3)]);

    run_multi_dispatch(
        &mut svc,
        &MultiDispatchReq {
            program: &program,
            root_trie,
            tree: &tree_b,
            view: active_view(&admitted_subset, &live_all),
            anc: &anc_10,
            src: b"alpha",
        },
        &mut out,
    );
    assert_eq!(out, vec![ClauseId(3)]);

    let tree_c = MultiTree {
        nodes: vec![
            (KindBits(2), FieldCode(0), span4, "beta", vec![1]),
            (KindBits(20), FieldCode(1), span4, "", Vec::new()),
        ],
    };
    let anc_11 = [AncestorFrame {
        node: 99,
        kind: KindBits(11),
    }];
    run_multi_dispatch(
        &mut svc,
        &MultiDispatchReq {
            program: &program,
            root_trie,
            tree: &tree_c,
            view: active_view(&admitted_all, &live_all),
            anc: &anc_11,
            src: b"beta",
        },
        &mut out,
    );
    assert_eq!(out, vec![ClauseId(2), ClauseId(3)]);
}

struct MultiWalk;

impl<'a, V: PreorderVisitorServicePort<usize> + 'a> From<(&'a MultiTree, &'a mut V)> for MultiWalk {
    fn from((_tree, _visitor): (&'a MultiTree, &'a mut V)) -> Self {
        Self
    }
}

impl PreorderWalkServicePort for MultiWalk {
    fn run(self) -> Result<(), WalkError> {
        Ok(())
    }
}

struct MultiTree {
    nodes: Vec<(KindBits, FieldCode, ByteSpan, &'static str, Vec<usize>)>,
}

impl SyntaxTreeServicePort for MultiTree {
    type Node = usize;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = MultiWalk
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        0
    }
    fn node(&self, node: Self::Node) -> NodeFacts {
        NodeFacts {
            kind: self.nodes[node].0,
            field: self.nodes[node].1,
            span: self.nodes[node].2,
            tag: OperatorTag::Absent,
        }
    }
    fn node_kind(&self, node: Self::Node) -> KindBits {
        self.nodes[node].0
    }
    fn is_leaf(&self, node: Self::Node) -> Flag {
        if self.nodes[node].4.is_empty() {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
    fn children(&self, node: Self::Node, out: &mut Vec<Self::Node>) {
        out.extend_from_slice(&self.nodes[node].4);
    }
    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        let mut found = FieldChild::Absent;
        for &child in &self.nodes[node].4 {
            if self.nodes[child].1 == field {
                found = match found {
                    FieldChild::Absent => FieldChild::Single(child),
                    FieldChild::Single(_) | FieldChild::Multiple => return FieldChild::Multiple,
                };
            }
        }
        found
    }
    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut Vec<Self::Node>) {
        for &child in &self.nodes[node].4 {
            if self.nodes[child].1 == field {
                out.push(child);
            }
        }
    }
    fn sibling_edges(&self, _: Self::Node) -> SiblingEdges {
        SiblingEdges::Neither
    }
    fn operator(&self, _: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }
    fn tokens(&self, _: Self::Node, _: TokenSelection, _: &mut Vec<SyntaxToken>) {}
    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        if property == SyntaxProperty::StaticName && !self.nodes[node].3.is_empty() {
            Ok(SyntaxValue::Text(self.nodes[node].3.into()))
        } else {
            Ok(SyntaxValue::Absent)
        }
    }
    fn with_fact_bytes<R>(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
        mut inspect: impl FnMut(&[u8]) -> R,
    ) -> Result<FactBytesMatch<R>, WalkError> {
        if property == SyntaxProperty::StaticName && !self.nodes[node].3.is_empty() {
            Ok(FactBytesMatch::Found(inspect(
                self.nodes[node].3.as_bytes(),
            )))
        } else {
            Ok(FactBytesMatch::Absent)
        }
    }
    fn token_fact(
        &self,
        _: Self::Node,
        _: SyntaxToken,
        _: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Ok(SyntaxValue::Absent)
    }
    fn semantic_diagnostics(&self, _: &mut Vec<ByteSpan>) {}
    fn has_token_kind(&self, _: KindBits) -> Flag {
        Flag::Lowered
    }
    fn comments(&self) -> &[RawComment] {
        &[]
    }
    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }
    fn annotation_kind(&self) -> AnnotationKind {
        AnnotationKind::Absent
    }
    fn flow_region(&self, _: Self::Node) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Library)
    }
    fn span_tokens(
        &self,
        node: Self::Node,
        _span: ByteSpan,
        selection: TokenSelection,
        out: &mut Vec<SyntaxToken>,
    ) {
        collect_span_tokens(self, node, selection, out);
    }
    fn file_tokens(&self, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        collect_file_tokens(self, selection, out);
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
        _ancestors: &mut Vec<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }
    fn has_semantic_edge(&self, _node: Self::Node, _edge: SemanticEdge) -> Flag {
        Flag::Lowered
    }
}
