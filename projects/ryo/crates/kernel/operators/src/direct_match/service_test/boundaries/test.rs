//! Codex Round 1 boundary tests:
//! 1. 255 vs 256 kind buckets in `KindLut` and end-to-end trie dispatch at kinds 254, 255, 256, 300.
//! 2. 65,535 vs 65,536-byte keys in `TextTrie` and end-to-end node/token spans.
//! 3. 65,535 vs 65,536 trie activation entries in `ScreenedClauseDelta`, `delta_trie_nodes`, `trie_live`, and `DecisionDag`.
//! 4. Absolute VM positions > 65,536 bytes (`Offset`, `line_starts`, `CheckLine`, `CapturePattern`, `DescLowerBound`/`DescUpperBound`).

#![cfg(test)]

use super::super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::super::concepts::decision_dag::interface::{
    DagInput, DagOutput, DagScratch, DecisionDagServicePort, DecisionDagSessionServicePort as _,
    ScopedGuardMask,
};
use super::super::super::concepts::matched_hits::schema::MatchedHits;
use super::super::super::concepts::program_ir::schema::{ClauseActivation, TrieWordMask};
use super::super::super::concepts::screener::interface::{
    ScreenerServicePort, ScreenerTableSessionServicePort as _,
};
use super::super::super::concepts::screener::types::{ActiveScreenView, ScreenScratch};
use super::super::super::concepts::vm_ir::schema::{BitWord, ClauseId, SourceBytes, TrieId};
use super::super::super::concepts::vm_ops::schema::{DescLowerBound, DescUpperBound, VmOp};
use super::super::super::concepts::vm_trie::schema::{
    ClauseSet, KindLut, MultiLeafData, SplitKey, TextTrie, TrieNode,
};
use super::super::super::concepts::{
    compiler, decision_dag, evaluator, flow_reachability, screener,
};
use super::super::super::interface::DirectMatchServicePort as _;
use super::super::super::schema::{DirectProgram, FileContext};
use super::super::harness::fixtures::{
    self as harness, DirectTestError, FixtureNodeId, FixtureProvider, FixtureTree, QuietKit,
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
use ryo_relations::description::types::WordText;
use ryo_relations::table::types::Count;
use std::cell::Cell;
use std::sync::Arc;

fn lookup_kind_lut(lut: &KindLut, kind: u16) -> Option<TrieId> {
    match lut {
        KindLut::Empty => None,
        KindLut::One(k0, id0) => (*k0 == kind).then_some(*id0),
        KindLut::Two(k0, id0, k1, id1) => (*k0 == kind)
            .then_some(*id0)
            .or_else(|| (*k1 == kind).then_some(*id1)),
        KindLut::Table(table) => {
            let slot = *table.kind_to_slot.get(usize::from(kind))?;
            (slot != u16::MAX)
                .then(|| table.slots.get(usize::from(slot)).copied())
                .flatten()
        }
    }
}

fn build_parent_kind_plans(leaf_kind: u16, max_parent_kind: u16) -> Vec<MatchPlan> {
    (0_u16..=max_parent_kind)
        .map(|parent_kind| {
            let target = StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(parent_kind)],
                tests: Vec::new(),
                edges: Vec::new(),
                capture: CaptureMode::Local,
            };
            MatchPlan {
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
                            target,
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
        })
        .collect()
}

fn find_parent_kind_lut(program: &DirectProgram) -> Option<&KindLut> {
    program.body.trie_arena.iter().find_map(|node| {
        if let TrieNode::Split {
            key: SplitKey::ParentKind(lut),
            ..
        }
        | TrieNode::Parent { by_kind: lut, .. } = node
        {
            Some(lut)
        } else {
            None
        }
    })
}

fn find_text_trie(program: &DirectProgram) -> Option<&TextTrie> {
    program.body.trie_arena.iter().find_map(|node| {
        if let TrieNode::Split {
            key: SplitKey::Text(trie),
            ..
        } = node
        {
            Some(trie)
        } else {
            None
        }
    })
}

