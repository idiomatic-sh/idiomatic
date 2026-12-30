//! Executable Round-6 Codex proofs for R6.11 (equal-start owners, reverse siblings, stop resolution + same-span stops),
//! R6.12 (output-sensitive nonmonotonic broad-range first/last), R6.14 (`rewind_scratch_vec` capacity cap),
//! and R6.15 (release-safe `unpin_slot` corruption checks).

use super::super::super::super::constants::SCRATCH_RETAIN_CAP;
use super::super::super::super::interface::{
    MatcherServicePort as _, MatcherSessionServicePort as _,
};
use super::super::super::super::schema::{BuildDepth, DescDfsStep, StopScopeKey};
use super::super::super::super::service::{MatcherService, MatcherSessionService};
use super::super::super::super::types::{
    BuildScratchMarks, MatcherState, NodeStep, RootTokenCache, VmMatchTarget,
};
use super::super::fixtures::{self, ChainNode, ChainNodeId, ChainTree};
use crate::direct_match::concepts::compiler;
use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use crate::direct_match::concepts::vm_ir::schema::{ClauseId, EdgeId, SourceBytes};
use crate::direct_walk::schema::AncestorFrame;
use instrumentation::Off;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort as _;
use ryo_language::{Count, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchElement, MatchExtent, MatchPlan, MatchProperty, Navigation, Seal, StructuralEdge,
    StructuralMatch, StructuralTest,
};

const K_MOD: u16 = 1;
const K_BLOCK: u16 = 2;
const K_ALIAS: u16 = 3;
const K_NAME: u16 = 4;
const K_STOP: u16 = 5;

fn build_r6_11_plan(with_stop: bool) -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(K_BLOCK)],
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
                            kinds: vec![KindBits(K_ALIAS)],
                            tests: Vec::new(),
                            edges: Vec::new(),
                            capture: CaptureMode::Project,
                        },
                    },
                    StructuralEdge {
                        navigation: Navigation::Descendant,
                        through: if with_stop {
                            EdgePath::Outside(vec![KindBits(K_STOP)])
                        } else {
                            EdgePath::Direct
                        },
                        seal: Seal::Exists,
                        key: EdgeKey::Equal {
                            sibling: Count(1),
                            owner: Count(0),
                            property: MatchProperty::Fact(SyntaxProperty::StaticName),
                        },
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(K_NAME)],
                            tests: vec![StructuralTest::Join {
                                other_slot: Count(0),
                                other_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
                                self_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
                                comparison: Comparison::Equal,
                            }],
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

#[test]
fn r6_11_equal_start_owners_and_stop_resolution_are_linear() {
    const DEPTH: usize = 1_000;
    let mut eq_nodes = Vec::with_capacity(DEPTH * 3);
    let mut eq_roots = Vec::with_capacity(DEPTH);
    let mut cur_anc = Vec::with_capacity(DEPTH);
    for level in 0..DEPTH {
        let block_id = eq_nodes.len();
        let alias_id = block_id + 1;
        let name_id = block_id + 2;
        let mut ch = vec![alias_id, name_id];
        if level + 1 < DEPTH {
            ch.push(block_id + 3);
        }
        eq_nodes.push(ChainNode {
            facts: fixtures::mk_facts(K_BLOCK, 0, 5_000),
            children: ch,
            name: None,
        });
        eq_nodes.push(ChainNode {
            facts: fixtures::mk_facts(K_ALIAS, 0, 1),
            children: Vec::new(),
            name: Some("y"),
        });
        eq_nodes.push(ChainNode {
            facts: fixtures::mk_facts(K_NAME, 10, 11),
            children: Vec::new(),
            name: Some("x"),
        });
        eq_roots.push((block_id, cur_anc.clone()));
        cur_anc.push(AncestorFrame {
            node: block_id,
            kind: KindBits(K_BLOCK),
        });
    }
    let eq_m = fixtures::eval_roots_with_ancestors(
        build_r6_11_plan(true),
        &ChainTree { nodes: eq_nodes },
        &eq_roots,
        5_000,
    );
    assert!(
        eq_m.owner_lookup_steps <= u64::try_from(DEPTH * 3).unwrap_or(0),
        "R6.11: equal-start owner lookup must be O(D) (<= 3,000, got {})",
        eq_m.owner_lookup_steps
    );
    assert!(
        eq_m.stop_resolve_steps <= u64::try_from(DEPTH * 3).unwrap_or(0),
        "R6.11: nested non-stop stop resolution must be O(D) (<= 3,000, got {})",
        eq_m.stop_resolve_steps
    );
}

