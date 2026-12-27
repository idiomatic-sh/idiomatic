//! Executable Round-5 Codex proofs for R5.04 (collector snapshot `anc_pool` lifetime across
//! rewind, replacement, and nested collector replay), R5.08 (O(D) repeated-root ancestor
//! initialization), and R5.12 (loud `WalkError::Library` on underflow / missing restore slice).

use super::super::super::super::interface::{
    MatcherServicePort as _, MatcherSessionServicePort as _,
};
use super::super::super::super::types::{MatchTarget, NodeStep, RootTokenCache};
use super::super::super::{MatcherService, cache};
use super::round5_codex::eval_single_root_starts;
use super::{ChainNode, ChainTree, default_test_caps, make_eval_session, mk_facts};
use crate::direct_match::concepts::compiler;
use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use crate::direct_match::concepts::evaluator;
use crate::direct_match::concepts::evaluator::interface::EvaluatorSessionServicePort as _;
use crate::direct_match::schema::internal::AncCountQuery;
use crate::direct_match::schema::{ClauseId, FileContext, QuietMatcherObserver, SourceBytes};
use crate::direct_walk::schema::AncestorFrame;
use instrumentation::Off;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort as _;
use ryo_language::{Count, KindBits};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchCondition, MatchElement, MatchExtent, MatchPlan, MatchValue, Navigation, Seal,
    StructuralEdge, StructuralMatch,
};
use ryo_relations::cells::types::Integer;

fn build_r5_04_collector_plan(k_module: u16, k_block: u16, k_expr: u16, k_name: u16) -> MatchPlan {
    // Codex R5.04 exact counterexample:
    // match s: module {
    //     last contains block {
    //         contains e: expr {
    //             contains name
    //         }
    //     }
    // } where ancestor_count(e, "block") = 1;
    // emit e;
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(k_module)],
                tests: Vec::new(),
                edges: vec![StructuralEdge {
                    navigation: Navigation::Descendant,
                    through: EdgePath::Direct,
                    seal: Seal::Last,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(k_block)],
                        tests: Vec::new(),
                        edges: vec![StructuralEdge {
                            navigation: Navigation::Descendant,
                            through: EdgePath::Direct,
                            seal: Seal::Exists,
                            key: EdgeKey::Unkeyed,
                            target: StructuralMatch {
                                line_spatial: LineSpatialFilter::Any,
                                element: MatchElement::Node,
                                kinds: vec![KindBits(k_expr)],
                                tests: Vec::new(),
                                edges: vec![StructuralEdge {
                                    navigation: Navigation::Descendant,
                                    through: EdgePath::Direct,
                                    seal: Seal::Exists,
                                    key: EdgeKey::Unkeyed,
                                    target: StructuralMatch {
                                        line_spatial: LineSpatialFilter::Any,
                                        element: MatchElement::Node,
                                        kinds: vec![KindBits(k_name)],
                                        tests: Vec::new(),
                                        edges: Vec::new(),
                                        capture: CaptureMode::Local,
                                    },
                                }],
                                capture: CaptureMode::Project,
                            },
                        }],
                        capture: CaptureMode::Local,
                    },
                }],
                capture: CaptureMode::Local,
            },
            conditions: vec![MatchCondition {
                left: MatchValue::AncestorCount(Count(0), vec![KindBits(k_block)]),
                comparison: Comparison::Equal,
                right: MatchValue::Number(Integer::from(1_i64)),
            }],
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    }
}

