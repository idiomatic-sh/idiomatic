//! R3.05 scaling proofs for `DescKeyCache` growth, pinned nested `CollectKeys`, and O(log N) binary search.

use super::super::super::super::interface::{
    MatcherServicePort as _, MatcherSessionServicePort as _,
};
use super::super::super::super::types::{MatchTarget, NodeStep, RootTokenCache};
use super::super::super::MatcherService;
use super::{ChainNode, ChainTree, default_test_caps, mk_facts};
use crate::direct_match::concepts::compiler;
use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use crate::direct_match::schema::{ClauseId, DirectProgram, QuietMatcherObserver, SourceBytes};
use instrumentation::Off;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort as _;
use ryo_language::{Count, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchElement, MatchExtent, MatchPlan, MatchProperty, Navigation, Seal, StructuralEdge,
    StructuralMatch, StructuralTest,
};

struct RunMetrics {
    hits: usize,
    builds: u64,
    peak_pinned: u16,
    slots_len: usize,
    probe_visits: u64,
}

fn run_matcher_root(prog: &DirectProgram, tree: &ChainTree, src_len: usize) -> RunMetrics {
    let matcher = MatcherService::new(Off);
    let mut scratch = matcher.new_scratch();
    let mut session = super::super::super::MatcherSessionService::from((
        &matcher,
        &mut scratch,
        tree,
        QuietMatcherObserver,
    ));
    let mut line_starts = Vec::new();
    let mut extra_ancestors = Vec::new();
    let mut hits = crate::direct_match::schema::hit_slab::HitSlab::new();
    let src = vec![b'x'; src_len];
    let mut step = NodeStep {
        source: SourceBytes(&src),
        line_starts: &mut line_starts,
        base_ancestors: &[],
        base_anc_counts: &[],
        extra_ancestors: &mut extra_ancestors,
        line_tokens: &[],
    };
    session.begin_node(0, RootTokenCache::Direct);
    let mut target = MatchTarget {
        step: &mut step,
        hits: &mut hits,
    };
    session
        .match_root(
            &mut target,
            ClauseId(0),
            0,
            tree.node(0),
            &prog.body.clauses[0],
        )
        .expect("match_root succeeds");
    RunMetrics {
        hits: hits.len(),
        builds: session.state.desc_index.next_gen,
        peak_pinned: session.state.desc_index.peak_pinned,
        slots_len: session.state.desc_index.slots.len(),
        probe_visits: session.state.desc_index.probe_visits,
    }
}

fn build_nine_edge_plan(k_module: u16, k_alias: u16, k_base: u16, edge_count: usize) -> MatchPlan {
    let mut edges = vec![StructuralEdge {
        navigation: Navigation::Child,
        through: EdgePath::Direct,
        seal: Seal::Exists,
        key: EdgeKey::Unkeyed,
        target: StructuralMatch {
            line_spatial: LineSpatialFilter::Any,
            element: MatchElement::Node,
            kinds: vec![KindBits(k_alias)],
            tests: Vec::new(),
            edges: Vec::new(),
            capture: CaptureMode::Project,
        },
    }];
    for edge_idx in 0..edge_count {
        let kind = k_base + u16::try_from(edge_idx).unwrap_or(0);
        let slot = Count(edge_idx + 1);
        edges.push(StructuralEdge {
            navigation: Navigation::Descendant,
            through: EdgePath::Direct,
            seal: Seal::Exists,
            key: EdgeKey::Equal {
                sibling: slot,
                owner: Count(0),
                property: MatchProperty::Fact(SyntaxProperty::StaticName),
            },
            target: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(kind)],
                tests: vec![StructuralTest::Join {
                    other_slot: Count(0),
                    other_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
                    self_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
                    comparison: Comparison::Equal,
                }],
                edges: Vec::new(),
                capture: CaptureMode::KeyOnly(slot),
            },
        });
    }
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(k_module)],
                tests: Vec::new(),
                edges,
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

