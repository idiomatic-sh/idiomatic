//! Multi-branch trie dispatch differential test and tree fixture.

use super::super::super::factory;
use super::super::super::interface::{
    DecisionDagInput, DecisionDagOutput, DecisionDagScratch, DecisionDagServicePort,
    DecisionDagSessionServicePort as _, ScopedGuardMask,
};
use crate::direct_match::concepts::compiler;
use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use crate::direct_match::concepts::screener::types::ActiveScreenView;
use crate::direct_match::concepts::vm_ir::schema::{
    BitWord, CLAUSE_FAST_GATE_EMPTY, ClauseId, SourceBytes, TRIE_EMPTY, TrieId,
};
use crate::direct_match::concepts::vm_trie::schema::{SplitKey, TrieNode};
use crate::direct_match::schema::DirectProgram;
use crate::direct_walk::schema::AncestorFrame;
use instrumentation::Off;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, DiagnosticSpanList, FieldChild, FileSemanticSummary,
    NodeFacts, NodeList, NodeLookup, NodeOperator, OperatorTag, ScopedDirectiveList, SemanticEdge,
    SiblingEdges, SyntaxFactBytes, SyntaxToken, SyntaxTokenList, TokenKindMasks, TokenSelection,
};
use ryo_language::walk::concepts::token_collector::factory as token_collector_factory;
use ryo_language::walk::concepts::token_collector::interface::TokenCollectorServicePort;
use ryo_language::{ByteSpan, Count, FieldCode, Flag, KindBits, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchElement, MatchExtent, MatchPlan, Navigation, Seal, StructuralEdge, StructuralFactValue,
    StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::WordText;
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use std::cell::Cell;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct MultiNode(usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct TargetNode(usize);

struct MultiDispatchReq<'a> {
    program: &'a DirectProgram,
    root_trie: TrieId,
    tree: &'a MultiTree,
    view: ActiveScreenView<'a>,
    anc: &'a [AncestorFrame<MultiNode>],
    src: &'a [u8],
}

fn run_multi_dispatch<D>(svc: &D, req: &MultiDispatchReq<'_>, out: &mut Vec<ClauseId>)
where
    D: DecisionDagServicePort,
{
    let mut scratch = svc.new_scratch();
    svc.reset_file(&mut scratch, Count(8));
    let mut session = D::Session::from((svc, &mut scratch, req.tree));
    let mut resumes = Vec::new();
    let mut hits = super::super::empty_hits();
    session
        .dispatch(
            req.view,
            DecisionDagInput {
                program: req.program,
                source: SourceBytes(req.src),
                ancestors: req.anc,
                root: MultiNode(0),
                root_facts: req.tree.node(MultiNode(0)),
                nbytes: SourceBytes(req.src),
                trie_id: req.root_trie,
                active_guards: ScopedGuardMask(0),
            },
            DecisionDagOutput {
                candidates: out,
                resumes: &mut resumes,
                hits: &mut hits,
            },
        )
        .expect("dispatch succeeds");
    out.extend(resumes.iter().map(|res| res.cid));
    out.extend(hits.headers.iter().map(|hdr| hdr.clause));
    out.sort_unstable();
}

fn compile_multi_branch_program() -> DirectProgram {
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
    let caps = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
        multi_valued_fields: MultiValuedFields::EMPTY,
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
    let svc = factory::new(Off);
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
        node: MultiNode(99),
        kind: KindBits(10),
    }];
    run_multi_dispatch(
        &svc,
        &MultiDispatchReq {
            program: &program,
            root_trie,
            tree: &tree_a,
            view: super::super::active_view(&admitted_all, &live_all),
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
        &svc,
        &MultiDispatchReq {
            program: &program,
            root_trie,
            tree: &tree_b,
            view: super::super::active_view(&admitted_all, &live_all),
            anc: &anc_10,
            src: b"alpha",
        },
        &mut out,
    );
    assert_eq!(out, vec![ClauseId(1), ClauseId(3)]);

    run_multi_dispatch(
        &svc,
        &MultiDispatchReq {
            program: &program,
            root_trie,
            tree: &tree_b,
            view: super::super::active_view(&admitted_subset, &live_all),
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
        node: MultiNode(99),
        kind: KindBits(11),
    }];
    run_multi_dispatch(
        &svc,
        &MultiDispatchReq {
            program: &program,
            root_trie,
            tree: &tree_c,
            view: super::super::active_view(&admitted_all, &live_all),
            anc: &anc_11,
            src: b"beta",
        },
        &mut out,
    );
    assert_eq!(out, vec![ClauseId(2), ClauseId(3)]);
}

struct MultiWalk;

impl<'a, V: PreorderVisitorServicePort<MultiNode> + 'a> From<(&'a MultiTree, &'a mut V)>
    for MultiWalk
{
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
    type Node = MultiNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = MultiWalk
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        MultiNode(0)
    }
    fn node(&self, node: Self::Node) -> NodeFacts {
        NodeFacts {
            kind: self.nodes[node.0].0,
            field: self.nodes[node.0].1,
            span: self.nodes[node.0].2,
            tag: OperatorTag::Absent,
        }
    }
    fn node_kind(&self, node: Self::Node) -> KindBits {
        self.nodes[node.0].0
    }
    fn is_leaf(&self, node: Self::Node) -> Flag {
        if self.nodes[node.0].4.is_empty() {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
    fn children(&self, node: Self::Node, out: &mut NodeList<Self::Node>) {
        out.0
            .extend(self.nodes[node.0].4.iter().copied().map(MultiNode));
    }
    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        let mut found = FieldChild::Absent;
        for &child in &self.nodes[node.0].4 {
            if self.nodes[child].1 == field {
                found = match found {
                    FieldChild::Absent => FieldChild::Single(MultiNode(child)),
                    FieldChild::Single(_) | FieldChild::Multiple => return FieldChild::Multiple,
                };
            }
        }
        found
    }
    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut NodeList<Self::Node>) {
        for &child in &self.nodes[node.0].4 {
            if self.nodes[child].1 == field {
                out.0.push(MultiNode(child));
            }
        }
    }
    fn sibling_edges(&self, _: Self::Node) -> SiblingEdges {
        SiblingEdges::Neither
    }
    fn operator(&self, _: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }
    fn tokens(&self, _: Self::Node, _: TokenSelection, _: &mut SyntaxTokenList) {}
    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        if property == SyntaxProperty::StaticName && !self.nodes[node.0].3.is_empty() {
            Ok(SyntaxValue::Text(self.nodes[node.0].3.into()))
        } else {
            Ok(SyntaxValue::Absent)
        }
    }
    fn fact_bytes(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        if property == SyntaxProperty::StaticName && !self.nodes[node.0].3.is_empty() {
            Ok(SyntaxFactBytes::Borrowed(ByteSlice::from(
                self.nodes[node.0].3.as_bytes(),
            )))
        } else {
            Ok(SyntaxFactBytes::Absent)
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
    fn semantic_diagnostics(&self, _: &mut DiagnosticSpanList) {}
    fn has_token_kind(&self, _: KindBits) -> Flag {
        Flag::Lowered
    }
    fn comments(&self) -> &[RawComment] {
        &[]
    }
    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }
    fn scoped_directives(&self, _out: &mut ScopedDirectiveList) {}
    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }
    fn binding_nodes(&self, _filter: BindingNodeFilter, _out: &mut NodeList<Self::Node>) {}
    fn flow_region(&self, _: Self::Node) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Library)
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
}