#[test]
fn r5_04_collector_snapshot_preserves_anc_pool_across_rewind() {
    const K_MODULE: u16 = 1;
    const K_BLOCK: u16 = 2;
    const K_EXPR: u16 = 3;
    const K_NAME: u16 = 4;

    // Case 1: Successful-then-failed streaming candidate under `last contains block` (Codex R5.04!).
    let succ_then_fail = ChainTree {
        nodes: vec![
            ChainNode {
                facts: mk_facts(K_MODULE, 0, 50),
                children: vec![1],
                name: None,
            },
            ChainNode {
                facts: mk_facts(K_BLOCK, 1, 49),
                children: vec![2, 3],
                name: None,
            },
            ChainNode {
                facts: mk_facts(K_EXPR, 10, 15),
                children: vec![4],
                name: None,
            },
            ChainNode {
                facts: mk_facts(K_EXPR, 20, 25),
                children: Vec::new(),
                name: None,
            },
            ChainNode {
                facts: mk_facts(K_NAME, 11, 12),
                children: Vec::new(),
                name: Some("x"),
            },
        ],
    };
    let starts_1 = eval_single_root_starts(
        build_r5_04_collector_plan(K_MODULE, K_BLOCK, K_EXPR, K_NAME),
        &succ_then_fail,
        64,
    );
    assert_eq!(
        starts_1,
        vec![10],
        "R5.04: successful-then-failed streaming candidate must preserve snapshot anc_pool evidence"
    );

    // Case 2: Failed-then-successful streaming candidate under `last contains block`.
    let fail_then_succ = ChainTree {
        nodes: vec![
            ChainNode {
                facts: mk_facts(K_MODULE, 0, 50),
                children: vec![1],
                name: None,
            },
            ChainNode {
                facts: mk_facts(K_BLOCK, 1, 49),
                children: vec![2, 3],
                name: None,
            },
            ChainNode {
                facts: mk_facts(K_EXPR, 10, 15),
                children: Vec::new(),
                name: None,
            },
            ChainNode {
                facts: mk_facts(K_EXPR, 20, 25),
                children: vec![4],
                name: None,
            },
            ChainNode {
                facts: mk_facts(K_NAME, 21, 22),
                children: Vec::new(),
                name: Some("x"),
            },
        ],
    };
    let starts_2 = eval_single_root_starts(
        build_r5_04_collector_plan(K_MODULE, K_BLOCK, K_EXPR, K_NAME),
        &fail_then_succ,
        64,
    );
    assert_eq!(
        starts_2,
        vec![20],
        "R5.04: failed-then-successful streaming candidate must emit expr at start=20"
    );
}

#[test]
fn r5_04_collector_snapshot_preserves_anc_pool_across_replacement() {
    const K_MODULE: u16 = 1;
    const K_BLOCK: u16 = 2;
    const K_EXPR: u16 = 3;
    const K_NAME: u16 = 4;

    // `CollectLast` replacement across two blocks where the second block also has
    // successful-then-failed streaming candidates -> emits second block's expr (start=30).
    let replace_tree = ChainTree {
        nodes: vec![
            ChainNode {
                facts: mk_facts(K_MODULE, 0, 60),
                children: vec![1, 4],
                name: None,
            },
            ChainNode {
                facts: mk_facts(K_BLOCK, 1, 25),
                children: vec![2],
                name: None,
            },
            ChainNode {
                facts: mk_facts(K_EXPR, 5, 10),
                children: vec![3],
                name: None,
            },
            ChainNode {
                facts: mk_facts(K_NAME, 6, 7),
                children: Vec::new(),
                name: Some("a"),
            },
            ChainNode {
                facts: mk_facts(K_BLOCK, 26, 59),
                children: vec![5, 6],
                name: None,
            },
            ChainNode {
                facts: mk_facts(K_EXPR, 30, 35),
                children: vec![7],
                name: None,
            },
            ChainNode {
                facts: mk_facts(K_EXPR, 40, 45),
                children: Vec::new(),
                name: None,
            },
            ChainNode {
                facts: mk_facts(K_NAME, 31, 32),
                children: Vec::new(),
                name: Some("b"),
            },
        ],
    };
    let starts = eval_single_root_starts(
        build_r5_04_collector_plan(K_MODULE, K_BLOCK, K_EXPR, K_NAME),
        &replace_tree,
        64,
    );
    assert_eq!(
        starts,
        vec![30],
        "R5.04: CollectLast replacement must compact anc_pool while preserving surviving snapshot evidence"
    );
}

