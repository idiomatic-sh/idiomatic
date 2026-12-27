//! R4.08 proofs for O(D) incremental ancestor counts, O(1) failed-combo `anc_pool` truncation,
//! and loud `WalkError::Library` on missing `AncCountQuery` evidence.

use super::super::super::super::interface::{
    MatcherServicePort as _, MatcherSessionServicePort as _,
};
use super::super::super::super::types::{MatchTarget, NodeStep, RootTokenCache};
use super::super::super::MatcherService;
use super::{
    ChainNode, ChainTree, build_depth_chain_plan, build_depth_chain_tree, default_test_caps,
    make_eval_session, mk_facts,
};
use crate::direct_match::concepts::compiler;
use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use crate::direct_match::concepts::evaluator;
use crate::direct_match::concepts::evaluator::interface::EvaluatorSessionServicePort as _;
use crate::direct_match::schema::{ClauseId, FileContext, QuietMatcherObserver, SourceBytes};
use instrumentation::Off;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort as _;
use ryo_language::{Count, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchCondition, MatchElement, MatchExtent, MatchPlan, MatchProperty, MatchValue, Navigation,
    Seal, StructuralEdge, StructuralMatch, StructuralTest,
};
use ryo_relations::cells::types::Integer;

fn build_failing_combo_plan(
    k_module: u16,
    k_alias: u16,
    k_block: u16,
    k_name: u16,
    k_reject: u16,
) -> MatchPlan {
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
                    StructuralEdge {
                        navigation: Navigation::Descendant,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Equal {
                            sibling: Count(2),
                            owner: Count(1),
                            property: MatchProperty::Fact(SyntaxProperty::StaticName),
                        },
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(k_reject)],
                            tests: vec![StructuralTest::Join {
                                other_slot: Count(1),
                                other_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
                                self_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
                                comparison: Comparison::Equal,
                            }],
                            edges: Vec::new(),
                            capture: CaptureMode::KeyOnly(Count(2)),
                        },
                    },
                ],
                capture: CaptureMode::Local,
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

fn build_failing_combo_tree(
    k_module: u16,
    k_alias: u16,
    k_block: u16,
    k_name: u16,
    pair_count: usize,
) -> ChainTree {
    let mut nodes = vec![
        ChainNode {
            facts: mk_facts(k_module, 0, 2_000),
            children: Vec::new(),
            name: None,
        },
        ChainNode {
            facts: mk_facts(k_block, 500, 1_500),
            children: Vec::new(),
            name: None,
        },
    ];
    let mut mod_children = Vec::with_capacity(pair_count + 1);
    for idx in 0..pair_count {
        let pos = u32::try_from(idx).unwrap_or(0);
        mod_children.push(nodes.len());
        nodes.push(ChainNode {
            facts: mk_facts(k_alias, pos, pos + 1),
            children: Vec::new(),
            name: Some("x"),
        });
    }
    mod_children.push(1);
    let mut block_children = Vec::with_capacity(pair_count);
    for idx in 0..pair_count {
        let pos = 500 + u32::try_from(idx).unwrap_or(0);
        block_children.push(nodes.len());
        nodes.push(ChainNode {
            facts: mk_facts(k_name, pos, pos + 1),
            children: Vec::new(),
            name: Some("x"),
        });
    }
    nodes[0].children = mod_children;
    nodes[1].children = block_children;
    ChainTree { nodes }
}

