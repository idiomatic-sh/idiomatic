//! Unit proofs for `ScreenerService`.

use super::factory;
use super::interface::{ScreenerServicePort, ScreenerTableSessionServicePort as _};
use super::types::TokenRootPlan;
use crate::direct_match::concepts::compiler;
use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use crate::direct_match::concepts::evaluator;
use crate::direct_match::concepts::flow_reachability;
use crate::direct_match::schema::internal::{LiteralScreen, RegexScreen, RegexScreenEntry};
use crate::direct_match::schema::{DirectProgram, SourceBytes};
use instrumentation::Off;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{
    Disposition, FlowRegion, RawComment, ScopedAnnotation, SuppressionRequest, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, AnnotationKind, FactBytesMatch, FieldChild, KindMask, NodeFacts, NodeLookup,
    NodeOperator, OperatorTag, SemanticEdge, SiblingEdges, SyntaxToken, TokenKindMasks,
    TokenSelection, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause, MatchElement,
    MatchExtent, MatchPlan, Navigation, Seal, StructuralEdge, StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::{
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_ryoql::query_tokens::types::WordText;

struct PassPolicy;

impl PolicyServicePort for PassPolicy {
    type Facts = ();
    fn prepare(&self, _: ByteSlice<'_>, _: &[ScopedAnnotation], (): &mut Self::Facts) {}
    fn decide(&self, (): &Self::Facts, _: SuppressionRequest<'_>) -> Disposition {
        Disposition::Publish
    }
}

const fn test_caps() -> ProviderCapabilities {
    ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY,
    }
}

fn check(mut subject: impl ScreenerServicePort) {
    let comp = compiler::factory::new(Off);
    let program = comp
        .compile_with_capabilities(&[], test_caps(), &[])
        .expect("empty program compiles");
    let admitted = subject.screen_file(&program, "sample.rs".into(), SourceBytes(b"fn main() {}"));
    assert_eq!(admitted, Flag::Lowered);
    let flags = subject.file_flags();
    assert_eq!(flags.needs_tokens, Flag::Lowered);
    assert_eq!(flags.needs_cfg, Flag::Lowered);
    assert_eq!(subject.active_view().admitted, &[]);
    assert_eq!(
        subject.mark_hit_rules_with_spans(&program, &[]),
        Flag::Lowered
    );
}

#[test]
fn screener_rejects_empty_program_and_reports_flags() {
    let policy = PassPolicy;
    let reach = flow_reachability::factory::new(Off);
    let eval = evaluator::factory::new(&policy, reach, Off);
    check(factory::new(eval, Off));
}

#[test]
fn unicode_char_class_screen_matches_adjacent_multibyte_utf8_at_every_swar_alignment() {
    let comp = compiler::factory::new(Off);
    let plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Line,
                kinds: Vec::new(),
                tests: vec![StructuralTest::Matches(WordText::from("[一-丁]"))],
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
    let program = comp
        .compile_with_capabilities(&[], test_caps(), &[plan])
        .expect("compile unicode char-class plan");
    assert!(
        matches!(
            &program.body.regex_screen,
            RegexScreen::Patterns { entries, .. }
                if entries
                    .iter()
                    .any(|entry| matches!(entry, RegexScreenEntry::CharClass { .. }))
        ),
        "expected [一-丁] to lower into RegexScreenEntry::CharClass"
    );

    let policy = PassPolicy;
    let eval = evaluator::factory::new(&policy, flow_reachability::factory::new(Off), Off);
    let mut screener = factory::new(eval, Off);

    for offset in 0_usize..16_usize {
        let pad = "a".repeat(offset);
        let adjacent = format!("{pad}一中");
        assert_eq!(
            screener.screen_file(
                &program,
                "sample.py".into(),
                SourceBytes(adjacent.as_bytes())
            ),
            Flag::Raised,
            "adjacent multibyte UTF-8 \"一中\" must match [一-丁] at byte offset {offset}"
        );
        let two_then_three = format!("{pad}é一中");
        assert_eq!(
            screener.screen_file(
                &program,
                "sample.py".into(),
                SourceBytes(two_then_three.as_bytes()),
            ),
            Flag::Raised,
            "2-byte + 3-byte UTF-8 \"é一中\" must match [一-丁] at byte offset {offset}"
        );
        let four_then_three = format!("{pad}😀一中");
        assert_eq!(
            screener.screen_file(
                &program,
                "sample.py".into(),
                SourceBytes(four_then_three.as_bytes()),
            ),
            Flag::Raised,
            "4-byte + 3-byte UTF-8 \"😀一中\" must match [一-丁] at byte offset {offset}"
        );
        let non_matching = format!("{pad}中中");
        assert_eq!(
            screener.screen_file(
                &program,
                "sample.py".into(),
                SourceBytes(non_matching.as_bytes()),
            ),
            Flag::Lowered,
            "non-matching UTF-8 \"中中\" must not match [一-丁] at byte offset {offset}"
        );
    }
}

fn source_literal_plan(word: String) -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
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
    }
}