#[test]
fn r3_05_nine_edge_round_robin_builds_each_desc_index_once() {
    // 9 sequential keyed descendant edges on the same module over N=200 aliases must perform
    // <= 9 total index builds (NOT 9 * 200 = 1,800 rebuilds from 8-slot LRU thrashing!).
    const K_MODULE: u16 = 1;
    const K_ALIAS: u16 = 2;
    const K_BASE: u16 = 10;
    const EDGE_COUNT: usize = 9;
    const ALIAS_COUNT: usize = 200;

    let plan = build_nine_edge_plan(K_MODULE, K_ALIAS, K_BASE, EDGE_COUNT);
    let prog = compiler::factory::new(Off)
        .compile_with_capabilities(&[], default_test_caps(), &[plan])
        .expect("compile 9-edge keyed plan");

    let mut nodes = vec![ChainNode {
        facts: mk_facts(K_MODULE, 0, 2_000),
        children: Vec::new(),
        name: None,
    }];
    let mut children = Vec::with_capacity(ALIAS_COUNT + EDGE_COUNT);
    for idx in 0..ALIAS_COUNT {
        let pos = u32::try_from(idx).unwrap_or(0);
        children.push(nodes.len());
        nodes.push(ChainNode {
            facts: mk_facts(K_ALIAS, pos, pos + 1),
            children: Vec::new(),
            name: Some("shared"),
        });
    }
    for edge_idx in 0..EDGE_COUNT {
        let kind = K_BASE + u16::try_from(edge_idx).unwrap_or(0);
        let pos = 500 + u32::try_from(edge_idx).unwrap_or(0);
        children.push(nodes.len());
        nodes.push(ChainNode {
            facts: mk_facts(kind, pos, pos + 1),
            children: Vec::new(),
            name: Some("shared"),
        });
    }
    nodes[0].children = children;

    let metrics = run_matcher_root(&prog, &ChainTree { nodes }, 2_000);
    assert_eq!(metrics.hits, ALIAS_COUNT, "all 200 aliases must match");
    assert!(
        metrics.builds <= 9,
        "R3.05: 9-edge round-robin over 200 aliases must perform <= 9 total builds (got {})",
        metrics.builds
    );
}