#[test]
fn r6_13_collect_last_2000_replacements_keep_anc_pool_peak_o1() {
    const K_MODULE: u16 = 1;
    const K_BLOCK: u16 = 2;
    const K_EXPR: u16 = 3;
    const K_NAME: u16 = 4;
    const REPLACEMENTS: usize = 2_000;

    // R6.13: 2,000 consecutive CollectLast replacements each producing ancestor evidence must
    // immediately reclaim discarded evidence so `anc_pool_peak` stays O(1), NOT Theta(N) = 2,000!
    let mut nodes = vec![ChainNode {
        facts: mk_facts(K_MODULE, 0, 100_000),
        children: Vec::with_capacity(REPLACEMENTS),
        name: None,
    }];
    for idx in 0..REPLACEMENTS {
        let block_id = nodes.len();
        let expr_id = block_id + 1;
        let name_id = block_id + 2;
        let base = u32::try_from(idx * 10 + 1).unwrap_or(1);
        nodes[0].children.push(block_id);
        nodes.push(ChainNode {
            facts: mk_facts(K_BLOCK, base, base + 8),
            children: vec![expr_id],
            name: None,
        });
        nodes.push(ChainNode {
            facts: mk_facts(K_EXPR, base + 1, base + 6),
            children: vec![name_id],
            name: None,
        });
        nodes.push(ChainNode {
            facts: mk_facts(K_NAME, base + 2, base + 3),
            children: Vec::new(),
            name: Some("v"),
        });
    }
    let tree = ChainTree { nodes };
    let prog = compiler::factory::new(Off)
        .compile_with_capabilities(
            &[],
            default_test_caps(),
            &[build_r5_04_collector_plan(
                K_MODULE, K_BLOCK, K_EXPR, K_NAME,
            )],
        )
        .expect("compile R6.13 replacement plan");
    let matcher = MatcherService::new(Off);
    let mut scratch = matcher.new_scratch();
    let mut session = super::super::super::MatcherSessionService::from((
        &matcher,
        &mut scratch,
        &tree,
        QuietMatcherObserver,
    ));
    let mut line_starts = Vec::new();
    let mut extra_ancestors = Vec::new();
    let mut hits = crate::direct_match::schema::hit_slab::HitSlab::new();
    let src = vec![b'x'; 100_000];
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
    assert!(
        session.state.anc_pool_peak <= 4,
        "R6.13: CollectLast replacement must reclaim discarded anc_pool evidence immediately (peak <= 4, got {})",
        session.state.anc_pool_peak
    );
    let eval_svc = evaluator::factory::new(
        crate::direct_match::concepts::flow_reachability::factory::new(Off),
        Off,
    );
    let eval_session = make_eval_session(&eval_svc, &tree);
    let emitted = eval_session
        .evaluate(
            &prog,
            FileContext::from("r6_13.py"),
            SourceBytes(&src),
            &mut hits,
        )
        .expect("evaluate succeeds");
    let expected_last_expr_start = u32::try_from((REPLACEMENTS - 1) * 10 + 2).unwrap_or(0);
    assert_eq!(
        emitted.iter().map(|hit| hit.start.0).collect::<Vec<_>>(),
        vec![expected_last_expr_start],
        "R6.13: 2,000th CollectLast replacement must survive with valid ancestor count evidence"
    );
}