#[test]
fn literal_chunk_overlapping_scan_is_linear_and_exact_on_overlapping_needles() {
    let comp = compiler::factory::new(Off);
    let policy = PassPolicy;
    let eval = evaluator::factory::new(&policy, flow_reachability::factory::new(Off), Off);
    let mut screener = factory::new(eval, Off);

    // 1. Long repetitive needle ("a" * 2000) + absent "bbbbbb" on "a" * 4000 must compile and
    // scan linearly in a single forward pass with zero O(M^2) rewind or prefix-set blowup.
    let long_a = "a".repeat(2_000);
    let plans = vec![
        source_literal_plan(long_a),
        source_literal_plan("bbbbbb".to_owned()),
    ];
    let prog = comp
        .compile_with_capabilities(&[], test_caps(), &plans)
        .expect("compile long repetitive literal screen");
    assert!(
        matches!(
            &prog.body.literal_screen,
            LiteralScreen::Automaton { chunks, .. } if !chunks.is_empty()
        ),
        "long repetitive needles must compile into Aho-Corasick LiteralChunk"
    );

    let hay_4000 = "a".repeat(4_000);
    assert_eq!(
        screener.screen_file(&prog, "rep.rs".into(), SourceBytes(hay_4000.as_bytes())),
        Flag::Raised
    );
    assert_eq!(
        screener.active_view().admitted,
        &[Flag::Raised, Flag::Lowered]
    );

    let hay_1999 = "a".repeat(1_999);
    assert_eq!(
        screener.screen_file(&prog, "rep.rs".into(), SourceBytes(hay_1999.as_bytes())),
        Flag::Lowered
    );
    assert_eq!(
        screener.active_view().admitted,
        &[Flag::Lowered, Flag::Lowered]
    );

    assert_eq!(
        screener.screen_file(&prog, "rep.rs".into(), SourceBytes(b"bbbbbb")),
        Flag::Raised
    );
    assert_eq!(
        screener.active_view().admitted,
        &[Flag::Lowered, Flag::Raised]
    );

    // 2. Exact match parity on overlapping and substring needles in the same AC chunk.
    let overlap_plans = vec![
        source_literal_plan("abcdef".to_owned()),
        source_literal_plan("cdefgh".to_owned()),
        source_literal_plan("defg".to_owned()),
        source_literal_plan("bcde".to_owned()),
    ];
    let overlap_prog = comp
        .compile_with_capabilities(&[], test_caps(), &overlap_plans)
        .expect("compile overlapping literal screen");
    assert!(
        matches!(
            &overlap_prog.body.literal_screen,
            LiteralScreen::Automaton { chunks, .. } if !chunks.is_empty()
        ),
        "overlapping needles must compile into Aho-Corasick LiteralChunk"
    );

    assert_eq!(
        screener.screen_file(&overlap_prog, "ov.rs".into(), SourceBytes(b"abcdefgh")),
        Flag::Raised
    );
    assert_eq!(
        screener.active_view().admitted,
        &[Flag::Raised, Flag::Raised, Flag::Raised, Flag::Raised]
    );

    assert_eq!(
        screener.screen_file(&overlap_prog, "ov.rs".into(), SourceBytes(b"abcdef")),
        Flag::Raised
    );
    assert_eq!(
        screener.active_view().admitted,
        &[Flag::Raised, Flag::Lowered, Flag::Lowered, Flag::Raised]
    );

    assert_eq!(
        screener.screen_file(&overlap_prog, "ov.rs".into(), SourceBytes(b"acdefgh")),
        Flag::Raised
    );
    assert_eq!(
        screener.active_view().admitted,
        &[Flag::Lowered, Flag::Raised, Flag::Raised, Flag::Lowered]
    );
}