#[test]
fn r4_08_n_by_n_failing_combinations_keep_anc_pool_o_1_bounded() {
    // Codex R4.08 counterexample:
    // - N=100 aliases sharing key "x"
    // - N=100 descendant names sharing key "x" with `ancestor_count(n, K_BLOCK) >= 1`
    // - A later keyed descendant edge (`K_REJECT`) that rejects EVERY combination -> 0 hits!
    // Without `anc_pool` truncation on candidate unwind, anc_pool_peak would be 100 * 100 = 10,000!
    // With watermark truncation, anc_pool_peak MUST stay <= 16 (O(1) bounded)!
    const K_MODULE: u16 = 1;
    const K_ALIAS: u16 = 2;
    const K_BLOCK: u16 = 3;
    const K_NAME: u16 = 4;
    const K_REJECT: u16 = 5;
    const PAIR_COUNT: usize = 100;

    let plan = build_failing_combo_plan(K_MODULE, K_ALIAS, K_BLOCK, K_NAME, K_REJECT);
    let prog = compiler::factory::new(Off)
        .compile_with_capabilities(&[], default_test_caps(), &[plan])
        .expect("compile N*N failing-combo plan");

    let tree = build_failing_combo_tree(K_MODULE, K_ALIAS, K_BLOCK, K_NAME, PAIR_COUNT);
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
    let src = vec![b'x'; 2_000];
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
        hits.is_empty() == ryo_language::Flag::Raised,
        "missing K_REJECT must reject all 10,000 alias*name combinations"
    );
    assert!(
        session.state.anc_pool_peak <= 16,
        "R4.08: N*N failing combinations must keep anc_pool_peak O(1) (<= 16, NOT 10,000!), got {}",
        session.state.anc_pool_peak
    );
    assert_eq!(
        session.state.anc_pool.len(),
        0,
        "anc_pool must be completely empty after run_vm"
    );
}

#[test]
fn r4_08_depth_2000_ancestor_work_is_linear_and_missing_evidence_fails_loudly() {
    const K_MODULE: u16 = 1;
    const K_ALIAS: u16 = 2;
    const K_BLOCK: u16 = 3;
    const K_DELETE: u16 = 4;
    const K_NAME: u16 = 5;
    const DEPTH: usize = 2_000;

    let plan = build_depth_chain_plan(K_MODULE, K_ALIAS, K_BLOCK, K_DELETE, K_NAME);
    let prog = compiler::factory::new(Off)
        .compile_with_capabilities(&[], default_test_caps(), &[plan])
        .expect("compile depth-2000 plan");

    let tree = build_depth_chain_tree(K_MODULE, K_ALIAS, K_BLOCK, K_DELETE, K_NAME, DEPTH);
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

    // R4.08: With O(1) incremental `cand_anc_counts` and `DescAncDepth::Bounded(1)` for `parent delete`,
    // total `anc_pool` parent links walked across ALL 2,000 depths must be <= 2,500 (O(D), NOT 2,000,000 = Theta(D^2)!)
    assert!(
        session.state.desc_index.anc_walk_steps <= 2_500,
        "R4.08: depth-2,000 ancestor walk steps must be O(D) (<= 2,500, NOT Theta(D^2)), got {}",
        session.state.desc_index.anc_walk_steps
    );
    assert!(
        session.state.anc_pool_peak <= 16,
        "R4.08: streaming emit must unwind anc_pool after each candidate (<= 16), got {}",
        session.state.anc_pool_peak
    );
    assert_eq!(hits.len(), DEPTH / 2);

    // R4.08: Stripping `anc_counts` from a hit must fail LOUDLY with `Err(WalkError::Library)`
    // in evaluator instead of silently substituting `0`!
    let first_hdr = hits.headers()[0];
    let first_bindings = hits.bindings_of(first_hdr).expect("first bindings");
    let mut corrupted = crate::direct_match::schema::hit_slab::HitSlab::new();
    corrupted
        .push_raw(first_hdr.clause, first_bindings, &[])
        .expect("push corrupted hit");
    let eval_svc = evaluator::factory::new(
        crate::direct_match::concepts::flow_reachability::factory::new(Off),
        Off,
    );
    let eval_session = make_eval_session(&eval_svc, &tree);
    let err = eval_session
        .evaluate(
            &prog,
            FileContext::from("corrupted.py"),
            SourceBytes(&src),
            &mut corrupted,
        )
        .expect_err("missing AncCountQuery evidence must fail loudly");
    assert_eq!(
        err,
        WalkError::Library,
        "R4.08: missing AncCountQuery evidence must return Err(WalkError::Library), NOT silently default to 0"
    );
}