#[test]
fn kind_lut_255_vs_256_buckets_and_decision_dag_across_boundary() -> Result<(), DirectTestError> {
    let (leaf_kind, compiler, caps) = (
        400_u16,
        compiler::factory::new(QuietKit),
        harness::test_caps(),
    );
    let prog_255 =
        compiler.compile_with_capabilities(&[], caps, &build_parent_kind_plans(leaf_kind, 254))?;
    let lut_255 = find_parent_kind_lut(&prog_255).expect("255-bucket parent KindLut");
    assert!(matches!(lut_255, KindLut::Table(t) if t.slots.len() == 255));
    assert!(lookup_kind_lut(lut_255, 254).is_some() && lookup_kind_lut(lut_255, 255).is_none());

    let prog_256 =
        compiler.compile_with_capabilities(&[], caps, &build_parent_kind_plans(leaf_kind, 255))?;
    let lut_256 = find_parent_kind_lut(&prog_256).expect("256-bucket parent KindLut");
    assert!(matches!(lut_256, KindLut::Table(t) if t.slots.len() == 256));
    assert!(lookup_kind_lut(lut_256, 0).is_some() && lookup_kind_lut(lut_256, 254).is_some());
    assert!(lookup_kind_lut(lut_256, 255).is_some() && lookup_kind_lut(lut_256, 256).is_none());

    let program =
        compiler.compile_with_capabilities(&[], caps, &build_parent_kind_plans(leaf_kind, 300))?;
    assert!(
        matches!(find_parent_kind_lut(&program), Some(KindLut::Table(t)) if t.slots.len() == 301)
    );

    let mut nodes = vec![harness::make_node(500, 0, 0, 10, vec![1, 3, 5, 7, 9])];
    for (idx, &pkind) in [254_u16, 255, 256, 300, 301].iter().enumerate() {
        let off = u32::try_from(idx * 2).unwrap_or(0);
        let child_idx = nodes.len() + 1;
        nodes.push(harness::make_node(pkind, 0, off, off + 2, vec![child_idx]));
        nodes.push(harness::make_node(leaf_kind, 0, off, off + 2, Vec::new()));
    }
    let mut provider = harness::sample_provider(SyntaxAcceptance::Accepted);
    provider.nodes = nodes;
    let mut exec = harness::make_exec(&provider);
    let hits = exec
        .execute(
            &program,
            FileContext::from("boundary_kinds.rs"),
            ByteSlice::from(b"0011223344".as_slice()),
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

fn check_text_trie_key_boundary(
    key_65535: &[u8],
    key_65536: &[u8],
    plan_65535: &MatchPlan,
    plan_65536: &MatchPlan,
) -> Result<(), DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    let caps = harness::test_caps();

    let prog_65535 =
        compiler.compile_with_capabilities(&[], caps, std::slice::from_ref(plan_65535))?;
    let trie_65535 = find_text_trie(&prog_65535).expect("65,535-byte TextTrie");
    assert!(matches!(trie_65535, TextTrie::One { len: 65_535, .. }));

    let prog_65536 =
        compiler.compile_with_capabilities(&[], caps, std::slice::from_ref(plan_65536))?;
    let trie_65536 = find_text_trie(&prog_65536).expect("65,536-byte TextTrie");
    match trie_65536 {
        TextTrie::Hash(data) => {
            assert_eq!(data.min_len, 65_536);
            assert_eq!(data.max_len, 65_536);
            assert!(data.map.contains_key(key_65536));
            assert!(!data.map.contains_key(key_65535));
        }
        TextTrie::Empty | TextTrie::One { .. } | TextTrie::Small(_) => {
            panic!("65,536-byte key must lower to TextTrie::Hash, not truncate u16 len");
        }
    }

    let prog_both =
        compiler.compile_with_capabilities(&[], caps, &[plan_65535.clone(), plan_65536.clone()])?;
    let trie_both = find_text_trie(&prog_both).expect("65,535+65,536 TextTrie");
    match trie_both {
        TextTrie::Hash(data) => {
            assert_eq!(data.min_len, 65_535);
            assert_eq!(data.max_len, 65_536);
            assert!(data.map.contains_key(key_65535));
            assert!(data.map.contains_key(key_65536));
        }
        TextTrie::Empty | TextTrie::One { .. } | TextTrie::Small(_) => {
            panic!("65,535 + 65,536 keys must lower to TextTrie::Hash");
        }
    }
    Ok(())
}

#[test]
fn text_trie_and_spans_handle_65535_vs_65536_byte_keys_without_truncation()
-> Result<(), DirectTestError> {
    let mut key_65535 = vec![b'a'; 65_535];
    key_65535[65_534] = b'X';
    let mut key_65536 = vec![b'a'; 65_536];
    key_65536[65_534] = b'X';
    key_65536[65_535] = b'Y';

    let mut source = Vec::with_capacity(65_535 + 1 + 65_536);
    source.extend_from_slice(&key_65535);
    source.push(b'\n');
    let second_start = u32::try_from(source.len()).unwrap_or(0);
    source.extend_from_slice(&key_65536);
    let total_end = u32::try_from(source.len()).unwrap_or(0);

    let provider = FixtureProvider {
        nodes: vec![
            harness::make_node(1, 0, 0, total_end, vec![1, 2]),
            harness::make_node(2, 0, 0, 65_535, Vec::new()),
            harness::make_node(2, 0, second_start, total_end, Vec::new()),
        ],
        tokens: vec![
            (
                0,
                SyntaxToken {
                    kind: KindBits(9),
                    field: FieldCode(0),
                    span: harness::span(0, 65_535),
                    significance: TokenSignificance::Significant,
                },
            ),
            (
                0,
                SyntaxToken {
                    kind: KindBits(9),
                    field: FieldCode(0),
                    span: harness::span(second_start, total_end),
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

    let str_65535 = String::from_utf8(key_65535.clone()).expect("ascii");
    let str_65536 = String::from_utf8(key_65536.clone()).expect("ascii");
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
    let node_65535 = make_src_plan(MatchElement::Node, 2, &str_65535);
    let node_65536 = make_src_plan(MatchElement::Node, 2, &str_65536);
    check_text_trie_key_boundary(&key_65535, &key_65536, &node_65535, &node_65536)?;
    let plans = vec![
        node_65535,
        node_65536,
        make_src_plan(MatchElement::Token, 9, &str_65535),
        make_src_plan(MatchElement::Token, 9, &str_65536),
    ];
    let hits = harness::run_fixture_plans(&provider, &[], &plans, "big_keys.txt", &source)?;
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
    scratch: &mut ScreenScratch,
    tree: &FixtureTree<'_>,
    program: &DirectProgram,
    _source: SourceBytes<'_>,
) where
    S: ScreenerServicePort,
{
    let mut session = S::TableSession::from((scr, scratch, tree));
    let token_plan = session.prepare_tables(program);
    assert_eq!(token_plan.check_tokens, Flag::Lowered);
}

fn dispatch_trie_node<D>(
    dispatcher: &D,
    scratch: &mut DagScratch,
    tree: &FixtureTree<'_>,
    active: ActiveScreenView<'_>,
    input: DagInput<'_, FixtureNodeId>,
    out: &mut Vec<ClauseId>,
) -> Result<(), WalkError>
where
    D: DecisionDagServicePort,
{
    let mut session = D::Session::from((dispatcher, scratch, tree));
    let mut resumes = Vec::new();
    let mut hits = MatchedHits {
        headers: Vec::new(),
        bindings: Vec::new(),
        anc_counts: Vec::new(),
    };
    session.dispatch(
        active,
        input,
        DagOutput {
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
        super::super::harness::fixtures::test_caps(),
        &[make_lit_plan("ALPHA"), make_lit_plan("OMEGA")],
    )?;
    assert_eq!(program.body.base_admit.activations.len(), 2);

    let total_nodes = 65_540_usize;
    let plain_leaf = |mask0: u64| {
        TrieNode::Leaf(MultiLeafData {
            clauses: ClauseSet {
                word0: 0,
                mask0,
                extra: Box::new([]),
            },
            overrides_start: 0,
            overrides_len: 0,
        })
    };
    let mut arena = vec![plain_leaf(0); total_nodes];
    arena[65_535] = plain_leaf(1_u64 << 0);
    arena[65_536] = plain_leaf(1_u64 << 1);
    let body = Arc::make_mut(&mut program.body);
    body.trie_arena = arena.into_boxed_slice();
    let trie_word_count = total_nodes.div_ceil(64);
    body.base_admit.trie_word_count = Count(trie_word_count);
    body.base_admit.always_trie_live = vec![BitWord(0); trie_word_count].into_boxed_slice();
    let mut delta_words = Vec::with_capacity(65_535 + 65_536);
    for nid in 1_u32..=65_535_u32 {
        delta_words.push(TrieWordMask {
            word: nid >> 6_u32,
            mask: 1_u64 << (nid & 63_u32),
        });
    }
    for nid in 1_u32..=65_536_u32 {
        delta_words.push(TrieWordMask {
            word: nid >> 6_u32,
            mask: 1_u64 << (nid & 63_u32),
        });
    }
    body.base_admit.delta_trie_words = delta_words.into_boxed_slice();
    let d0 = body.base_admit.activations[0];
    let d1 = body.base_admit.activations[1];
    body.base_admit.activations = Box::new([
        ClauseActivation {
            trie_start: 0,
            trie_len: 65_535,
            ..d0
        },
        ClauseActivation {
            trie_start: 65_535,
            trie_len: 65_536,
            ..d1
        },
    ]);
    Ok(program)
}

#[test]
fn screener_and_decision_dag_handle_65535_vs_65536_trie_activation_entries()
-> Result<(), DirectTestError> {
    let program = build_large_delta_program()?;
    let provider = FixtureProvider {
        nodes: vec![
            harness::make_node(1, 0, 0, 5, vec![1]),
            harness::make_node(2, 0, 0, 5, Vec::new()),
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
    let dispatcher = decision_dag::factory::new(QuietKit);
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
    let make_input = |src: &'static [u8], trie_id| DagInput {
        program: &program,
        source: SourceBytes(src),
        ancestors: &[],
        root: FixtureNodeId(1),
        root_facts,
        nbytes: SourceBytes(src),
        trie_id,
        active_guards: ScopedGuardMask(0),
    };
    dispatcher.reset_file(&mut td_scratch, Count(2));
    let mut out = Vec::new();
    dispatch_trie_node(
        &dispatcher,
        &mut td_scratch,
        &tree,
        view_a,
        make_input(b"ALPHA", TrieId(65_535)),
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
        make_input(b"OMEGA", TrieId(65_536)),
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
            harness::make_node(1, 0, 0, total_end, vec![1]),
            harness::make_node(10, 0, base, base + 40, vec![2, 3, 4, 5, 6]),
            harness::make_node(2, 1, base, base + 6, Vec::new()),
            harness::make_node(3, 2, base + 2, base + 5, Vec::new()),
            harness::make_node(3, 2, base + 7, base + 20, Vec::new()),
            harness::make_node(3, 2, base + 30, base + 35, Vec::new()),
            harness::make_node(4, 3, base + 25, base + 30, Vec::new()),
        ],
        tokens: vec![(
            1,
            SyntaxToken {
                kind: KindBits(9),
                field: FieldCode(0),
                span: harness::span(base, base + 40),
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
    let program = compiler.compile_with_capabilities(
        &[],
        super::super::harness::fixtures::test_caps(),
        &plans,
    )?;
    assert_eq!(program.body.clauses.len(), 3);

    let line_clause = program
        .body
        .clauses
        .iter()
        .find(|c| c.rule.0 == 0)
        .expect("rule 0");
    let capture_clause = program
        .body
        .clauses
        .iter()
        .find(|c| c.rule.0 == 1)
        .expect("rule 1");
    let desc_clause = program
        .body
        .clauses
        .iter()
        .find(|c| c.rule.0 == 2)
        .expect("rule 2");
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

    let mut exec = harness::make_exec(&provider);
    let hits = exec
        .execute(
            &program,
            FileContext::from("large_pos.rs"),
            ByteSlice::from(source.as_slice()),
        )?
        .hits;
    let got: Vec<(usize, u32, u32)> = hits
        .iter()
        .map(|h| (h.rule.0, h.start.0, h.end.0))
        .collect();
    assert_eq!(
        got,
        vec![
            (0, base, base + 41),
            (1, base + 7, base + 20),
            (2, base + 7, base + 20)
        ]
    );
    Ok(())
}