fn build_nested_collect_keys_plan(
    k_module: u16,
    k_alias: u16,
    k_block: u16,
    k_tag: u16,
    levels: usize,
) -> MatchPlan {
    let tag_edge = |slot: usize| StructuralEdge {
        navigation: Navigation::Child,
        through: EdgePath::Direct,
        seal: Seal::Exists,
        key: EdgeKey::Unkeyed,
        target: StructuralMatch {
            line_spatial: LineSpatialFilter::Any,
            element: MatchElement::Node,
            kinds: vec![KindBits(k_tag)],
            tests: Vec::new(),
            edges: Vec::new(),
            capture: CaptureMode::Operand(Count(slot)),
        },
    };
    let mut inner_shape = StructuralMatch {
        line_spatial: LineSpatialFilter::Any,
        element: MatchElement::Node,
        kinds: vec![KindBits(k_block)],
        tests: Vec::new(),
        edges: vec![tag_edge(levels)],
        capture: CaptureMode::Local,
    };
    for level in (1..levels).rev() {
        let next_desc = StructuralEdge {
            navigation: Navigation::Descendant,
            through: EdgePath::Direct,
            seal: Seal::Exists,
            key: EdgeKey::Equal {
                sibling: Count(level + 1),
                owner: Count(level),
                property: MatchProperty::Fact(SyntaxProperty::StaticName),
            },
            target: inner_shape,
        };
        inner_shape = StructuralMatch {
            line_spatial: LineSpatialFilter::Any,
            element: MatchElement::Node,
            kinds: vec![KindBits(k_block)],
            tests: Vec::new(),
            edges: vec![tag_edge(level), next_desc],
            capture: CaptureMode::Local,
        };
    }
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(k_module)],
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
                            kinds: vec![KindBits(k_alias)],
                            tests: Vec::new(),
                            edges: Vec::new(),
                            capture: CaptureMode::Project,
                        },
                    },
                    StructuralEdge {
                        navigation: Navigation::Descendant,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Equal {
                            sibling: Count(1),
                            owner: Count(0),
                            property: MatchProperty::Fact(SyntaxProperty::StaticName),
                        },
                        target: inner_shape,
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

#[test]
fn r3_05_ten_simultaneously_pinned_keyed_nested_collect_keys_grow_cache() {
    // 10 nested `KeyedNested` (NOT `KeyOrigin::Root`!) descendant edges where each level binds
    // a child K_TAG slot and immediately triggers the next level's `CollectKeys` index build.
    // All 10 slots must be simultaneously pinned (`peak_pinned >= 10`)!
    const K_MODULE: u16 = 1;
    const K_ALIAS: u16 = 2;
    const K_BLOCK: u16 = 3;
    const K_TAG: u16 = 4;
    const LEVELS: usize = 10;

    let plan = build_nested_collect_keys_plan(K_MODULE, K_ALIAS, K_BLOCK, K_TAG, LEVELS);
    let prog = compiler::factory::new(Off)
        .compile_with_capabilities(&[], default_test_caps(), &[plan])
        .expect("compile 10-level KeyedNested plan");

    let mut nodes = vec![
        ChainNode {
            facts: mk_facts(K_MODULE, 0, 100),
            children: vec![1, 2],
            name: None,
        },
        ChainNode {
            facts: mk_facts(K_ALIAS, 0, 1),
            children: Vec::new(),
            name: Some("k"),
        },
    ];
    for level in 0..LEVELS {
        let block_idx = nodes.len();
        let tag_idx = block_idx + 1;
        let next_block = block_idx + 2;
        let mut ch = vec![tag_idx];
        if level + 1 < LEVELS {
            ch.push(next_block);
        }
        nodes.push(ChainNode {
            facts: mk_facts(K_BLOCK, 2, 90),
            children: ch,
            name: None,
        });
        nodes.push(ChainNode {
            facts: mk_facts(K_TAG, 3, 4),
            children: Vec::new(),
            name: Some("k"),
        });
    }

    let metrics = run_matcher_root(&prog, &ChainTree { nodes }, 100);
    assert_eq!(
        metrics.hits, 1,
        "deeply nested KeyedNested chain must match"
    );
    assert!(
        metrics.peak_pinned >= 10,
        "R3.05: 10 nested KeyedNested CollectKeys builds must pin >= 10 slots simultaneously (got {})",
        metrics.peak_pinned
    );
    assert!(
        metrics.slots_len >= 10,
        "R3.05: DescKeyCache must hold >= 10 slots (got {})",
        metrics.slots_len
    );
}

fn build_dense_span_plan(k_module: u16, k_alias: u16, k_name: u16, cmp: Comparison) -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(k_module)],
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
                            kinds: vec![KindBits(k_alias)],
                            tests: Vec::new(),
                            edges: Vec::new(),
                            capture: CaptureMode::Project,
                        },
                    },
                    StructuralEdge {
                        navigation: Navigation::Descendant,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Equal {
                            sibling: Count(1),
                            owner: Count(0),
                            property: MatchProperty::Fact(SyntaxProperty::StaticName),
                        },
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(k_name)],
                            tests: vec![
                                StructuralTest::Join {
                                    other_slot: Count(0),
                                    other_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
                                    self_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
                                    comparison: Comparison::Equal,
                                },
                                StructuralTest::Join {
                                    other_slot: Count(0),
                                    other_prop: MatchProperty::Start,
                                    self_prop: MatchProperty::Start,
                                    comparison: cmp,
                                },
                            ],
                            edges: Vec::new(),
                            capture: CaptureMode::KeyOnly(Count(1)),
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

fn build_dense_span_tree(
    k_module: u16,
    k_alias: u16,
    k_name: u16,
    item_count: usize,
    names_first: bool,
    add_tail_match: bool,
) -> ChainTree {
    let mut nodes = vec![ChainNode {
        facts: mk_facts(k_module, 0, 2_000),
        children: Vec::new(),
        name: None,
    }];
    let mut ch = Vec::with_capacity(item_count * 2 + 1);
    for idx in 0..item_count {
        let pos = u32::try_from(idx).unwrap_or(0);
        ch.push(nodes.len());
        nodes.push(ChainNode {
            facts: mk_facts(if names_first { k_name } else { k_alias }, pos, pos + 1),
            children: Vec::new(),
            name: Some("x"),
        });
    }
    for idx in 0..item_count {
        let pos = 500 + u32::try_from(idx).unwrap_or(0);
        ch.push(nodes.len());
        nodes.push(ChainNode {
            facts: mk_facts(if names_first { k_alias } else { k_name }, pos, pos + 1),
            children: Vec::new(),
            name: Some("x"),
        });
    }
    if add_tail_match {
        ch.push(nodes.len());
        nodes.push(ChainNode {
            facts: mk_facts(k_name, 1_500, 1_501),
            children: Vec::new(),
            name: Some("x"),
        });
    }
    nodes[0].children = ch;
    ChainTree { nodes }
}

