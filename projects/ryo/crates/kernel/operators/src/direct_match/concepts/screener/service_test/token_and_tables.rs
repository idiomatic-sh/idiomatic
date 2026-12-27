//! Token-root precheck, SWAR control-byte scan, and delta table cache tests for `ScreenerService`.

use super::super::constants::KF_ACTIVE;
use super::super::factory;
use super::super::interface::{ScreenerServicePort, ScreenerTableSessionServicePort as _};
use super::super::service::{ScreenerService, scan_rare_ctrl_for_test};
use super::super::types::{ScreenerScratch, TokenRootPlan};
use super::test_caps;
use crate::direct_match::concepts::compiler;
use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use crate::direct_match::concepts::evaluator;
use crate::direct_match::concepts::flow_reachability;
use crate::direct_match::schema::{DirectProgram, SourceBytes};
use instrumentation::Off;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, FactBytesMatch, FieldChild, FileSemanticSummary, KindMask,
    NodeFacts, NodeLookup, NodeOperator, OperatorTag, ScopedDirective, SemanticEdge, SiblingEdges,
    SyntaxToken, TokenKindMasks, TokenSelection, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause, MatchElement,
    MatchExtent, MatchPlan, Navigation, Seal, StructuralEdge, StructuralMatch, StructuralTest,
};
use ryo_ryoql::query_tokens::types::WordText;

struct StubPreorder<'a, V>(&'a TokenStreamTree, &'a mut V);

impl<'a, V> From<(&'a TokenStreamTree, &'a mut V)> for StubPreorder<'a, V> {
    fn from((tree, visitor): (&'a TokenStreamTree, &'a mut V)) -> Self {
        Self(tree, visitor)
    }
}

impl<V> PreorderWalkServicePort for StubPreorder<'_, V>
where
    V: PreorderVisitorServicePort<u32>,
{
    fn run(self) -> Result<(), WalkError> {
        let StubPreorder(_tree, _visitor) = self;
        Ok(())
    }
}

struct TokenStreamTree {
    tokens: Vec<SyntaxToken>,
    masks: TokenKindMasks,
}

impl TokenStreamTree {
    fn from_source(src: &[u8], lpar_kind: KindBits, other_kind: KindBits) -> Self {
        let mut tokens = Vec::new();
        let mut present = KindMask::EMPTY;
        let mut adjacent = KindMask::EMPTY;
        let mut prev_kind = KindBits(u16::MAX);
        for (idx, &byte) in src.iter().enumerate() {
            let kind = if byte == b'(' { lpar_kind } else { other_kind };
            let start = u32::try_from(idx).unwrap_or(0);
            tokens.push(SyntaxToken {
                kind,
                field: FieldCode(0),
                span: ByteSpan {
                    start: Offset(start),
                    end: Offset(start + 1),
                },
                significance: TokenSignificance::Significant,
            });
            present.extend([kind]);
            if prev_kind == kind {
                adjacent.extend([kind]);
            }
            prev_kind = kind;
        }
        Self {
            tokens,
            masks: TokenKindMasks::supported(present, adjacent),
        }
    }
}