fn build_r5_04_nested_collector_plan(
    k_module: u16,
    k_block: u16,
    k_expr: u16,
    k_name: u16,
) -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(k_module)],
                tests: Vec::new(),
                edges: vec![StructuralEdge {
                    navigation: Navigation::Descendant,
                    through: EdgePath::Direct,
                    seal: Seal::Last,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(k_block)],
                        tests: Vec::new(),
                        edges: vec![StructuralEdge {
                            navigation: Navigation::Descendant,
                            through: EdgePath::Direct,
                            seal: Seal::Last,
                            key: EdgeKey::Unkeyed,
                            target: StructuralMatch {
                                line_spatial: LineSpatialFilter::Any,
                                element: MatchElement::Node,
                                kinds: vec![KindBits(k_block)],
                                tests: Vec::new(),
                                edges: vec![StructuralEdge {
                                    navigation: Navigation::Descendant,
                                    through: EdgePath::Direct,
                                    seal: Seal::Exists,
                                    key: EdgeKey::Unkeyed,
                                    target: StructuralMatch {
                                        line_spatial: LineSpatialFilter::Any,
                                        element: MatchElement::Node,
                                        kinds: vec![KindBits(k_expr)],
                                        tests: Vec::new(),
                                        edges: vec![StructuralEdge {
                                            navigation: Navigation::Descendant,
                                            through: EdgePath::Direct,
                                            seal: Seal::Exists,
                                            key: EdgeKey::Unkeyed,
                                            target: StructuralMatch {
                                                line_spatial: LineSpatialFilter::Any,
                                                element: MatchElement::Node,
                                                kinds: vec![KindBits(k_name)],
                                                tests: Vec::new(),
                                                edges: Vec::new(),
                                                capture: CaptureMode::Local,
                                            },
                                        }],
                                        capture: CaptureMode::Project,
                                    },
                                }],
                                capture: CaptureMode::Local,
                            },
                        }],
                        capture: CaptureMode::Local,
                    },
                }],
                capture: CaptureMode::Local,
            },
            conditions: vec![MatchCondition {
                left: MatchValue::AncestorCount(Count(0), vec![KindBits(k_block)]),
                comparison: Comparison::Equal,
                right: MatchValue::Number(Integer::from(2_i64)),
            }],
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    }
}

#[test]
fn r5_04_collector_snapshot_preserves_anc_pool_across_nested_replay() {
    const K_MODULE: u16 = 1;
    const K_BLOCK: u16 = 2;
    const K_EXPR: u16 = 3;
    const K_NAME: u16 = 4;

    let nested_tree = ChainTree {
        nodes: vec![
            ChainNode {
                facts: mk_facts(K_MODULE, 0, 80),
                children: vec![1],
                name: None,
            },
            ChainNode {
                facts: mk_facts(K_BLOCK, 1, 79),
                children: vec![2, 5],
                name: None,
            },
            ChainNode {
                facts: mk_facts(K_BLOCK, 2, 30),
                children: vec![3],
                name: None,
            },
            ChainNode {
                facts: mk_facts(K_EXPR, 5, 10),
                children: vec![4],
                name: None,
            },
            ChainNode {
                facts: mk_facts(K_NAME, 6, 7),
                children: Vec::new(),
                name: Some("early"),
            },
            ChainNode {
                facts: mk_facts(K_BLOCK, 35, 75),
                children: vec![6, 7],
                name: None,
            },
            ChainNode {
                facts: mk_facts(K_EXPR, 40, 45),
                children: vec![8],
                name: None,
            },
            ChainNode {
                facts: mk_facts(K_EXPR, 50, 55),
                children: Vec::new(),
                name: None,
            },
            ChainNode {
                facts: mk_facts(K_NAME, 41, 42),
                children: Vec::new(),
                name: Some("late"),
            },
        ],
    };
    let starts = eval_single_root_starts(
        build_r5_04_nested_collector_plan(K_MODULE, K_BLOCK, K_EXPR, K_NAME),
        &nested_tree,
        80,
    );
    assert_eq!(
        starts,
        vec![40],
        "R5.04: nested CollectLast replay must preserve inner snapshot anc_pool evidence into outer collector"
    );
}

fn build_r5_08_repeated_root_plan(k_block: u16) -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(k_block)],
                tests: Vec::new(),
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: vec![MatchCondition {
                left: MatchValue::AncestorCount(Count(0), vec![KindBits(k_block)]),
                comparison: Comparison::AtLeast,
                right: MatchValue::Number(Integer::from(1_i64)),
            }],
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    }
}