struct TargetTree {
    fact_calls: Cell<usize>,
    with_bytes_calls: Cell<usize>,
}

struct NoopTargetWalk;

impl<'a, V: PreorderVisitorServicePort<TargetNode>> From<(&'a TargetTree, &'a mut V)>
    for NoopTargetWalk
{
    fn from(_: (&'a TargetTree, &'a mut V)) -> Self {
        Self
    }
}

impl PreorderWalkServicePort for NoopTargetWalk {
    fn run(self) -> Result<(), WalkError> {
        Ok(())
    }
}

impl SyntaxTreeServicePort for TargetTree {
    type Node = TargetNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = NoopTargetWalk
    where
        Self: 'a;
    fn root(&self) -> Self::Node {
        TargetNode(0)
    }
    fn node(&self, _: Self::Node) -> NodeFacts {
        NodeFacts {
            kind: KindBits(1),
            field: FieldCode(0),
            span: ByteSpan {
                start: Offset(0),
                end: Offset(4),
            },
            tag: OperatorTag::Absent,
        }
    }
    fn node_kind(&self, _: Self::Node) -> KindBits {
        KindBits(1)
    }
    fn is_leaf(&self, _: Self::Node) -> Flag {
        Flag::Raised
    }
    fn sibling_edges(&self, _: Self::Node) -> SiblingEdges {
        SiblingEdges::Neither
    }
    fn operator(&self, _: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }
    fn children(&self, _: Self::Node, _: &mut NodeList<Self::Node>) {}
    fn field_children(&self, _: Self::Node, _: FieldCode, _: &mut NodeList<Self::Node>) {}
    fn field_child(&self, _: Self::Node, _: FieldCode) -> FieldChild<Self::Node> {
        FieldChild::Absent
    }
    fn tokens(&self, _: Self::Node, _: TokenSelection, _: &mut SyntaxTokenList) {}
    fn fact(&self, _: Self::Node, _: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        self.fact_calls.set(self.fact_calls.get() + 1);
        Ok(SyntaxValue::Text("eval".into()))
    }
    fn fact_bytes(
        &self,
        _: Self::Node,
        property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        if property == SyntaxProperty::BindingTarget {
            self.with_bytes_calls.set(self.with_bytes_calls.get() + 1);
            return Ok(SyntaxFactBytes::Borrowed(ByteSlice::from(
                b"eval".as_slice(),
            )));
        }
        Ok(SyntaxFactBytes::Absent)
    }
    fn token_fact(
        &self,
        _: Self::Node,
        _: SyntaxToken,
        _: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Ok(SyntaxValue::Absent)
    }
    fn semantic_diagnostics(&self, _: &mut DiagnosticSpanList) {}
    fn has_token_kind(&self, _: KindBits) -> Flag {
        Flag::Lowered
    }
    fn comments(&self) -> &[RawComment] {
        &[]
    }
    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }
    fn scoped_directives(&self, _out: &mut ScopedDirectiveList) {}
    fn semantic_summary(&self) -> FileSemanticSummary {
        FileSemanticSummary::Unsupported
    }
    fn binding_nodes(&self, _filter: BindingNodeFilter, _out: &mut NodeList<Self::Node>) {}
    fn flow_region(&self, _: Self::Node) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Library)
    }
    fn span_tokens(&self, _: Self::Node, _: ByteSpan, _: TokenSelection, _: &mut SyntaxTokenList) {}
    fn file_tokens(&self, _: TokenSelection, _: &mut SyntaxTokenList) {}
    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }
    fn token_kind_masks(&self) -> TokenKindMasks {
        TokenKindMasks::UNSUPPORTED
    }
    fn semantic_edge(&self, _: Self::Node, _: SemanticEdge) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }
    fn semantic_edge_with_ancestors(
        &self,
        _: Self::Node,
        _: SemanticEdge,
        _: &mut NodeList<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }
    fn has_semantic_edge(&self, _: Self::Node, _: SemanticEdge) -> Flag {
        Flag::Lowered
    }
}

