//! Codex Round 1 boundary tests:
//! 1. 255 vs 256 kind buckets in `KindLut` and end-to-end trie dispatch at kinds 254, 255, 256, 300.
//! 2. 65,535 vs 65,536-byte keys in `TextTrie` and end-to-end node/token spans.
//! 3. 65,535 vs 65,536 trie activation entries in `ScreenedClauseDelta`, `delta_trie_nodes`, `trie_live`, and `TrieDispatch`.
//! 4. Absolute VM positions > 65,536 bytes (`Offset`, `line_starts`, `CheckLine`, `CapturePattern`, `DescLowerBound`/`DescUpperBound`).

use super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::concepts::screener::interface::{
    ScreenerServicePort, ScreenerTableSessionServicePort as _,
};
use super::super::concepts::screener::types::ActiveScreenView;
use super::super::concepts::trie_dispatch::interface::{
    TrieDispatchInput, TrieDispatchOutput, TrieDispatchServicePort,
    TrieDispatchSessionServicePort as _,
};
use super::super::concepts::vm_ir::ops::{DescLowerBound, DescUpperBound, VmOp};
use super::super::concepts::vm_ir::schema::TrieId;
use super::super::concepts::vm_ir::trie::{
    ClauseSet, KindLut, MultiLeafData, SplitKey, TextTrie, TrieNode,
};
use super::super::concepts::{compiler, evaluator, flow_reachability, screener, trie_dispatch};
use super::super::interface::DirectMatchServicePort as _;
use super::super::schema::hit_slab::HitSlab;
use super::super::schema::internal::ScreenedClauseDelta;
use super::super::schema::{
    BitWord, ClauseId, DirectProgram, FileContext, ScreenMode, SourceBytes,
};
use super::harness::{
    DirectTestError, FixtureProvider, FixtureTree, QuietKit, make_exec, make_node,
    run_fixture_plans, span,
};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::schema::{SyntaxToken, TokenSignificance};
use ryo_language::{FieldCode, Flag, KindBits, SyntaxAcceptance};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchElement, MatchExtent, MatchPlan, MatchProperty, Navigation, Seal, SpanBound,
    StructuralEdge, StructuralMatch, StructuralTest,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::cell::Cell;

fn lookup_kind_lut(lut: &KindLut, kind: u16) -> Option<TrieId> {
    match lut {
        KindLut::Empty => None,
        KindLut::One(k0, id0) => (*k0 == kind).then_some(*id0),
        KindLut::Two(k0, id0, k1, id1) => {
            if *k0 == kind {
                Some(*id0)
            } else if *k1 == kind {
                Some(*id1)
            } else {
                None
            }
        }
        KindLut::Table(table) => {
            let slot = *table.kind_to_slot.get(usize::from(kind))?;
            if slot == u16::MAX {
                None
            } else {
                table.slots.get(usize::from(slot)).copied()
            }
        }
    }
}