#[test]
fn r3_05_dense_zero_result_span_bounds_binary_search_in_o_log_n() {
    // Dense mismatched buckets: 400 aliases and 400 descendants share the same key "x",
    // failing `d.start > a.start` (all descendants precede all aliases) or `d.start < a.start`.
    // Binary search on monotonic start offsets MUST skip the entire bucket in O(log N) with 0 visits!
    const K_MODULE: u16 = 1;
    const K_ALIAS: u16 = 2;
    const K_NAME: u16 = 3;
    const ITEM_COUNT: usize = 400;

    let comp = compiler::factory::new(Off);
    let gt_prog = comp
        .compile_with_capabilities(
            &[],
            default_test_caps(),
            &[build_dense_span_plan(
                K_MODULE,
                K_ALIAS,
                K_NAME,
                Comparison::Greater,
            )],
        )
        .expect("compile d.start > a.start");
    let lt_prog = comp
        .compile_with_capabilities(
            &[],
            default_test_caps(),
            &[build_dense_span_plan(
                K_MODULE,
                K_ALIAS,
                K_NAME,
                Comparison::Less,
            )],
        )
        .expect("compile d.start < a.start");

    // Case 1: 400 earlier names + 400 later aliases under `d.start > a.start` => 0 hits, 0 probe visits!
    let after_tree = build_dense_span_tree(K_MODULE, K_ALIAS, K_NAME, ITEM_COUNT, true, false);
    let after_metrics = run_matcher_root(&gt_prog, &after_tree, 2_000);
    assert_eq!(after_metrics.hits, 0);
    assert_eq!(after_metrics.builds, 1);
    assert_eq!(
        after_metrics.probe_visits, 0,
        "R3.05: binary search must skip all 400 earlier names in O(log N) with 0 candidate visits"
    );

    // Case 2: 400 earlier aliases + 400 later names under `d.start < a.start` => 0 hits, 0 probe visits!
    let before_tree = build_dense_span_tree(K_MODULE, K_ALIAS, K_NAME, ITEM_COUNT, false, false);
    let before_metrics = run_matcher_root(&lt_prog, &before_tree, 2_000);
    assert_eq!(before_metrics.hits, 0);
    assert_eq!(before_metrics.builds, 1);
    assert_eq!(
        before_metrics.probe_visits, 0,
        "R3.05: binary search must skip all 400 later names in O(log N) with 0 candidate visits"
    );

    // Case 3: 400 earlier names + 400 aliases + 1 later tail name under `d.start > a.start`
    // => all 400 aliases match the 1 tail name with exactly 400 probe visits (1 per alias, NOT 160,400!).
    let tail_tree = build_dense_span_tree(K_MODULE, K_ALIAS, K_NAME, ITEM_COUNT, true, true);
    let tail_metrics = run_matcher_root(&gt_prog, &tail_tree, 2_000);
    assert_eq!(tail_metrics.hits, ITEM_COUNT);
    assert_eq!(tail_metrics.builds, 1);
    assert_eq!(
        tail_metrics.probe_visits,
        u64::try_from(ITEM_COUNT).unwrap_or(0),
        "R3.05: binary search must jump straight to the single matching tail entry (400 visits, NOT 160,400)"
    );
}

#[test]
fn r4_07_140_edge_round_robin_builds_each_desc_index_once() {
    // R4.07: 140 distinct keyed descendant edges (> old 128-slot LRU cliff!) across N=60 aliases
    // must build EACH (owner, edge) index AT MOST ONCE (`builds <= 140`, NOT 140 * 60 = 8,400!).
    const K_MODULE: u16 = 1;
    const K_ALIAS: u16 = 2;
    const K_BASE: u16 = 10;
    const EDGE_COUNT: usize = 140;
    const ALIAS_COUNT: usize = 60;

    let plan = build_nine_edge_plan(K_MODULE, K_ALIAS, K_BASE, EDGE_COUNT);
    let prog = compiler::factory::new(Off)
        .compile_with_capabilities(&[], default_test_caps(), &[plan])
        .expect("compile 140-edge keyed plan");

    let mut nodes = vec![ChainNode {
        facts: mk_facts(K_MODULE, 0, 2_000),
        children: Vec::new(),
        name: None,
    }];
    let mut children = Vec::with_capacity(ALIAS_COUNT + EDGE_COUNT);
    for idx in 0..ALIAS_COUNT {
        let pos = u32::try_from(idx).unwrap_or(0);
        children.push(nodes.len());
        nodes.push(ChainNode {
            facts: mk_facts(K_ALIAS, pos, pos + 1),
            children: Vec::new(),
            name: Some("shared"),
        });
    }
    for edge_idx in 0..EDGE_COUNT {
        let kind = K_BASE + u16::try_from(edge_idx).unwrap_or(0);
        let pos = 500 + u32::try_from(edge_idx).unwrap_or(0);
        children.push(nodes.len());
        nodes.push(ChainNode {
            facts: mk_facts(kind, pos, pos + 1),
            children: Vec::new(),
            name: Some("shared"),
        });
    }
    nodes[0].children = children;

    let metrics = run_matcher_root(&prog, &ChainTree { nodes }, 2_000);
    assert_eq!(metrics.hits, ALIAS_COUNT, "all 60 aliases must match");
    assert!(
        metrics.builds <= u64::try_from(EDGE_COUNT).unwrap_or(0),
        "R4.07: 140-edge round-robin must build each index at most once (expected <= 140, got {})",
        metrics.builds
    );
    assert!(
        metrics.slots_len >= EDGE_COUNT,
        "R4.07: per-file DescKeyCache must retain all 140 slots without LRU eviction (got {})",
        metrics.slots_len
    );
}

