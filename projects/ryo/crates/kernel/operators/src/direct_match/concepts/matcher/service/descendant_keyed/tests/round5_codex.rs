//! Executable Round-5 Codex proofs for R5.03 (non-monotonic grammar preorder `first`/`last`)
//! and R5.07 (O(N) file-level per-`EdgeId` Euler-tour index across D=2,000 nested owners + stops).

use super::super::super::super::interface::{
    MatcherServicePort as _, MatcherSessionServicePort as _,
};
use super::super::super::super::types::{MatchTarget, NodeStep, RootTokenCache};
use super::super::super::MatcherService;
use super::{ChainNode, ChainTree, default_test_caps, make_eval_session, mk_facts};
use crate::direct_match::concepts::compiler;
use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use crate::direct_match::concepts::evaluator;
use crate::direct_match::concepts::evaluator::interface::EvaluatorSessionServicePort as _;
use crate::direct_match::schema::{ClauseId, FileContext, QuietMatcherObserver, SourceBytes};
use crate::direct_walk::schema::AncestorFrame;
use instrumentation::Off;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort as _;
use ryo_language::{Count, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchElement, MatchExtent, MatchPlan, MatchProperty, Navigation, Seal, StructuralEdge,
    StructuralMatch, StructuralTest,
};

pub(super) fn eval_single_root_starts(
    plan: MatchPlan,
    tree: &ChainTree,
    src_len: usize,
) -> Vec<u32> {
    let prog = compiler::factory::new(Off)
        .compile_with_capabilities(&[], default_test_caps(), &[plan])
        .expect("compile plan");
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
    let eval_svc = evaluator::factory::new(
        crate::direct_match::concepts::flow_reachability::factory::new(Off),
        Off,
    );
    let eval_session = make_eval_session(&eval_svc, tree);
    let emitted = eval_session
        .evaluate(
            &prog,
            FileContext::from("round5.py"),
            SourceBytes(&src),
            &mut hits,
        )
        .expect("evaluate succeeds");
    emitted.into_iter().map(|hit| hit.start.0).collect()
}

fn build_r5_03_order_plan(
    k_module: u16,
    k_alias: u16,
    k_name: u16,
    seal: Seal,
    keyed: bool,
    with_min_bound: bool,
) -> MatchPlan {
    let mut name_tests = vec![StructuralTest::Join {
        other_slot: Count(1),
        other_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
        self_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
        comparison: Comparison::Equal,
    }];
    if with_min_bound {
        name_tests.push(StructuralTest::Join {
            other_slot: Count(1),
            other_prop: MatchProperty::Start,
            self_prop: MatchProperty::Start,
            comparison: Comparison::Greater,
        });
    }
    let key = if keyed {
        EdgeKey::Equal {
            sibling: Count(0),
            owner: Count(1),
            property: MatchProperty::Fact(SyntaxProperty::StaticName),
        }
    } else {
        EdgeKey::Unkeyed
    };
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
                            capture: CaptureMode::Operand(Count(1)),
                        },
                    },
                    StructuralEdge {
                        navigation: Navigation::Descendant,
                        through: EdgePath::Direct,
                        seal,
                        key,
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(k_name)],
                            tests: name_tests,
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
fn r5_03_non_monotonic_grammar_preorder_first_and_last_keyed_matches_unkeyed() {
    // Codex R5.03 counterexample:
    // Grammar preorder has two matching names named "x" with non-monotonic starts [20, 10].
    // Both keyed and unkeyed executions MUST select start=20 for `first` and start=10 for `last`,
    // both with and without span-bound pruning (`n.start > a.start`)!
    const K_MODULE: u16 = 1;
    const K_ALIAS: u16 = 2;
    const K_NAME: u16 = 3;

    let tree = ChainTree {
        nodes: vec![
            ChainNode {
                facts: mk_facts(K_MODULE, 0, 50),
                children: vec![1, 2, 3],
                name: None,
            },
            ChainNode {
                facts: mk_facts(K_ALIAS, 2, 3),
                children: Vec::new(),
                name: Some("x"),
            },
            ChainNode {
                facts: mk_facts(K_NAME, 20, 21),
                children: Vec::new(),
                name: Some("x"),
            },
            ChainNode {
                facts: mk_facts(K_NAME, 10, 11),
                children: Vec::new(),
                name: Some("x"),
            },
        ],
    };

    for with_min_bound in [false, true] {
        let first_unkeyed = eval_single_root_starts(
            build_r5_03_order_plan(
                K_MODULE,
                K_ALIAS,
                K_NAME,
                Seal::First,
                false,
                with_min_bound,
            ),
            &tree,
            64,
        );
        let first_keyed = eval_single_root_starts(
            build_r5_03_order_plan(K_MODULE, K_ALIAS, K_NAME, Seal::First, true, with_min_bound),
            &tree,
            64,
        );
        assert_eq!(first_unkeyed, vec![20]);
        assert_eq!(
            first_keyed, first_unkeyed,
            "R5.03: keyed `first` must match unkeyed grammar preorder (start=20, NOT start=10)"
        );

        let last_unkeyed = eval_single_root_starts(
            build_r5_03_order_plan(K_MODULE, K_ALIAS, K_NAME, Seal::Last, false, with_min_bound),
            &tree,
            64,
        );
        let last_keyed = eval_single_root_starts(
            build_r5_03_order_plan(K_MODULE, K_ALIAS, K_NAME, Seal::Last, true, with_min_bound),
            &tree,
            64,
        );
        assert_eq!(last_unkeyed, vec![10]);
        assert_eq!(
            last_keyed, last_unkeyed,
            "R5.03: keyed `last` must match unkeyed grammar preorder (start=10, NOT start=20)"
        );
    }
}