fn build_parent_kind_plans(leaf_kind: u16, max_parent_kind: u16) -> Vec<MatchPlan> {
    (0_u16..=max_parent_kind)
        .map(|parent_kind| MatchPlan {
            first: MatchClause {
                root: StructuralMatch {
                    line_spatial: LineSpatialFilter::Any,
                    element: MatchElement::Node,
                    kinds: vec![KindBits(leaf_kind)],
                    tests: Vec::new(),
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
        })
        .collect()
}

#[test]
fn kind_lut_255_vs_256_buckets_and_trie_dispatch_across_boundary() -> Result<(), DirectTestError> {
    let pairs_255: Vec<(u16, TrieId)> = (0_u16..255_u16)
        .map(|kind| (kind, TrieId(u32::from(kind) + 100)))
        .collect();
    let lut_255 = KindLut::from(pairs_255);
    assert!(matches!(&lut_255, KindLut::Table(table) if table.slots.len() == 255));
    assert_eq!(lookup_kind_lut(&lut_255, 254), Some(TrieId(354)));
    assert_eq!(lookup_kind_lut(&lut_255, 255), None);

    let pairs_256: Vec<(u16, TrieId)> = (0_u16..256_u16)
        .map(|kind| (kind, TrieId(u32::from(kind) + 100)))
        .collect();
    let lut_256 = KindLut::from(pairs_256);
    assert!(matches!(&lut_256, KindLut::Table(table) if table.slots.len() == 256));
    assert_eq!(lookup_kind_lut(&lut_256, 0), Some(TrieId(100)));
    assert_eq!(lookup_kind_lut(&lut_256, 254), Some(TrieId(354)));
    assert_eq!(lookup_kind_lut(&lut_256, 255), Some(TrieId(355)));
    assert_eq!(lookup_kind_lut(&lut_256, 256), None);

    let leaf_kind: u16 = 400;
    let plans = build_parent_kind_plans(leaf_kind, 300);
    let compiler = compiler::factory::new(QuietKit);
    let program = compiler.compile_with_capabilities(&[], super::harness::test_caps(), &plans)?;
    let has_wide_lut = program.body.trie_arena.iter().any(|node| {
        matches!(
            node,
            TrieNode::Split {
                key: SplitKey::ParentKind(KindLut::Table(table)),
                ..
            } | TrieNode::Parent {
                by_kind: KindLut::Table(table),
                ..
            } if table.slots.len() == 301
        )
    });
    assert!(has_wide_lut, "trie must build a 301-bucket KindLut::Table");

    let probe_kinds: [u16; 5] = [254, 255, 256, 300, 301];
    let mut nodes = vec![make_node(500, 0, 0, 10, vec![1, 3, 5, 7, 9])];
    for (idx, &pkind) in probe_kinds.iter().enumerate() {
        let off = u32::try_from(idx * 2).unwrap_or(0);
        let child_idx = nodes.len() + 1;
        nodes.push(make_node(pkind, 0, off, off + 2, vec![child_idx]));
        nodes.push(make_node(leaf_kind, 0, off, off + 2, Vec::new()));
    }
    let provider = FixtureProvider {
        nodes,
        tokens: Vec::new(),
        comments: Vec::new(),
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    };
    let exec = make_exec(&provider);
    let mut scratch = exec.new_scratch();
    let hits = exec
        .execute(
            &mut scratch,
            &program,
            FileContext::from("boundary_kinds.rs"),
            ByteSlice::from(b"0011223344".as_slice()),
            ScreenMode::Screened,
        )?
        .hits;
    let got: Vec<(usize, u32, u32)> = hits
        .iter()
        .map(|hit| (hit.rule.0, hit.start.0, hit.end.0))
        .collect();
    assert_eq!(
        got,
        vec![(254, 0, 2), (255, 2, 4), (256, 4, 6), (300, 6, 8)]
    );
    Ok(())
}

fn check_text_trie_key_boundary(key_65535: &[u8], key_65536: &[u8]) {
    let trie_65535 = TextTrie::from(vec![(key_65535.to_vec().into_boxed_slice(), TrieId(11))]);
    assert!(matches!(
        &trie_65535,
        TextTrie::One {
            len: 65_535,
            id: TrieId(11),
            ..
        }
    ));

    let trie_65536 = TextTrie::from(vec![(key_65536.to_vec().into_boxed_slice(), TrieId(22))]);
    match &trie_65536 {
        TextTrie::Hash(data) => {
            assert_eq!(data.min_len, 65_536);
            assert_eq!(data.max_len, 65_536);
            assert_eq!(data.map.get(key_65536), Some(&TrieId(22)));
            assert_eq!(data.map.get(key_65535), None);
        }
        TextTrie::Empty | TextTrie::One { .. } | TextTrie::Small(_) => {
            panic!("65,536-byte key must lower to TextTrie::Hash, not truncate u16 len");
        }
    }

    let trie_both = TextTrie::from(vec![
        (key_65535.to_vec().into_boxed_slice(), TrieId(11)),
        (key_65536.to_vec().into_boxed_slice(), TrieId(22)),
    ]);
    match &trie_both {
        TextTrie::Hash(data) => {
            assert_eq!(data.min_len, 65_535);
            assert_eq!(data.max_len, 65_536);
            assert_eq!(data.map.get(key_65535), Some(&TrieId(11)));
            assert_eq!(data.map.get(key_65536), Some(&TrieId(22)));
        }
        TextTrie::Empty | TextTrie::One { .. } | TextTrie::Small(_) => {
            panic!("65,535 + 65,536 keys must lower to TextTrie::Hash");
        }
    }
}

#[test]
fn text_trie_and_spans_handle_65535_vs_65536_byte_keys_without_truncation()
-> Result<(), DirectTestError> {
    let mut key_65535 = vec![b'a'; 65_535];
    key_65535[65_534] = b'X';
    let mut key_65536 = vec![b'a'; 65_536];
    key_65536[65_534] = b'X';
    key_65536[65_535] = b'Y';
    check_text_trie_key_boundary(&key_65535, &key_65536);

    let mut source = Vec::with_capacity(65_535 + 1 + 65_536);
    source.extend_from_slice(&key_65535);
    source.push(b'\n');
    let second_start = u32::try_from(source.len()).unwrap_or(0);
    source.extend_from_slice(&key_65536);
    let total_end = u32::try_from(source.len()).unwrap_or(0);

    let provider = FixtureProvider {
        nodes: vec![
            make_node(1, 0, 0, total_end, vec![1, 2]),
            make_node(2, 0, 0, 65_535, Vec::new()),
            make_node(2, 0, second_start, total_end, Vec::new()),
        ],
        tokens: vec![
            (
                0,
                SyntaxToken {
                    kind: KindBits(9),
                    field: FieldCode(0),
                    span: span(0, 65_535),
                    significance: TokenSignificance::Significant,
                },
            ),
            (
                0,
                SyntaxToken {
                    kind: KindBits(9),
                    field: FieldCode(0),
                    span: span(second_start, total_end),
                    significance: TokenSignificance::Significant,
                },
            ),
        ],
        comments: Vec::new(),
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    };

    let str_65535 = String::from_utf8(key_65535).expect("ascii");
    let str_65536 = String::from_utf8(key_65536).expect("ascii");
    let make_src_plan = |element: MatchElement, kind: u16, lit: &str| MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element,
                kinds: vec![KindBits(kind)],
                tests: vec![StructuralTest::Source(WordText::from(lit.to_owned()))],
                edges: Vec::new(),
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
        make_src_plan(MatchElement::Node, 2, &str_65535),
        make_src_plan(MatchElement::Node, 2, &str_65536),
        make_src_plan(MatchElement::Token, 9, &str_65535),
        make_src_plan(MatchElement::Token, 9, &str_65536),
    ];
    let hits = run_fixture_plans(&provider, &[], &plans, "big_keys.txt", &source)?;
    let got: Vec<(usize, u32, u32)> = hits
        .iter()
        .map(|hit| (hit.rule.0, hit.start.0, hit.end.0))
        .collect();
    assert_eq!(
        got,
        vec![
            (0, 0, 65_535),
            (1, second_start, total_end),
            (2, 0, 65_535),
            (3, second_start, total_end),
        ]
    );
    Ok(())
}

fn bit_is_set(words: &[BitWord], idx: usize) -> bool {
    (words[idx >> 6_u32].0 & (1_u64 << (idx & 63))) != 0
}

fn prepare_screener_tables<S>(
    scr: &S,
    scratch: &mut screener::types::ScreenerScratch,
    tree: &FixtureTree<'_>,
    program: &DirectProgram,
    source: SourceBytes<'_>,
) where
    S: ScreenerServicePort,
{
    let mut session = S::TableSession::from((scr, scratch, tree));
    let token_plan = session.prepare_tables(program, source);
    assert_eq!(token_plan.check_tokens, Flag::Lowered);
}

fn dispatch_trie_node<D>(
    dispatcher: &D,
    scratch: &mut trie_dispatch::interface::TrieDispatchScratch,
    tree: &FixtureTree<'_>,
    active: ActiveScreenView<'_>,
    input: TrieDispatchInput<'_, usize>,
    out: &mut Vec<ClauseId>,
) -> Result<(), WalkError>
where
    D: TrieDispatchServicePort,
{
    let mut session = D::Session::from((dispatcher, scratch, tree));
    let mut resumes = Vec::new();
    let mut hits = HitSlab::new();
    session.dispatch(
        active,
        input,
        TrieDispatchOutput {
            candidates: out,
            resumes: &mut resumes,
            hits: &mut hits,
        },
    )
}

fn build_large_delta_program() -> Result<DirectProgram, DirectTestError> {
    let make_lit_plan = |lit: &str| MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![StructuralTest::Source(WordText::from(lit.to_owned()))],
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let compiler = compiler::factory::new(QuietKit);
    let mut program = compiler.compile_with_capabilities(
        &[],
        super::harness::test_caps(),
        &[make_lit_plan("ALPHA"), make_lit_plan("OMEGA")],
    )?;
    assert_eq!(program.body.base_admit.screened_deltas.len(), 2);

    let total_nodes = 65_540_usize;
    let mut arena = vec![TrieNode::Leaf(MultiLeafData::plain(ClauseSet::empty())); total_nodes];
    arena[65_535] = TrieNode::Leaf(MultiLeafData::plain(ClauseSet::from(vec![0_u16])));
    arena[65_536] = TrieNode::Leaf(MultiLeafData::plain(ClauseSet::from(vec![1_u16])));
    program.body.trie_arena = arena.into_boxed_slice();
    program.body.base_admit.trie_live =
        vec![BitWord(0); total_nodes.div_ceil(64)].into_boxed_slice();

    let mut delta_words = Vec::with_capacity(65_535 + 65_536);
    for nid in 1_u32..=65_535_u32 {
        delta_words.push(crate::direct_match::schema::internal::TrieWordMask {
            word: nid >> 6_u32,
            mask: 1_u64 << (nid & 63_u32),
        });
    }
    for nid in 1_u32..=65_536_u32 {
        delta_words.push(crate::direct_match::schema::internal::TrieWordMask {
            word: nid >> 6_u32,
            mask: 1_u64 << (nid & 63_u32),
        });
    }
    program.body.base_admit.delta_trie_words = delta_words.into_boxed_slice();
    let d0 = program.body.base_admit.screened_deltas[0];
    let d1 = program.body.base_admit.screened_deltas[1];
    program.body.base_admit.screened_deltas = Box::new([
        ScreenedClauseDelta {
            trie_start: 0,
            trie_len: 65_535,
            ..d0
        },
        ScreenedClauseDelta {
            trie_start: 65_535,
            trie_len: 65_536,
            ..d1
        },
    ]);
    Ok(program)
}

#[test]
fn screener_and_trie_dispatch_handle_65535_vs_65536_trie_activation_entries()
-> Result<(), DirectTestError> {
    let program = build_large_delta_program()?;
    let provider = FixtureProvider {
        nodes: vec![
            make_node(1, 0, 0, 5, vec![1]),
            make_node(2, 0, 0, 5, Vec::new()),
        ],
        tokens: Vec::new(),
        comments: Vec::new(),
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    };
    let tree = FixtureTree(&provider);
    let eval = evaluator::factory::new(flow_reachability::factory::new(QuietKit), QuietKit);
    let scr = screener::factory::new(eval, QuietKit);
    let mut scr_scratch = scr.new_scratch();
    let dispatcher = trie_dispatch::factory::new(QuietKit);
    let mut td_scratch = dispatcher.new_scratch();
    let root_facts = provider.nodes[1].facts;

    // Case A: Only ALPHA admitted -> 65,535 delta entries activate node 65,535, NOT 65,536.
    assert_eq!(
        scr.screen_file(
            &mut scr_scratch,
            &program,
            FileContext::from("a.rs"),
            SourceBytes(b"ALPHA"),
        ),
        Flag::Raised
    );
    prepare_screener_tables(
        &scr,
        &mut scr_scratch,
        &tree,
        &program,
        SourceBytes(b"ALPHA"),
    );
    let view_a = scr.active_view(&scr_scratch);
    assert!(bit_is_set(view_a.trie_live, 65_535));
    assert!(!bit_is_set(view_a.trie_live, 65_536));
    dispatcher.reset_file(&mut td_scratch, Count(2));
    let mut out = Vec::new();
    dispatch_trie_node(
        &dispatcher,
        &mut td_scratch,
        &tree,
        view_a,
        TrieDispatchInput {
            program: &program,
            source: SourceBytes(b"ALPHA"),
            ancestors: &[],
            root: 1,
            root_facts,
            nbytes: SourceBytes(b"ALPHA"),
            trie_id: TrieId(65_535),
        },
        &mut out,
    )?;
    assert_eq!(out, vec![ClauseId(0)]);

    // Case B: Only OMEGA admitted -> 65,536 delta entries starting at 65,535 activate node 65,536.
    assert_eq!(
        scr.screen_file(
            &mut scr_scratch,
            &program,
            FileContext::from("b.rs"),
            SourceBytes(b"OMEGA"),
        ),
        Flag::Raised
    );
    prepare_screener_tables(
        &scr,
        &mut scr_scratch,
        &tree,
        &program,
        SourceBytes(b"OMEGA"),
    );
    let view_b = scr.active_view(&scr_scratch);
    assert!(bit_is_set(view_b.trie_live, 65_535));
    assert!(bit_is_set(view_b.trie_live, 65_536));
    dispatcher.reset_file(&mut td_scratch, Count(2));
    out.clear();
    dispatch_trie_node(
        &dispatcher,
        &mut td_scratch,
        &tree,
        view_b,
        TrieDispatchInput {
            program: &program,
            source: SourceBytes(b"OMEGA"),
            ancestors: &[],
            root: 1,
            root_facts,
            nbytes: SourceBytes(b"OMEGA"),
            trie_id: TrieId(65_536),
        },
        &mut out,
    )?;
    assert_eq!(out, vec![ClauseId(1)]);
    Ok(())
}

fn large_offset_fixture() -> (Vec<u8>, u32, FixtureProvider) {
    let mut source = Vec::with_capacity(70_100);
    for _ in 0_usize..2_000_usize {
        source.extend_from_slice(b"0123456789012345678901234567890123\n");
    }
    let base = u32::try_from(source.len()).unwrap_or(0);
    assert!(base > 65_536);
    source.extend_from_slice(b"prefix MATCH_ME_HERE tail_after_end_node\n");
    let total_end = u32::try_from(source.len()).unwrap_or(0);

    let provider = FixtureProvider {
        nodes: vec![
            make_node(1, 0, 0, total_end, vec![1]),
            make_node(10, 0, base, base + 40, vec![2, 3, 4, 5, 6]),
            make_node(2, 1, base, base + 6, Vec::new()),
            make_node(3, 2, base + 2, base + 5, Vec::new()),
            make_node(3, 2, base + 7, base + 20, Vec::new()),
            make_node(3, 2, base + 30, base + 35, Vec::new()),
            make_node(4, 3, base + 25, base + 30, Vec::new()),
        ],
        tokens: vec![(
            1,
            SyntaxToken {
                kind: KindBits(9),
                field: FieldCode(0),
                span: span(base, base + 40),
                significance: TokenSignificance::Significant,
            },
        )],
        comments: Vec::new(),
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    };
    (source, base, provider)
}

fn build_desc_bounds_plan() -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(10)],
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
                        navigation: Navigation::Field(FieldCode(3)),
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Unkeyed,
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(4)],
                            tests: Vec::new(),
                            edges: Vec::new(),
                            capture: CaptureMode::Operand(Count(2)),
                        },
                    },
                    StructuralEdge {
                        navigation: Navigation::Descendant,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Unkeyed,
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(3)],
                            tests: vec![
                                StructuralTest::Join {
                                    other_slot: Count(1),
                                    other_prop: MatchProperty::End,
                                    self_prop: MatchProperty::Start,
                                    comparison: Comparison::AtLeast,
                                },
                                StructuralTest::Join {
                                    other_slot: Count(2),
                                    other_prop: MatchProperty::Start,
                                    self_prop: MatchProperty::Start,
                                    comparison: Comparison::Less,
                                },
                            ],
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
    }
}