impl SyntaxTreeServicePort for TokenStreamTree {
    type Node = u32;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = StubPreorder<'a, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        0
    }

    fn is_leaf(&self, _node: Self::Node) -> Flag {
        Flag::Raised
    }

    fn node(&self, _node: Self::Node) -> NodeFacts {
        NodeFacts {
            kind: KindBits(1),
            field: FieldCode(0),
            span: ByteSpan {
                start: Offset(0),
                end: Offset(0),
            },
            tag: OperatorTag::Absent,
        }
    }

    fn field_child(&self, _node: Self::Node, _field: FieldCode) -> FieldChild<Self::Node> {
        FieldChild::Absent
    }

    fn field_children(&self, _node: Self::Node, _field: FieldCode, _out: &mut Vec<Self::Node>) {}

    fn children(&self, _node: Self::Node, _out: &mut Vec<Self::Node>) {}

    fn sibling_edges(&self, _node: Self::Node) -> SiblingEdges {
        SiblingEdges::Neither
    }

    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }

    fn tokens(&self, _node: Self::Node, _selection: TokenSelection, _out: &mut Vec<SyntaxToken>) {}

    fn has_token_kind(&self, kind: KindBits) -> Flag {
        self.masks.present[kind]
    }

    fn absent_node_mask(&self) -> AbsentNodeMask {
        AbsentNodeMask::Unsupported
    }

    fn token_kind_masks(&self) -> TokenKindMasks {
        self.masks
    }

    fn fact(&self, _node: Self::Node, _property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        Ok(SyntaxValue::Absent)
    }

    fn with_fact_bytes<R>(
        &self,
        _node: Self::Node,
        _property: SyntaxProperty,
        _inspect: impl FnMut(&[u8]) -> R,
    ) -> Result<FactBytesMatch<R>, WalkError> {
        Ok(FactBytesMatch::Absent)
    }

    fn token_fact(
        &self,
        _owner: Self::Node,
        _token: SyntaxToken,
        _property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        Ok(SyntaxValue::Absent)
    }

    fn comments(&self) -> &[RawComment] {
        &[]
    }

    fn logical_line_end(&self, offset: Offset) -> Offset {
        offset
    }

    fn node_kind(&self, _node: Self::Node) -> KindBits {
        KindBits(1)
    }

    fn span_tokens(
        &self,
        _node: Self::Node,
        _span: ByteSpan,
        _selection: TokenSelection,
        _out: &mut Vec<SyntaxToken>,
    ) {
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut Vec<SyntaxToken>) {
        match selection {
            TokenSelection::All | TokenSelection::SignificantOnly => {
                out.extend_from_slice(&self.tokens);
            }
            TokenSelection::Only(mask) => {
                for &tok in &self.tokens {
                    if mask[tok.kind] == Flag::Raised {
                        out.push(tok);
                    }
                }
            }
        }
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

    fn binding_nodes(&self, _filter: BindingNodeFilter, _out: &mut Vec<Self::Node>) {}

    fn flow_region(&self, _node: Self::Node) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Library)
    }

    fn semantic_diagnostics(&self, _out: &mut Vec<ByteSpan>) {}
}

fn prepare_for_tree<S>(
    screener: &S,
    scratch: &mut ScreenerScratch,
    tree: &TokenStreamTree,
    program: &DirectProgram,
    source: SourceBytes<'_>,
) -> TokenRootPlan
where
    S: ScreenerServicePort,
{
    let mut session = S::TableSession::from((screener, scratch, tree));
    session.prepare_tables(program, source)
}

#[test]
fn adjacent_token_root_precheck_prunes_non_adjacent_tokens_from_active_spans() {
    let lpar = KindBits(10);
    let ident = KindBits(11);
    let comp = compiler::factory::new(Off);
    let plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Token,
                kinds: vec![lpar],
                tests: vec![StructuralTest::Source(WordText::from("("))],
                edges: vec![StructuralEdge {
                    navigation: Navigation::Prior,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Token,
                        kinds: vec![lpar],
                        tests: Vec::new(),
                        edges: Vec::new(),
                        capture: CaptureMode::Local,
                    },
                }],
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: Vec::new(),
            or_groups: Vec::new(),
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let prog = comp
        .compile_with_capabilities(&[], test_caps(), &[plan])
        .expect("compile adjacent token-root plan");

    let eval = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let screener = factory::new(eval, Off);
    let mut scratch = screener.new_scratch();

    let src_one_pair = b"(a(b(c(d(e(f((g(h(i(j";
    assert_eq!(
        screener.screen_file(
            &mut scratch,
            &prog,
            "one_pair.py".into(),
            SourceBytes(src_one_pair)
        ),
        Flag::Raised
    );
    let tree_one_pair = TokenStreamTree::from_source(src_one_pair, lpar, ident);
    let hit_plan = prepare_for_tree(
        &screener,
        &mut scratch,
        &tree_one_pair,
        &prog,
        SourceBytes(src_one_pair),
    );
    assert_eq!(hit_plan.check_tokens, Flag::Raised);
    let hit_view = screener.active_view(&scratch);
    assert_eq!(hit_view.has_exact_tok_spans, Flag::Raised);
    assert_eq!(
        hit_view.active_tok_spans,
        &[ByteSpan {
            start: Offset(13),
            end: Offset(14),
        }],
        "only the second `(` of the single adjacent `((` pair may survive into active_tok_spans"
    );

    let src_no_pair = b"(a(b(c(d(e(f(g(h(i(j";
    assert_eq!(
        screener.screen_file(
            &mut scratch,
            &prog,
            "no_pair.py".into(),
            SourceBytes(src_no_pair)
        ),
        Flag::Raised
    );
    let tree_no_pair = TokenStreamTree::from_source(src_no_pair, lpar, ident);
    let empty_plan = prepare_for_tree(
        &screener,
        &mut scratch,
        &tree_no_pair,
        &prog,
        SourceBytes(src_no_pair),
    );
    assert_eq!(empty_plan.check_tokens, Flag::Lowered);
    let empty_view = screener.active_view(&scratch);
    assert_eq!(empty_view.has_exact_tok_spans, Flag::Lowered);
    assert_eq!(empty_view.active_tok_spans, []);
}