fn line_regex_plan(pattern: &str) -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Line,
                kinds: Vec::new(),
                tests: vec![StructuralTest::Matches(WordText::from(pattern))],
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

#[test]
fn general_regex_chunks_batch_and_match_independently_across_files() {
    let comp = compiler::factory::new(Off);
    let plans = vec![
        line_regex_plan(r"[a-z]{2}\d{2}[a-z]{2}"),
        line_regex_plan(r"\d{3}:\d{3}"),
        line_regex_plan("[A-Z]{2}_[0-9]{2}"),
        line_regex_plan("[a-f]{4}-[0-9]{2}"),
    ];
    let prog = comp
        .compile_with_capabilities(&[], test_caps(), &plans)
        .expect("compile general regex plans");
    assert!(
        matches!(
            &prog.body.regex_screen,
            RegexScreen::Patterns { entries, .. }
                if entries.iter().any(|entry| matches!(entry, RegexScreenEntry::General(_)))
        ),
        "general regex screen entries must preserve individual prefiltered regexes"
    );

    let policy = PassPolicy;
    let eval = evaluator::factory::new(&policy, flow_reachability::factory::new(Off), Off);
    let mut screener = factory::new(eval, Off);

    assert_eq!(
        screener.screen_file(&prog, "a.py".into(), SourceBytes(b"nothing matches here")),
        Flag::Lowered
    );
    assert_eq!(
        screener.active_view().admitted,
        &[Flag::Lowered, Flag::Lowered, Flag::Lowered, Flag::Lowered]
    );

    assert_eq!(
        screener.screen_file(
            &prog,
            "b.py".into(),
            SourceBytes(b"x = ab42cd\ny = cafe-99\n"),
        ),
        Flag::Raised
    );
    assert_eq!(
        screener.active_view().admitted,
        &[Flag::Raised, Flag::Lowered, Flag::Lowered, Flag::Raised]
    );

    assert_eq!(
        screener.screen_file(&prog, "c.py".into(), SourceBytes(b"123:456 and XY_07"),),
        Flag::Raised
    );
    assert_eq!(
        screener.active_view().admitted,
        &[Flag::Lowered, Flag::Raised, Flag::Raised, Flag::Lowered]
    );
}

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

    fn annotation_kind(&self) -> AnnotationKind {
        AnnotationKind::Absent
    }

    fn flow_region(&self, _node: Self::Node) -> Result<FlowRegion, WalkError> {
        Err(WalkError::Library)
    }

    fn semantic_diagnostics(&self, _out: &mut Vec<ByteSpan>) {}
}

