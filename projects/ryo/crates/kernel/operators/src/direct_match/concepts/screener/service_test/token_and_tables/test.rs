//! Token-root precheck, SWAR control-byte scan, and delta table cache tests for `ScreenerService`.

use super::super::super::constants::{KF_ACTIVE, KF_DESCEND};
use super::super::super::factory;
use super::super::super::interface::{ScreenerServicePort, ScreenerTableSessionServicePort as _};
use super::super::super::service as screener_service;
use super::super::super::types::{ScreenScratch, TokenRootPlan};
use crate::direct_match::concepts::compiler;
use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use crate::direct_match::concepts::evaluator;
use crate::direct_match::concepts::flow_reachability;
use crate::direct_match::concepts::vm_ir::schema::SourceBytes;
use crate::direct_match::schema::DirectProgram;
use instrumentation::Off;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, DiagnosticSpanList, FieldChild, FileSemanticSummary,
    KindMask, NodeFacts, NodeList, NodeLookup, NodeOperator, OperatorTag, ScopedDirectiveList,
    SemanticEdge, SiblingEdges, SyntaxFactBytes, SyntaxToken, SyntaxTokenList, TokenKindMasks,
    TokenSelection, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, Flag, GrammarClosure, KindBits, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchElement, MatchExtent, MatchPlan, Navigation, Seal, StructuralEdge, StructuralFactValue,
    StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::BindingRootSupport;
use ryo_relations::description::types::WordText;
use std::cell::Cell;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct TokenStreamNode(u32);

struct StubPreorder<'a, V>(&'a TokenStreamTree, &'a mut V);

impl<'a, V> From<(&'a TokenStreamTree, &'a mut V)> for StubPreorder<'a, V> {
    fn from((tree, visitor): (&'a TokenStreamTree, &'a mut V)) -> Self {
        Self(tree, visitor)
    }
}

impl<V> PreorderWalkServicePort for StubPreorder<'_, V>
where
    V: PreorderVisitorServicePort<TokenStreamNode>,
{
    fn run(self) -> Result<(), WalkError> {
        let StubPreorder(_tree, _visitor) = self;
        Ok(())
    }
}

struct TokenStreamTree {
    tokens: Vec<SyntaxToken>,
    masks: TokenKindMasks,
    absent_nodes: AbsentNodeMask,
    semantic_summary_calls: Cell<usize>,
    file_tokens_calls: Cell<usize>,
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
            absent_nodes: AbsentNodeMask::Unsupported,
            semantic_summary_calls: Cell::new(0),
            file_tokens_calls: Cell::new(0),
        }
    }

    fn with_absent_nodes(mut self, absent: KindMask) -> Self {
        self.absent_nodes = AbsentNodeMask::Supported(absent);
        self
    }
}

impl SyntaxTreeServicePort for TokenStreamTree {
    type Node = TokenStreamNode;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = StubPreorder<'a, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        TokenStreamNode(0)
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

    fn field_children(
        &self,
        _node: Self::Node,
        _field: FieldCode,
        _out: &mut NodeList<Self::Node>,
    ) {
    }

    fn children(&self, _node: Self::Node, _out: &mut NodeList<Self::Node>) {}

    fn sibling_edges(&self, _node: Self::Node) -> SiblingEdges {
        SiblingEdges::Neither
    }

    fn operator(&self, _node: Self::Node) -> NodeOperator {
        NodeOperator::Absent
    }

    fn tokens(&self, _node: Self::Node, _selection: TokenSelection, _out: &mut SyntaxTokenList) {}

    fn has_token_kind(&self, kind: KindBits) -> Flag {
        self.masks.present[kind]
    }

    fn absent_node_mask(&self) -> AbsentNodeMask {
        self.absent_nodes
    }

    fn token_kind_masks(&self) -> TokenKindMasks {
        self.masks
    }

    fn fact(&self, _node: Self::Node, _property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        Ok(SyntaxValue::Absent)
    }