#[test]
fn r6_11_reverse_siblings_are_linear() {
    let run_rev_siblings = |count: usize| {
        let mut rev_nodes = vec![ChainNode {
            facts: fixtures::mk_facts(K_MOD, 0, 50_000),
            children: Vec::with_capacity(count),
            name: None,
        }];
        let mut sib_ids = Vec::with_capacity(count);
        for idx in 0..count {
            let block_id = rev_nodes.len();
            let alias_id = block_id + 1;
            let name_id = block_id + 2;
            let base = u32::try_from(idx * 10 + 1).unwrap_or(1);
            rev_nodes[0].children.push(block_id);
            sib_ids.push(block_id);
            rev_nodes.push(ChainNode {
                facts: fixtures::mk_facts(K_BLOCK, base, base + 8),
                children: vec![alias_id, name_id],
                name: None,
            });
            rev_nodes.push(ChainNode {
                facts: fixtures::mk_facts(K_ALIAS, base + 1, base + 2),
                children: Vec::new(),
                name: Some("y"),
            });
            rev_nodes.push(ChainNode {
                facts: fixtures::mk_facts(K_NAME, base + 3, base + 4),
                children: Vec::new(),
                name: Some("x"),
            });
        }
        let mod_anc = vec![AncestorFrame {
            node: 0,
            kind: KindBits(K_MOD),
        }];
        let rev_roots: Vec<(usize, Vec<AncestorFrame<usize>>)> = sib_ids
            .into_iter()
            .rev()
            .map(|id| (id, mod_anc.clone()))
            .collect();
        fixtures::eval_roots_with_ancestors(
            build_r6_11_plan(false),
            &ChainTree { nodes: rev_nodes },
            &rev_roots,
            50_000,
        )
        .shard_register_steps
    };
    let rev_500 = run_rev_siblings(500);
    let rev_1000 = run_rev_siblings(1_000);
    assert!(
        rev_1000 <= 6_000 && rev_1000 <= rev_500 * 2 + 16,
        "R6.11: reverse-ordered sibling shard registration must be O(N) (N=500 -> {rev_500}, N=1000 -> {rev_1000})"
    );
}