#[test]
fn r5_08_repeated_root_depth_2000_ancestor_init_is_linear() {
    const K_BLOCK: u16 = 3;
    const DEPTH: usize = 2_000;

    let prog = compiler::factory::new(Off)
        .compile_with_capabilities(
            &[],
            default_test_caps(),
            &[build_r5_08_repeated_root_plan(K_BLOCK)],
        )
        .expect("compile repeated-root anc_count plan");

    let mut nodes = Vec::with_capacity(DEPTH);
    for depth_idx in 0..DEPTH {
        let pos = u32::try_from(depth_idx).unwrap_or(0);
        let ch = if depth_idx + 1 < DEPTH {
            vec![depth_idx + 1]
        } else {
            Vec::new()
        };
        nodes.push(ChainNode {
            facts: mk_facts(K_BLOCK, pos, 4_000),
            children: ch,
            name: None,
        });
    }
    let tree = ChainTree { nodes };
    let matcher = MatcherService::new(Off);
    let mut scratch = matcher.new_scratch();
    let mut session = super::super::super::MatcherSessionService::from((
        &matcher,
        &mut scratch,
        &tree,
        QuietMatcherObserver,
    ));
    let mut line_starts = Vec::new();
    let mut extra_ancestors = Vec::new();
    let mut hits = crate::direct_match::schema::hit_slab::HitSlab::new();
    let src = vec![b'x'; 4_000];
    let mut base_anc: Vec<AncestorFrame<usize>> = Vec::with_capacity(DEPTH);
    let mut base_counts: Vec<u32> = vec![0; usize::from(K_BLOCK) + 1];

    for node_id in 0..DEPTH {
        let mut step = NodeStep {
            source: SourceBytes(&src),
            line_starts: &mut line_starts,
            base_ancestors: &base_anc,
            base_anc_counts: &base_counts,
            extra_ancestors: &mut extra_ancestors,
            line_tokens: &[],
        };
        session.begin_node(node_id, RootTokenCache::Direct);
        let mut target = MatchTarget {
            step: &mut step,
            hits: &mut hits,
        };
        session
            .match_root(
                &mut target,
                ClauseId(0),
                node_id,
                tree.node(node_id),
                &prog.body.clauses[0],
            )
            .expect("match_root succeeds");
        base_anc.push(AncestorFrame {
            node: node_id,
            kind: KindBits(K_BLOCK),
        });
        base_counts[usize::from(K_BLOCK)] += 1;
    }

    assert_eq!(
        session.state.anc_init_steps,
        u64::try_from(DEPTH).unwrap_or(0),
        "R5.08: repeated-root depth-2,000 ancestor init must be O(D) (= {DEPTH}), NOT Theta(D^2)"
    );
    let eval_svc = evaluator::factory::new(
        crate::direct_match::concepts::flow_reachability::factory::new(Off),
        Off,
    );
    let eval_session = make_eval_session(&eval_svc, &tree);
    let emitted = eval_session
        .evaluate(
            &prog,
            FileContext::from("r5_08.py"),
            SourceBytes(&src),
            &mut hits,
        )
        .expect("evaluate succeeds");
    assert_eq!(
        emitted.len(),
        DEPTH - 1,
        "all 1,999 nested blocks (except outermost depth 0) must match ancestor_count >= 1"
    );
}

#[test]
fn r5_12_anc_count_underflow_and_missing_restore_fail_loudly() {
    const K_BLOCK: u16 = 3;
    let queries = [AncCountQuery {
        slot: Count(0),
        kinds: Box::new([KindBits(K_BLOCK)]),
    }];
    let mut zero_counts = vec![0_u32];
    assert_eq!(
        cache::anc_counts_sub_kind(&mut zero_counts, &queries, KindBits(K_BLOCK)),
        Err(WalkError::Library),
        "R5.12: underflowing anc_counts_sub_kind must return Err(WalkError::Library)"
    );
    let mut state: super::super::super::super::types::MatcherState<usize> = cache::new_state();
    state.anc_query_counts = vec![0_u32];
    assert_eq!(
        state.restore_anc_counts(Count(0)),
        Err(WalkError::Library),
        "R5.12: missing restoration slice in restore_anc_counts must return Err(WalkError::Library)"
    );
}