    fn fact_bytes(
        &self,
        _node: Self::Node,
        _property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        Ok(SyntaxFactBytes::Absent)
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
        _out: &mut SyntaxTokenList,
    ) {
    }

    fn file_tokens(&self, selection: TokenSelection, out: &mut SyntaxTokenList) {
        self.file_tokens_calls.set(self.file_tokens_calls.get() + 1);
        match selection {
            TokenSelection::All | TokenSelection::SignificantOnly => {
                out.0.extend_from_slice(&self.tokens);
            }
            TokenSelection::Only(mask) => {
                for &tok in &self.tokens {
                    if mask[tok.kind] == Flag::Raised {
                        out.0.push(tok);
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
        _ancestors: &mut NodeList<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        NodeLookup::Absent
    }

    fn has_semantic_edge(&self, _node: Self::Node, _edge: SemanticEdge) -> Flag {
        Flag::Lowered
    }

    fn scoped_directives(&self, _out: &mut ScopedDirectiveList) {}

    fn semantic_summary(&self) -> FileSemanticSummary {
        self.semantic_summary_calls
            .set(self.semantic_summary_calls.get() + 1);
        FileSemanticSummary::Unsupported
    }

    fn binding_nodes(&self, _filter: BindingNodeFilter, _out: &mut NodeList<Self::Node>) {}

    fn flow_region(&self, _node: Self::Node) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Library)
    }

    fn semantic_diagnostics(&self, _out: &mut DiagnosticSpanList) {}
}

fn prepare_for_tree<S>(
    screener: &S,
    scratch: &mut ScreenScratch,
    tree: &TokenStreamTree,
    program: &DirectProgram,
    _source: SourceBytes<'_>,
) -> TokenRootPlan
where
    S: ScreenerServicePort,
{
    let mut session = S::TableSession::from((screener, scratch, tree));
    session.prepare_tables(program)
}

#[test]
fn adjacent_token_root_plan_uses_kind_masks_without_file_tokens_walk() {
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
        .compile_with_capabilities(&[], super::super::test_caps(), &[plan])
        .expect("compile adjacent token-root plan");

    let eval = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let screener = factory::new(eval, Off);
    let mut scratch = screener.new_scratch();

    let src_one_pair = b"(a(b(c(d(e(f((g(h(i(j";
    assert_eq!(
        screener.screen_file(
            &mut scratch,
            &prog,
            "one_pair.src".into(),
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
    assert_eq!(
        tree_one_pair.file_tokens_calls.get(),
        0,
        "prepare_tables must build TokenRootPlan from token_kind_masks without calling file_tokens"
    );

    let src_no_pair = b"(a(b(c(d(e(f(g(h(i(j";
    assert_eq!(
        screener.screen_file(
            &mut scratch,
            &prog,
            "no_pair.src".into(),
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
    assert_eq!(
        tree_no_pair.file_tokens_calls.get(),
        0,
        "prepare_tables must never call file_tokens even when adjacent pair is absent"
    );
}

#[test]
fn non_printable_guard_and_min_line_len_handle_all_bytes_and_boundaries() {
    let comp = compiler::factory::new(Off);
    let ctrl_plan = simple_root_plan(
        MatchElement::Line,
        Vec::new(),
        vec![StructuralTest::Matches(WordText::from(
            r"[\x00-\x08\x0b\x0c\x0e-\x1f\u{80}-\u{ff}]",
        ))],
    );
    let ctrl_prog = comp
        .compile_with_capabilities(&[], super::super::test_caps(), &[ctrl_plan])
        .expect("compile control+unicode plan");
    let eval = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let screener = factory::new(eval, Off);
    let mut scratch = screener.new_scratch();

    for byte in 0_u8..=0x7F_u8 {
        for pad in 0_usize..8_usize {
            let mut buf = vec![b'a'; pad];
            buf.push(byte);
            buf.extend_from_slice(b"\n\t\rxyz");
            let expected = if byte < 32 && !matches!(byte, b'\t' | b'\n' | b'\r') {
                Flag::Raised
            } else {
                Flag::Lowered
            };
            assert_eq!(
                screener.screen_file(&mut scratch, &ctrl_prog, "c.src".into(), SourceBytes(&buf)),
                expected,
                "byte={byte:#x} pad={pad}"
            );
        }
    }

    let long_plan = simple_root_plan(
        MatchElement::Line,
        Vec::new(),
        vec![StructuralTest::Matches(WordText::from(".{5000}"))],
    );
    let long_prog = comp
        .compile_with_capabilities(&[], super::super::test_caps(), &[long_plan])
        .expect("compile long-line plan");
    let mut multi = vec![b'x'; 4095];
    multi.push(b'\n');
    multi.extend(std::iter::repeat_n(b'y', 5000));
    multi.push(b'\n');
    multi.extend(std::iter::repeat_n(b'z', 100));
    assert_eq!(
        screener.screen_file(
            &mut scratch,
            &long_prog,
            "m.src".into(),
            SourceBytes(&multi)
        ),
        Flag::Raised
    );
    let mut no_nl = vec![b'a'; 100];
    no_nl.push(b'\n');
    no_nl.extend(std::iter::repeat_n(b'b', 6000));
    assert_eq!(
        screener.screen_file(
            &mut scratch,
            &long_prog,
            "t.src".into(),
            SourceBytes(&no_nl)
        ),
        Flag::Raised
    );
}

fn simple_root_plan(
    element: MatchElement,
    kinds: Vec<KindBits>,
    tests: Vec<StructuralTest>,
) -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element,
                kinds,
                tests,
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: Vec::new(),
            or_groups: Vec::new(),
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    }
}

fn sample_ast_grammar() -> [GrammarClosure; 3] {
    [
        GrammarClosure {
            root: 1,
            children: Vec::new(),
            descendants: Vec::new(),
        },
        GrammarClosure {
            root: 2,
            children: Vec::new(),
            descendants: Vec::new(),
        },
        GrammarClosure {
            root: 3,
            children: Vec::new(),
            descendants: Vec::new(),
        },
    ]
}

#[test]
fn absent_root_ast_kind_prunes_node_and_binding_root_clauses_before_semantic_summary() {
    let comp = compiler::factory::new(Off);
    let grammar = sample_ast_grammar();
    let mut caps = super::super::test_caps();
    caps.binding_root_axis = BindingRootSupport::Supported;

    let binding_root_plan = simple_root_plan(
        MatchElement::Node,
        vec![KindBits(1)],
        vec![StructuralTest::Fact {
            property: SyntaxProperty::BindingReads,
            comparison: Comparison::Equal,
            value: StructuralFactValue::Number(0.into()),
        }],
    );
    let multi_root_plan = simple_root_plan(
        MatchElement::Node,
        vec![KindBits(2), KindBits(3)],
        Vec::new(),
    );
    let ast_only_prog = comp
        .compile_with_capabilities(&grammar, caps, &[binding_root_plan, multi_root_plan])
        .expect("compile AST-only pack");
    assert_eq!(ast_only_prog.body.binding_root_clauses.len(), 1);

    let eval = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let screener = factory::new(eval, Off);
    let mut scratch = screener.new_scratch();

    let mut all_ast_absent = KindMask::EMPTY;
    all_ast_absent.extend([KindBits(1), KindBits(2), KindBits(3), KindBits(10)]);
    let tree_absent = TokenStreamTree::from_source(b"(a)", KindBits(10), KindBits(11))
        .with_absent_nodes(all_ast_absent);
    assert_eq!(
        screener.screen_file(
            &mut scratch,
            &ast_only_prog,
            "x.src".into(),
            SourceBytes(b"(a)")
        ),
        Flag::Raised
    );
    let _plan_all = prepare_for_tree(
        &screener,
        &mut scratch,
        &tree_absent,
        &ast_only_prog,
        SourceBytes(b"(a)"),
    );
    let view = screener.active_view(&scratch);
    assert_eq!(view.has_any_active_clauses, Flag::Lowered);
    assert_eq!(
        super::super::admitted_flags(view, 2),
        vec![Flag::Lowered, Flag::Lowered]
    );
    assert_eq!(
        tree_absent.semantic_summary_calls.get(),
        0,
        "apply_node_tree_screens must kill absent-root binding_root_clauses before semantic_summary()"
    );

    let mut partial_absent = KindMask::EMPTY;
    partial_absent.extend([KindBits(1), KindBits(2)]);
    let tree_partial = TokenStreamTree::from_source(b"(a)", KindBits(10), KindBits(11))
        .with_absent_nodes(partial_absent);
    assert_eq!(
        screener.screen_file(
            &mut scratch,
            &ast_only_prog,
            "x.src".into(),
            SourceBytes(b"(a)")
        ),
        Flag::Raised
    );
    let _plan_partial = prepare_for_tree(
        &screener,
        &mut scratch,
        &tree_partial,
        &ast_only_prog,
        SourceBytes(b"(a)"),
    );
    let partial_view = screener.active_view(&scratch);
    assert_eq!(partial_view.has_any_active_clauses, Flag::Raised);
    let partial_flags =
        super::super::admitted_flags(partial_view, ast_only_prog.body.clauses.len());
    let active_rules: Vec<usize> = ast_only_prog
        .body
        .clauses
        .iter()
        .enumerate()
        .filter_map(|(idx, cl)| (partial_flags[idx] == Flag::Raised).then_some(cl.rule.0))
        .collect();
    assert_eq!(active_rules, vec![1]);
}

#[test]
fn absent_node_mask_never_prunes_token_mixed_element_or_file_clauses() {
    let comp = compiler::factory::new(Off);
    let grammar = sample_ast_grammar();
    let mut caps = super::super::test_caps();
    caps.binding_root_axis = BindingRootSupport::Supported;

    let safe_prog = comp
        .compile_with_capabilities(
            &grammar,
            caps,
            &[
                simple_root_plan(MatchElement::Token, vec![KindBits(10)], Vec::new()),
                simple_root_plan(
                    MatchElement::Element,
                    vec![KindBits(2), KindBits(10)],
                    Vec::new(),
                ),
                simple_root_plan(MatchElement::File, Vec::new(), Vec::new()),
            ],
        )
        .expect("compile token/mixed/file pack");

    let eval = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let screener = factory::new(eval, Off);
    let mut scratch = screener.new_scratch();
    let mut all_absent = KindMask::EMPTY;
    all_absent.extend([KindBits(1), KindBits(2), KindBits(3), KindBits(10)]);
    let tree_absent = TokenStreamTree::from_source(b"(a)", KindBits(10), KindBits(11))
        .with_absent_nodes(all_absent);
    assert_eq!(
        screener.screen_file(
            &mut scratch,
            &safe_prog,
            "x.src".into(),
            SourceBytes(b"(a)")
        ),
        Flag::Raised
    );
    let _plan_safe = prepare_for_tree(
        &screener,
        &mut scratch,
        &tree_absent,
        &safe_prog,
        SourceBytes(b"(a)"),
    );
    let safe_view = screener.active_view(&scratch);
    assert_eq!(safe_view.has_any_active_clauses, Flag::Raised);
    assert_eq!(
        super::super::admitted_flags(safe_view, 3),
        vec![Flag::Raised, Flag::Raised, Flag::Raised]
    );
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
        .compile_with_capabilities(&[], super::super::test_caps(), &plans)
        .expect("compile delta cache test pack");
    assert_ne!(prog.body.base_admit.program_id, [0, 0]);

    let eval = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let screener = factory::new(eval, Off);
    let mut scratch = screener.new_scratch();
    let tree = TokenStreamTree::from_source(b"plain", KindBits(10), KindBits(11));

    assert_eq!(
        screener.screen_file(&mut scratch, &prog, "a.src".into(), SourceBytes(b"plain")),
        Flag::Raised
    );
    let _p1 = prepare_for_tree(&screener, &mut scratch, &tree, &prog, SourceBytes(b"plain"));
    assert_eq!(
        screener_service::cached_tables_program_for_test(&scratch).0,
        prog.body.base_admit.program_id
    );
    assert_eq!(
        screener.active_view(&scratch).kind_flags[2].0 & KF_ACTIVE,
        0
    );

    assert_eq!(
        screener.screen_file(&mut scratch, &prog, "b.src".into(), SourceBytes(b"other")),
        Flag::Raised
    );
    let _p2 = prepare_for_tree(&screener, &mut scratch, &tree, &prog, SourceBytes(b"other"));
    assert_eq!(
        screener.active_view(&scratch).kind_flags[2].0 & KF_ACTIVE,
        0
    );

    let hit_src = b"rare_delta_token";
    assert_eq!(
        screener.screen_file(&mut scratch, &prog, "c.src".into(), SourceBytes(hit_src)),
        Flag::Raised
    );
    let _p3 = prepare_for_tree(&screener, &mut scratch, &tree, &prog, SourceBytes(hit_src));
    assert_ne!(
        screener.active_view(&scratch).kind_flags[2].0 & KF_ACTIVE,
        0
    );
}

#[test]
fn cross_program_worker_cache_never_collides_on_descend_or_trie_order() {
    let comp = compiler::factory::new(Off);
    let plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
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
    };
    let grammar_a = [
        GrammarClosure {
            root: 5,
            children: vec![2],
            descendants: vec![2],
        },
        GrammarClosure {
            root: 6,
            children: Vec::new(),
            descendants: Vec::new(),
        },
    ];
    let grammar_b = [
        GrammarClosure {
            root: 5,
            children: Vec::new(),
            descendants: Vec::new(),
        },
        GrammarClosure {
            root: 6,
            children: vec![2],
            descendants: vec![2],
        },
    ];
    let prog_a = comp
        .compile_with_capabilities(
            &grammar_a,
            super::super::test_caps(),
            std::slice::from_ref(&plan),
        )
        .expect("compile prog_a");
    let prog_b = comp
        .compile_with_capabilities(
            &grammar_b,
            super::super::test_caps(),
            std::slice::from_ref(&plan),
        )
        .expect("compile prog_b");
    assert_eq!(
        prog_a.body.base_admit.kind_count, prog_b.body.base_admit.kind_count,
        "test fixture must keep identical kind_count so only descend_bits differ"
    );
    assert_ne!(
        prog_a.body.base_admit.program_id, prog_b.body.base_admit.program_id,
        "programs differing only in descend_bits must have distinct program_ids"
    );

    let eval = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let screener = factory::new(eval, Off);
    let mut scratch = screener.new_scratch();
    let tree = TokenStreamTree::from_source(b"x", KindBits(10), KindBits(11));

    assert_eq!(
        screener.screen_file(&mut scratch, &prog_a, "a.src".into(), SourceBytes(b"x")),
        Flag::Raised
    );
    let _pa = prepare_for_tree(&screener, &mut scratch, &tree, &prog_a, SourceBytes(b"x"));
    assert_ne!(
        screener.active_view(&scratch).kind_flags[5].0 & KF_DESCEND,
        0
    );
    assert_eq!(
        screener.active_view(&scratch).kind_flags[6].0 & KF_DESCEND,
        0
    );
    assert_ne!(scratch.0.file_descend.0[0] & (1_u64 << 5), 0);
    assert_eq!(scratch.0.file_descend.0[0] & (1_u64 << 6), 0);

    // Reusing the SAME worker scratch for prog_b must invalidate cached tables and update kind_flags/descend.
    assert_eq!(
        screener.screen_file(&mut scratch, &prog_b, "a.src".into(), SourceBytes(b"x")),
        Flag::Raised
    );
    let _pb = prepare_for_tree(&screener, &mut scratch, &tree, &prog_b, SourceBytes(b"x"));
    assert_eq!(
        screener.active_view(&scratch).kind_flags[5].0 & KF_DESCEND,
        0
    );
    assert_ne!(
        screener.active_view(&scratch).kind_flags[6].0 & KF_DESCEND,
        0
    );
    assert_eq!(scratch.0.file_descend.0[0] & (1_u64 << 5), 0);
    assert_ne!(scratch.0.file_descend.0[0] & (1_u64 << 6), 0);

    // Two programs with identical shapes/counts but swapped trie branch order must also get distinct
    // program_ids and update effective_kind_trie cleanly on a reused worker.
    let make_src_plan = |word: &str| MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![StructuralTest::Source(WordText::from(word))],
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            extent: MatchExtent::Single,
            conditions: Vec::new(),
            or_groups: Vec::new(),
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let trie_swap_a = comp
        .compile_with_capabilities(
            &[],
            super::super::test_caps(),
            &[
                make_src_plan("alpha_branch_key"),
                make_src_plan("omega_branch_key"),
            ],
        )
        .expect("compile trie_swap_a");
    let trie_swap_b = comp
        .compile_with_capabilities(
            &[],
            super::super::test_caps(),
            &[
                make_src_plan("omega_branch_key"),
                make_src_plan("alpha_branch_key"),
            ],
        )
        .expect("compile trie_swap_b");
    assert_ne!(
        trie_swap_a.body.base_admit.program_id, trie_swap_b.body.base_admit.program_id,
        "programs with swapped trie branch order must have distinct program_ids"
    );

    let parent_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: Vec::new(),
                edges: vec![StructuralEdge {
                    navigation: Navigation::Parent,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(4)],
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
    let trie_prog_a = comp
        .compile_with_capabilities(
            &[],
            super::super::test_caps(),
            &[make_src_plan("alpha_branch_key"), plan],
        )
        .expect("compile trie_prog_a");
    let trie_prog_b = comp
        .compile_with_capabilities(
            &[],
            super::super::test_caps(),
            &[make_src_plan("alpha_branch_key"), parent_plan],
        )
        .expect("compile trie_prog_b");
    assert_ne!(
        trie_prog_a.body.base_admit.program_id, trie_prog_b.body.base_admit.program_id,
        "programs with differing trie_arena structures must have distinct program_ids"
    );

    assert_eq!(
        screener.screen_file(
            &mut scratch,
            &trie_prog_a,
            "a.src".into(),
            SourceBytes(b"x")
        ),
        Flag::Raised
    );
    let _ta = prepare_for_tree(
        &screener,
        &mut scratch,
        &tree,
        &trie_prog_a,
        SourceBytes(b"x"),
    );
    let bits_a = screener.active_view(&scratch).admitted_bits.to_vec();
    let eff_a = screener.active_view(&scratch).effective_kind_trie[2];

    assert_eq!(
        screener.screen_file(
            &mut scratch,
            &trie_prog_b,
            "a.src".into(),
            SourceBytes(b"x")
        ),
        Flag::Raised
    );
    let _tb = prepare_for_tree(
        &screener,
        &mut scratch,
        &tree,
        &trie_prog_b,
        SourceBytes(b"x"),
    );
    let bits_b = screener.active_view(&scratch).admitted_bits.to_vec();
    let eff_b = screener.active_view(&scratch).effective_kind_trie[2];
    assert_eq!(
        bits_a, bits_b,
        "test fixture must produce identical admitted_bits"
    );
    assert_ne!(
        eff_a, eff_b,
        "reused worker must recompute effective_kind_trie when switching between programs with identical admitted_bits"
    );
}