#[test]
fn r6_11_distinct_same_span_stops_produce_distinct_scopes() {
    let same_span_stops = ChainTree {
        nodes: vec![
            ChainNode {
                facts: fixtures::mk_facts(K_STOP, 0, 50),
                children: vec![1, 5],
                name: None,
            },
            ChainNode {
                facts: fixtures::mk_facts(K_STOP, 0, 50),
                children: vec![2],
                name: None,
            },
            ChainNode {
                facts: fixtures::mk_facts(K_BLOCK, 1, 20),
                children: vec![3, 4],
                name: None,
            },
            ChainNode {
                facts: fixtures::mk_facts(K_ALIAS, 2, 3),
                children: Vec::new(),
                name: Some("x"),
            },
            ChainNode {
                facts: fixtures::mk_facts(K_NAME, 4, 5),
                children: Vec::new(),
                name: Some("x"),
            },
            ChainNode {
                facts: fixtures::mk_facts(K_BLOCK, 25, 45),
                children: vec![6],
                name: None,
            },
            ChainNode {
                facts: fixtures::mk_facts(K_ALIAS, 26, 27),
                children: Vec::new(),
                name: Some("x"),
            },
        ],
    };
    let prog = compiler::factory::new(Off)
        .compile_with_capabilities(
            &[],
            fixtures::default_test_caps(),
            &[build_r6_11_plan(true)],
        )
        .expect("compile same-span stop plan");
    let matcher = MatcherService::new(Off);
    let mut scratch = matcher.new_scratch();
    let mut session = MatcherSessionService::from((&matcher, &mut scratch, &same_span_stops));
    let src = vec![b'x'; 64];
    let mut line_starts = Vec::new();
    let mut extra_ancestors = Vec::new();
    let mut inner_hits = fixtures::empty_hits();
    let inner_anc = [
        AncestorFrame {
            node: ChainNodeId(0),
            kind: KindBits(K_STOP),
        },
        AncestorFrame {
            node: ChainNodeId(1),
            kind: KindBits(K_STOP),
        },
    ];
    let mut inner_step = NodeStep {
        source: SourceBytes(&src),
        line_starts: &mut line_starts,
        base_ancestors: &inner_anc,
        base_anc_counts: &[],
        extra_ancestors: &mut extra_ancestors,
        line_tokens: &[],
    };
    session.begin_node(ChainNodeId(2), RootTokenCache::Direct);
    let mut inner_target = VmMatchTarget {
        step: &mut inner_step,
        hits: &mut inner_hits,
    };
    session
        .match_root(
            &mut inner_target,
            ClauseId(0),
            ChainNodeId(2),
            same_span_stops.node(ChainNodeId(2)),
            &prog.body.clauses[0],
        )
        .expect("inner match_root succeeds");
    let mut outer_hits = fixtures::empty_hits();
    let outer_anc = [AncestorFrame {
        node: ChainNodeId(0),
        kind: KindBits(K_STOP),
    }];
    let mut outer_step = NodeStep {
        source: SourceBytes(&src),
        line_starts: &mut line_starts,
        base_ancestors: &outer_anc,
        base_anc_counts: &[],
        extra_ancestors: &mut extra_ancestors,
        line_tokens: &[],
    };
    session.begin_node(ChainNodeId(5), RootTokenCache::Direct);
    let mut outer_target = VmMatchTarget {
        step: &mut outer_step,
        hits: &mut outer_hits,
    };
    session
        .match_root(
            &mut outer_target,
            ClauseId(0),
            ChainNodeId(5),
            same_span_stops.node(ChainNodeId(5)),
            &prog.body.clauses[0],
        )
        .expect("outer match_root succeeds");
    let scopes: Vec<StopScopeKey> = session
        .state_for_test()
        .desc_index
        .slot_lookup
        .keys()
        .map(|key| key.scope)
        .collect();
    assert_eq!(
        scopes.len(),
        2,
        "R6.11: distinct same-span stop nodes must produce distinct StopScopeKey::InsideStop ids"
    );
    assert!(
        scopes
            .iter()
            .all(|scope| matches!(scope, StopScopeKey::InsideStop(_)))
    );
    assert_eq!(inner_hits.headers.len(), 1);
    assert_eq!(outer_hits.headers.len(), 0);
}