#[test]
fn binding_target_text_split_uses_with_fact_bytes_and_skips_fact_alloc() {
    let comp = compiler::factory::new(Off);
    let caps = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
        multi_valued_fields: MultiValuedFields::EMPTY,
    };
    let mut program = comp
        .compile_with_capabilities(&[], caps, &[])
        .expect("empty program compiles");
    let text_trie = super::super::test_text_trie_one(b"eval", TrieId(0));
    Arc::make_mut(&mut program.body).trie_arena = Box::new([
        TrieNode::SingleLeaf {
            cid: 0,
            word: 0,
            bit: 1_u64,
            gate: CLAUSE_FAST_GATE_EMPTY,
        },
        TrieNode::Split {
            key: SplitKey::BindingTargetText(text_trie),
            wildcard: TRIE_EMPTY,
        },
    ]);
    let target_tree = TargetTree {
        fact_calls: Cell::new(0),
        with_bytes_calls: Cell::new(0),
    };
    let svc = factory::new(Off);
    let mut scratch = svc.new_scratch();
    svc.reset_file(&mut scratch, Count(1));
    run_target_tree_dispatch(&svc, &mut scratch, &target_tree, &program);
    assert_eq!(target_tree.with_bytes_calls.get(), 1);
    assert_eq!(
        target_tree.fact_calls.get(),
        0,
        "SplitKey::BindingTargetText must use zero-alloc with_fact_bytes instead of tree.fact"
    );
}

fn run_target_tree_dispatch<D: DecisionDagServicePort>(
    svc: &D,
    scratch: &mut DecisionDagScratch,
    target_tree: &TargetTree,
    program: &DirectProgram,
) {
    let mut session = D::Session::from((svc, scratch, target_tree));
    let mut out = Vec::new();
    let mut resumes = Vec::new();
    let mut hits = super::super::empty_hits();
    let admitted = [BitWord(1_u64)];
    let live = [BitWord(0b11_u64)];
    session
        .dispatch(
            super::super::active_view(&admitted, &live),
            DecisionDagInput {
                program,
                source: SourceBytes(b"eval"),
                ancestors: &[],
                root: TargetNode(0),
                root_facts: target_tree.node(TargetNode(0)),
                nbytes: SourceBytes(b"eval"),
                trie_id: TrieId(1),
                active_guards: ScopedGuardMask(0),
            },
            DecisionDagOutput {
                candidates: &mut out,
                resumes: &mut resumes,
                hits: &mut hits,
            },
        )
        .expect("dispatch succeeds");
    assert_eq!(out, vec![ClauseId(0)]);
}