fn build_large_offset_plans() -> [MatchPlan; 3] {
    let rule_line = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![StructuralTest::Line(Count(2001))],
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Bounds(SpanBound::Start(Count(0)), SpanBound::NextLine(Count(0))),
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };

    let rule_capture = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Token,
                kinds: vec![KindBits(9)],
                tests: vec![StructuralTest::Capture(WordText::from("(MATCH_ME_HERE)"))],
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };

    [rule_line, rule_capture, build_desc_bounds_plan()]
}

#[test]
fn absolute_vm_positions_above_65536_preserve_lines_captures_and_desc_bounds()
-> Result<(), DirectTestError> {
    let (source, base, provider) = large_offset_fixture();
    let plans = build_large_offset_plans();
    let compiler = compiler::factory::new(QuietKit);
    let program = compiler.compile_with_capabilities(&[], super::harness::test_caps(), &plans)?;
    assert_eq!(program.body.clauses.len(), 3);

    let line_clause = program
        .body
        .clauses
        .iter()
        .find(|clause| clause.rule.0 == 0)
        .expect("rule 0 clause");
    let capture_clause = program
        .body
        .clauses
        .iter()
        .find(|clause| clause.rule.0 == 1)
        .expect("rule 1 clause");
    let desc_clause = program
        .body
        .clauses
        .iter()
        .find(|clause| clause.rule.0 == 2)
        .expect("rule 2 clause");

    assert!(
        line_clause
            .vm
            .ops
            .iter()
            .any(|op| matches!(op, VmOp::CheckLine { .. }))
    );
    assert!(
        capture_clause
            .vm
            .ops
            .iter()
            .any(|op| matches!(op, VmOp::CapturePattern { .. }))
    );
    assert!(desc_clause.vm.ops.iter().any(|op| matches!(
        op,
        VmOp::DescendantAxis(data)
            if matches!(data.min_bound, DescLowerBound::AtLeastEnd(_))
                && matches!(data.max_bound, DescUpperBound::BeforeStart(_))
    )));

    let exec = make_exec(&provider);
    let mut scratch = exec.new_scratch();
    let hits = exec
        .execute(
            &mut scratch,
            &program,
            FileContext::from("large_pos.rs"),
            ByteSlice::from(source.as_slice()),
            ScreenMode::Screened,
        )?
        .hits;
    let got: Vec<(usize, u32, u32)> = hits
        .iter()
        .map(|hit| (hit.rule.0, hit.start.0, hit.end.0))
        .collect();
    assert_eq!(
        got,
        vec![
            (0, base, base + 41),
            (1, base + 7, base + 20),
            (2, base + 7, base + 20),
        ]
    );
    Ok(())
}