fn prepare_for_tree<S>(
    screener: &mut S,
    tree: &TokenStreamTree,
    program: &DirectProgram,
    source: SourceBytes<'_>,
) -> TokenRootPlan
where
    S: ScreenerServicePort,
{
    let mut session = S::TableSession::from((screener, tree));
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

    let policy = PassPolicy;
    let eval = evaluator::factory::new(&policy, flow_reachability::factory::new(Off), Off);
    let mut screener = factory::new(eval, Off);

    // 1. Source with many standalone `(` tokens and only ONE adjacent `((` pair at offsets 12..14.
    let src_one_pair = b"(a(b(c(d(e(f((g(h(i(j";
    assert_eq!(
        screener.screen_file(&prog, "one_pair.py".into(), SourceBytes(src_one_pair)),
        Flag::Raised
    );
    let tree_one_pair = TokenStreamTree::from_source(src_one_pair, lpar, ident);
    let hit_plan = prepare_for_tree(
        &mut screener,
        &tree_one_pair,
        &prog,
        SourceBytes(src_one_pair),
    );
    assert_eq!(hit_plan.check_tokens, Flag::Raised);
    let hit_view = screener.active_view();
    assert_eq!(hit_view.has_exact_tok_spans, Flag::Raised);
    assert_eq!(
        hit_view.active_tok_spans,
        &[ByteSpan {
            start: Offset(13),
            end: Offset(14),
        }],
        "only the second `(` of the single adjacent `((` pair may survive into active_tok_spans"
    );

    // 2. Reusing the same ScreenerService on a file with 10 standalone `(` and ZERO `((` pairs
    // must prune the clause completely and leave active_tok_spans empty.
    let src_no_pair = b"(a(b(c(d(e(f(g(h(i(j";
    assert_eq!(
        screener.screen_file(&prog, "no_pair.py".into(), SourceBytes(src_no_pair)),
        Flag::Raised
    );
    let tree_no_pair = TokenStreamTree::from_source(src_no_pair, lpar, ident);
    let empty_plan = prepare_for_tree(
        &mut screener,
        &tree_no_pair,
        &prog,
        SourceBytes(src_no_pair),
    );
    assert_eq!(empty_plan.check_tokens, Flag::Lowered);
    let empty_view = screener.active_view();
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
            let (mask, non_ascii) = super::service::scan_rare_ctrl_for_test(SourceBytes(&buf));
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
    let (borrow_mask, borrow_na) =
        super::service::scan_rare_ctrl_for_test(SourceBytes(b"\n\x0b\n\n\n\n\n\n"));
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

    let policy = PassPolicy;
    let eval = evaluator::factory::new(&policy, flow_reachability::factory::new(Off), Off);
    let mut screener = super::service::ScreenerService::new(eval, Off);
    let tree = TokenStreamTree::from_source(b"plain", KindBits(10), KindBits(11));

    assert_eq!(
        screener.screen_file(&prog, "a.rs".into(), SourceBytes(b"plain")),
        Flag::Raised
    );
    let _p1 = prepare_for_tree(&mut screener, &tree, &prog, SourceBytes(b"plain"));
    assert_eq!(
        screener.cached_tables_program_for_test(),
        prog.body.base_admit.program_id
    );
    assert_eq!(
        screener.active_view().kind_flags[2].0 & super::constants::KF_ACTIVE,
        0
    );

    assert_eq!(
        screener.screen_file(&prog, "b.rs".into(), SourceBytes(b"other")),
        Flag::Raised
    );
    let _p2 = prepare_for_tree(&mut screener, &tree, &prog, SourceBytes(b"other"));
    assert_eq!(
        screener.active_view().kind_flags[2].0 & super::constants::KF_ACTIVE,
        0
    );

    let hit_src = b"rare_delta_token";
    assert_eq!(
        screener.screen_file(&prog, "c.rs".into(), SourceBytes(hit_src)),
        Flag::Raised
    );
    let _p3 = prepare_for_tree(&mut screener, &tree, &prog, SourceBytes(hit_src));
    assert_ne!(
        screener.active_view().kind_flags[2].0 & super::constants::KF_ACTIVE,
        0
    );
}