#[test]
fn swar_ctrl_scan_handles_all_bytes_without_borrow() {
    for byte in 0_u8..=u8::MAX {
        for pad in 0_usize..8_usize {
            let mut buf = vec![b'a'; pad];
            buf.push(byte);
            buf.extend_from_slice(b"\n\t\rxyz");
            let (mask, non_ascii) = scan_rare_ctrl_for_test(SourceBytes(&buf));
            let expected_non_ascii = if byte >= 0x80 {
                Flag::Raised
            } else {
                Flag::Lowered
            };
            let expected_mask = if byte < 32 && !matches!(byte, b'\t' | b'\n' | b'\r') {
                1_u32 << byte
            } else {
                0_u32
            };
            assert_eq!(non_ascii, expected_non_ascii, "byte={byte:#x} pad={pad}");
            assert_eq!(mask, expected_mask, "byte={byte:#x} pad={pad}");
        }
    }
    let (borrow_mask, borrow_na) = scan_rare_ctrl_for_test(SourceBytes(b"\n\x0b\n\n\n\n\n\n"));
    assert_eq!(borrow_mask, 1_u32 << 0x0b_u32);
    assert_eq!(borrow_na, Flag::Lowered);
}

#[test]
fn prepare_tables_caches_delta_state_across_files() {
    let comp = compiler::factory::new(Off);
    let plans = vec![
        MatchPlan {
            first: MatchClause {
                root: StructuralMatch {
                    line_spatial: LineSpatialFilter::Any,
                    element: MatchElement::Node,
                    kinds: vec![KindBits(1)],
                    tests: Vec::new(),
                    edges: Vec::new(),
                    capture: CaptureMode::Project,
                },
                extent: MatchExtent::Single,
                conditions: Vec::new(),
                or_groups: Vec::new(),
                suppression: EmissionPolicy::Unconditional,
            },
            alternatives: Vec::new(),
        },
        MatchPlan {
            first: MatchClause {
                root: StructuralMatch {
                    line_spatial: LineSpatialFilter::Any,
                    element: MatchElement::Node,
                    kinds: vec![KindBits(2)],
                    tests: vec![StructuralTest::Source(WordText::from("rare_delta_token"))],
                    edges: Vec::new(),
                    capture: CaptureMode::Project,
                },
                extent: MatchExtent::Single,
                conditions: Vec::new(),
                or_groups: Vec::new(),
                suppression: EmissionPolicy::Unconditional,
            },
            alternatives: Vec::new(),
        },
    ];
    let prog = comp
        .compile_with_capabilities(&[], test_caps(), &plans)
        .expect("compile delta cache test pack");
    assert_ne!(prog.body.base_admit.program_id, 0);

    let eval = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let screener = ScreenerService::new(eval, Off);
    let mut scratch = screener.new_scratch();
    let tree = TokenStreamTree::from_source(b"plain", KindBits(10), KindBits(11));

    assert_eq!(
        screener.screen_file(&mut scratch, &prog, "a.rs".into(), SourceBytes(b"plain")),
        Flag::Raised
    );
    let _p1 = prepare_for_tree(&screener, &mut scratch, &tree, &prog, SourceBytes(b"plain"));
    assert_eq!(
        scratch.cached_tables_program_for_test(),
        prog.body.base_admit.program_id
    );
    assert_eq!(
        screener.active_view(&scratch).kind_flags[2].0 & KF_ACTIVE,
        0
    );

    assert_eq!(
        screener.screen_file(&mut scratch, &prog, "b.rs".into(), SourceBytes(b"other")),
        Flag::Raised
    );
    let _p2 = prepare_for_tree(&screener, &mut scratch, &tree, &prog, SourceBytes(b"other"));
    assert_eq!(
        screener.active_view(&scratch).kind_flags[2].0 & KF_ACTIVE,
        0
    );

    let hit_src = b"rare_delta_token";
    assert_eq!(
        screener.screen_file(&mut scratch, &prog, "c.rs".into(), SourceBytes(hit_src)),
        Flag::Raised
    );
    let _p3 = prepare_for_tree(&screener, &mut scratch, &tree, &prog, SourceBytes(hit_src));
    assert_ne!(
        screener.active_view(&scratch).kind_flags[2].0 & KF_ACTIVE,
        0
    );
}