#[test]
fn r4_07_out_of_order_descendant_starts_binary_search_with_zero_disjoint_visits() {
    // R4.07: Even when descendant start offsets arrive out of order (strictly decreasing!),
    // index sealing sorts multi-entry buckets ascending by `span.start`, so `desc_bucket_range`
    // uses `partition_point` unconditionally with ZERO full-bucket fallback (`probe_visits == 0`)!
    const K_MODULE: u16 = 1;
    const K_ALIAS: u16 = 2;
    const K_NAME: u16 = 3;
    const ITEM_COUNT: usize = 300;

    let comp = compiler::factory::new(Off);
    let gt_prog = comp
        .compile_with_capabilities(
            &[],
            default_test_caps(),
            &[build_dense_span_plan(
                K_MODULE,
                K_ALIAS,
                K_NAME,
                Comparison::Greater,
            )],
        )
        .expect("compile d.start > a.start");

    // Build 300 names in strictly DECREASING start order (399, 398, ..., 100), followed by 300 aliases at 500..800.
    let mut nodes = vec![ChainNode {
        facts: mk_facts(K_MODULE, 0, 2_000),
        children: Vec::new(),
        name: None,
    }];
    let mut ch = Vec::with_capacity(ITEM_COUNT * 2 + 1);
    for idx in (0..ITEM_COUNT).rev() {
        let pos = 100 + u32::try_from(idx).unwrap_or(0);
        ch.push(nodes.len());
        nodes.push(ChainNode {
            facts: mk_facts(K_NAME, pos, pos + 1),
            children: Vec::new(),
            name: Some("x"),
        });
    }
    for idx in 0..ITEM_COUNT {
        let pos = 500 + u32::try_from(idx).unwrap_or(0);
        ch.push(nodes.len());
        nodes.push(ChainNode {
            facts: mk_facts(K_ALIAS, pos, pos + 1),
            children: Vec::new(),
            name: Some("x"),
        });
    }
    nodes[0].children = ch;

    let disjoint_metrics = run_matcher_root(
        &gt_prog,
        &ChainTree {
            nodes: nodes.clone(),
        },
        2_000,
    );
    assert_eq!(disjoint_metrics.hits, 0);
    assert_eq!(disjoint_metrics.builds, 1);
    assert_eq!(
        disjoint_metrics.probe_visits, 0,
        "R4.07: out-of-order descendant starts must still binary-search cleanly with 0 disjoint visits"
    );

    // Add 1 out-of-order later match at the very beginning of the children list (pos 1500)
    // and verify exact parity + strictly 1 visit per alias (300 total, NOT 300 * 301 = 90,300!).
    let tail_idx = nodes.len();
    nodes.push(ChainNode {
        facts: mk_facts(K_NAME, 1_500, 1_501),
        children: Vec::new(),
        name: Some("x"),
    });
    nodes[0].children.insert(0, tail_idx);
    let tail_metrics = run_matcher_root(&gt_prog, &ChainTree { nodes }, 2_000);
    assert_eq!(tail_metrics.hits, ITEM_COUNT);
    assert_eq!(
        tail_metrics.probe_visits,
        u64::try_from(ITEM_COUNT).unwrap_or(0),
        "R4.07: out-of-order tail match must be located in O(log N) with 1 visit per alias"
    );
}