fn build_r6_12_plan(seal: Seal, keyed: bool) -> MatchPlan {
    const K_ROOT: u16 = 1;
    const K_ITEM_A: u16 = 2;
    const K_ITEM_B: u16 = 3;
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(K_ROOT)],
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
                            kinds: vec![KindBits(K_ITEM_A)],
                            tests: Vec::new(),
                            edges: Vec::new(),
                            capture: CaptureMode::Operand(Count(1)),
                        },
                    },
                    StructuralEdge {
                        navigation: Navigation::Descendant,
                        through: EdgePath::Direct,
                        seal,
                        key: if keyed {
                            EdgeKey::Equal {
                                sibling: Count(0),
                                owner: Count(1),
                                property: MatchProperty::Fact(SyntaxProperty::StaticName),
                            }
                        } else {
                            EdgeKey::Unkeyed
                        },
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(K_ITEM_B)],
                            tests: vec![
                                StructuralTest::Join {
                                    other_slot: Count(1),
                                    other_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
                                    self_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
                                    comparison: Comparison::Equal,
                                },
                                StructuralTest::Join {
                                    other_slot: Count(1),
                                    other_prop: MatchProperty::Start,
                                    self_prop: MatchProperty::Start,
                                    comparison: Comparison::Greater,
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

#[test]
fn r6_12_nonmonotonic_broad_range_first_and_last_are_output_sensitive() {
    const K_ROOT: u16 = 1;
    const K_ITEM_A: u16 = 2;
    const K_ITEM_B: u16 = 3;
    const COUNT: usize = 600;

    let mut nodes = vec![ChainNode {
        facts: fixtures::mk_facts(K_ROOT, 0, 10_000),
        children: Vec::with_capacity(COUNT * 2),
        name: None,
    }];
    for idx in 0..COUNT {
        let pos = u32::try_from(idx + 1).unwrap_or(1);
        let id = nodes.len();
        nodes[0].children.push(id);
        nodes.push(ChainNode {
            facts: fixtures::mk_facts(K_ITEM_A, pos, pos + 1),
            children: Vec::new(),
            name: Some("x"),
        });
    }
    for idx in (0..COUNT).rev() {
        let pos = 5_000 + u32::try_from(idx).unwrap_or(0);
        let id = nodes.len();
        nodes[0].children.push(id);
        nodes.push(ChainNode {
            facts: fixtures::mk_facts(K_ITEM_B, pos, pos + 1),
            children: Vec::new(),
            name: Some("x"),
        });
    }
    let tree = ChainTree { nodes };
    let roots = [(0, Vec::new())];

    for (seal, expected_start) in [
        (Seal::First, 5_000 + u32::try_from(COUNT - 1).unwrap_or(0)),
        (Seal::Last, 5_000_u32),
    ] {
        let unkeyed = fixtures::eval_roots_with_ancestors(
            build_r6_12_plan(seal, false),
            &tree,
            &roots,
            10_000,
        )
        .starts;
        let keyed_m = fixtures::eval_roots_with_ancestors(
            build_r6_12_plan(seal, true),
            &tree,
            &roots,
            10_000,
        );
        assert_eq!(unkeyed, vec![expected_start]);
        assert_eq!(keyed_m.starts, unkeyed);
        assert!(
            keyed_m.probe_work_steps <= u64::try_from(COUNT * 45).unwrap_or(0),
            "R6.12: repeated broad-range {seal:?} over nonmonotonic bucket must be O(N log N) (<= {}, got {}, NOT Theta(N^2) = 360,000!)",
            COUNT * 45,
            keyed_m.probe_work_steps
        );
    }
}

#[test]
fn r6_14_and_r6_15_stack_rewind_caps_oversized_capacity_and_unpin_fails_loudly() {
    let service = MatcherService::new(Off);
    let mut state: MatcherState<usize> = service.new_state_for_test();
    let huge = SCRATCH_RETAIN_CAP + 4_096;
    state
        .desc_index
        .build_dfs_stack
        .resize(huge, DescDfsStep::Leave);
    assert!(state.desc_index.build_dfs_stack.capacity() >= huge);
    service.release_build_scratch_for_test(
        &mut state.desc_index,
        BuildScratchMarks {
            dfs: Count(1),
            open: Count(0),
            abs_counts: Count(0),
            frame_abs: Count(0),
            links: Count(0),
            heads: Count(0),
        },
    );
    assert!(
        state.desc_index.build_dfs_stack.capacity() >= huge,
        "R6.14: inner-loop non-zero rewind must not thrash reallocations"
    );
    service.release_build_scratch_for_test(
        &mut state.desc_index,
        BuildScratchMarks {
            dfs: Count(0),
            open: Count(0),
            abs_counts: Count(0),
            frame_abs: Count(0),
            links: Count(0),
            heads: Count(0),
        },
    );
    assert!(
        state.desc_index.build_dfs_stack.capacity() <= SCRATCH_RETAIN_CAP,
        "R6.14: owning-boundary rewind(0) must cap retained capacity <= {SCRATCH_RETAIN_CAP}"
    );

    assert_eq!(
        service.unpin_slot_for_test(&mut state.desc_index, Count(0)),
        Err(WalkError::Library),
        "R6.15: missing slot must return Err(WalkError::Library)"
    );
    let alloc = service
        .alloc_root_shard_for_test(
            &mut state.desc_index,
            EdgeId(0),
            0,
            fixtures::mk_facts(1, 0, 10),
        )
        .expect("alloc_shard succeeds");
    assert_eq!(
        service.unpin_slot_for_test(&mut state.desc_index, alloc.dslot),
        Err(WalkError::Library),
        "R6.15: underflowing build_depth == 0 must return Err(WalkError::Library)"
    );
    state.desc_index.slots[alloc.dslot.0].build_depth = BuildDepth(1);
    state.desc_index.active_pinned = BuildDepth(0);
    assert_eq!(
        service.unpin_slot_for_test(&mut state.desc_index, alloc.dslot),
        Err(WalkError::Library),
        "R6.15: underflowing active_pinned == 0 must return Err(WalkError::Library)"
    );
}