fn build_r5_07_nested_owner_plan(k_block: u16, k_alias: u16, k_name: u16) -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(k_block)],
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

fn build_depth_chain(
    depth: usize,
    k_block: u16,
    k_alias: u16,
    k_name: u16,
) -> (ChainTree, Vec<usize>) {
    let mut nodes: Vec<ChainNode> = Vec::with_capacity(depth * 3);
    let mut block_ids = Vec::with_capacity(depth);
    for depth_idx in 0..depth {
        let block_id = nodes.len();
        block_ids.push(block_id);
        let pos = u32::try_from(depth_idx).unwrap_or(0);
        let mut ch = vec![block_id + 1, block_id + 2];
        if depth_idx + 1 < depth {
            ch.push(block_id + 3);
        }
        nodes.push(ChainNode {
            facts: mk_facts(k_block, pos, 10_000),
            children: ch,
            name: None,
        });
        nodes.push(ChainNode {
            facts: mk_facts(k_alias, pos, pos + 1),
            children: Vec::new(),
            name: Some("y"),
        });
        nodes.push(ChainNode {
            facts: mk_facts(k_name, pos + 2_500, pos + 2_501),
            children: Vec::new(),
            name: Some("x"),
        });
    }
    (ChainTree { nodes }, block_ids)
}

#[test]
fn r5_07_depth_2000_nested_owners_share_one_o_n_file_level_descendant_index() {
    const K_BLOCK: u16 = 1;
    const K_ALIAS: u16 = 2;
    const K_NAME: u16 = 3;
    const DEPTH: usize = 2_000;

    let prog = compiler::factory::new(Off)
        .compile_with_capabilities(
            &[],
            default_test_caps(),
            &[build_r5_07_nested_owner_plan(K_BLOCK, K_ALIAS, K_NAME)],
        )
        .expect("compile nested owner plan");

    let (tree, block_ids) = build_depth_chain(DEPTH, K_BLOCK, K_ALIAS, K_NAME);
    let matcher = MatcherService::new(Off);
    let mut scratch = matcher.new_scratch();
    let mut session = super::super::super::MatcherSessionService::from((
        &matcher,
        &mut scratch,
        &tree,
        QuietMatcherObserver,
    ));
    let (mut line_starts, mut extra_ancestors, mut hits) = (
        Vec::new(),
        Vec::new(),
        crate::direct_match::schema::hit_slab::HitSlab::new(),
    );
    let src = vec![b'x'; 10_000];
    let mut base_anc: Vec<AncestorFrame<usize>> = Vec::with_capacity(DEPTH);
    for &block_id in &block_ids {
        let mut step = NodeStep {
            source: SourceBytes(&src),
            line_starts: &mut line_starts,
            base_ancestors: &base_anc,
            base_anc_counts: &[],
            extra_ancestors: &mut extra_ancestors,
            line_tokens: &[],
        };
        session.begin_node(block_id, RootTokenCache::Direct);
        let mut target = MatchTarget {
            step: &mut step,
            hits: &mut hits,
        };
        session
            .match_root(
                &mut target,
                ClauseId(0),
                block_id,
                tree.node(block_id),
                &prog.body.clauses[0],
            )
            .expect("match_root succeeds");
        base_anc.push(AncestorFrame {
            node: block_id,
            kind: KindBits(K_BLOCK),
        });
    }

    assert_eq!(hits.is_empty(), ryo_language::Flag::Raised);
    assert_eq!(
        (
            session.state.desc_index.slots.len(),
            session.state.desc_index.next_gen
        ),
        (1, 1),
        "R5.07: all 2,000 nested owners must share ONE file-level slot built ONCE"
    );
    let total_stored_cands: usize = session
        .state
        .desc_index
        .slots
        .iter()
        .map(|slot| slot.cands.len())
        .sum();
    assert_eq!(
        total_stored_cands, DEPTH,
        "R5.07: total stored candidates must be O(N) ({DEPTH}), NOT Theta(D^2) (2,001,000)"
    );
}

fn build_r5_07_outside_stops_plan(k_func: u16, k_alias: u16, k_name: u16) -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(k_func)],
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
                            capture: CaptureMode::Operand(Count(1)),
                        },
                    },
                    StructuralEdge {
                        navigation: Navigation::Descendant,
                        through: EdgePath::Outside(vec![KindBits(k_func)]),
                        seal: Seal::Exists,
                        key: EdgeKey::Equal {
                            sibling: Count(0),
                            owner: Count(1),
                            property: MatchProperty::Fact(SyntaxProperty::StaticName),
                        },
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(k_name)],
                            tests: vec![StructuralTest::Join {
                                other_slot: Count(1),
                                other_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
                                self_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
                                comparison: Comparison::Equal,
                            }],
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

fn build_r5_07_outside_stops_tree(k_func: u16, k_alias: u16, k_name: u16) -> ChainTree {
    ChainTree {
        nodes: vec![
            ChainNode {
                facts: mk_facts(k_func, 0, 50),
                children: vec![1, 2, 5],
                name: None,
            },
            ChainNode {
                facts: mk_facts(k_alias, 1, 2),
                children: Vec::new(),
                name: Some("x"),
            },
            ChainNode {
                facts: mk_facts(k_func, 10, 25),
                children: vec![3, 4],
                name: None,
            },
            ChainNode {
                facts: mk_facts(k_alias, 11, 12),
                children: Vec::new(),
                name: Some("x"),
            },
            ChainNode {
                facts: mk_facts(k_name, 15, 16),
                children: Vec::new(),
                name: Some("x"),
            },
            ChainNode {
                facts: mk_facts(k_name, 30, 31),
                children: Vec::new(),
                name: Some("x"),
            },
        ],
    }
}

#[test]
fn r5_07_file_level_euler_index_honors_outside_stops_across_nested_owners() {
    const K_FUNC: u16 = 1;
    const K_ALIAS: u16 = 2;
    const K_NAME: u16 = 3;

    let prog = compiler::factory::new(Off)
        .compile_with_capabilities(
            &[],
            default_test_caps(),
            &[build_r5_07_outside_stops_plan(K_FUNC, K_ALIAS, K_NAME)],
        )
        .expect("compile outside-stop plan");
    let tree = build_r5_07_outside_stops_tree(K_FUNC, K_ALIAS, K_NAME);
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
    let mut outer_hits = crate::direct_match::schema::hit_slab::HitSlab::new();
    let mut inner_hits = crate::direct_match::schema::hit_slab::HitSlab::new();
    let src = vec![b'x'; 64];

    let mut step_outer = NodeStep {
        source: SourceBytes(&src),
        line_starts: &mut line_starts,
        base_ancestors: &[],
        base_anc_counts: &[],
        extra_ancestors: &mut extra_ancestors,
        line_tokens: &[],
    };
    session.begin_node(0, RootTokenCache::Direct);
    let mut outer_target = MatchTarget {
        step: &mut step_outer,
        hits: &mut outer_hits,
    };
    session
        .match_root(
            &mut outer_target,
            ClauseId(0),
            0,
            tree.node(0),
            &prog.body.clauses[0],
        )
        .expect("outer match_root succeeds");

    let inner_base = [AncestorFrame {
        node: 0,
        kind: KindBits(K_FUNC),
    }];
    let mut step_inner = NodeStep {
        source: SourceBytes(&src),
        line_starts: &mut line_starts,
        base_ancestors: &inner_base,
        base_anc_counts: &[],
        extra_ancestors: &mut extra_ancestors,
        line_tokens: &[],
    };
    session.begin_node(2, RootTokenCache::Direct);
    let mut inner_target = MatchTarget {
        step: &mut step_inner,
        hits: &mut inner_hits,
    };
    session
        .match_root(
            &mut inner_target,
            ClauseId(0),
            2,
            tree.node(2),
            &prog.body.clauses[0],
        )
        .expect("inner match_root succeeds");

    assert_eq!(session.state.desc_index.next_gen, 1);
    assert_eq!(outer_hits.len(), 1);
    assert_eq!(
        outer_hits
            .bindings_of(outer_hits.headers()[0])
            .expect("outer")[1]
            .start
            .0,
        30
    );
    assert_eq!(inner_hits.len(), 1);
    assert_eq!(
        inner_hits
            .bindings_of(inner_hits.headers()[0])
            .expect("inner")[1]
            .start
            .0,
        15
    );
}
