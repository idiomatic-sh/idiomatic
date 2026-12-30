//! R4.08 proofs for O(D) incremental ancestor counts, O(1) failed-combo `anc_pool` truncation,
//! and loud `WalkError::Library` on missing `AncCountQuery` evidence.

use super::super::super::super::interface::{
    MatcherServicePort as _, MatcherSessionServicePort as _,
};
use super::super::super::super::service::{MatcherService, MatcherSessionService};
use super::super::super::super::types::{NodeStep, RootTokenCache, VmMatchTarget};
use super::super::fixtures::{self, ChainNode, ChainNodeId, ChainTree};
use crate::direct_match::concepts::compiler;
use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use crate::direct_match::concepts::evaluator;
use crate::direct_match::concepts::flow_reachability;
use crate::direct_match::concepts::vm_ir::schema::{ClauseId, SourceBytes};
use crate::direct_match::schema::FileContext;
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
            facts: fixtures::mk_facts(k_module, 0, 2_000),
            children: Vec::new(),
            name: None,
        },
        ChainNode {
            facts: fixtures::mk_facts(k_block, 500, 1_500),
            children: Vec::new(),
            name: None,
        },
    ];
    let mut mod_children = Vec::with_capacity(pair_count + 1);
    for idx in 0..pair_count {
        let pos = u32::try_from(idx).unwrap_or(0);
        mod_children.push(nodes.len());
        nodes.push(ChainNode {
            facts: fixtures::mk_facts(k_alias, pos, pos + 1),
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
            facts: fixtures::mk_facts(k_name, pos, pos + 1),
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
    const K_MODULE: u16 = 1;
    const K_ALIAS: u16 = 2;
    const K_BLOCK: u16 = 3;
    const K_NAME: u16 = 4;
    const K_REJECT: u16 = 5;
    const PAIR_COUNT: usize = 100;

    let plan = build_failing_combo_plan(K_MODULE, K_ALIAS, K_BLOCK, K_NAME, K_REJECT);
    let prog = compiler::factory::new(Off)
        .compile_with_capabilities(&[], fixtures::default_test_caps(), &[plan])
        .expect("compile N*N failing-combo plan");

    let tree = build_failing_combo_tree(K_MODULE, K_ALIAS, K_BLOCK, K_NAME, PAIR_COUNT);
    let matcher = MatcherService::new(Off);
    let mut scratch = matcher.new_scratch();
    let mut session = MatcherSessionService::from((&matcher, &mut scratch, &tree));
    let mut line_starts = Vec::new();
    let mut extra_ancestors = Vec::new();
    let mut hits = fixtures::empty_hits();
    let src = vec![b'x'; 2_000];
    let mut step = NodeStep {
        source: SourceBytes(&src),
        line_starts: &mut line_starts,
        base_ancestors: &[],
        base_anc_counts: &[],
        extra_ancestors: &mut extra_ancestors,
        line_tokens: &[],
    };
    session.begin_node(ChainNodeId(0), RootTokenCache::Direct);
    let mut target = VmMatchTarget {
        step: &mut step,
        hits: &mut hits,
    };
    session
        .match_root(
            &mut target,
            ClauseId(0),
            ChainNodeId(0),
            tree.node(ChainNodeId(0)),
            &prog.body.clauses[0],
        )
        .expect("match_root succeeds");

    assert!(
        hits.headers.is_empty(),
        "missing K_REJECT must reject all 10,000 alias*name combinations"
    );
    assert!(
        session.state_for_test().anc_pool_peak.0 <= 16,
        "R4.08: N*N failing combinations must keep anc_pool_peak O(1) (<= 16, NOT 10,000!), got {}",
        session.state_for_test().anc_pool_peak.0
    );
    assert_eq!(
        session.state_for_test().anc_pool.len(),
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

    let plan = fixtures::build_depth_chain_plan(K_MODULE, K_ALIAS, K_BLOCK, K_DELETE, K_NAME);
    let prog = compiler::factory::new(Off)
        .compile_with_capabilities(&[], fixtures::default_test_caps(), &[plan])
        .expect("compile depth-2000 plan");

    let tree =
        fixtures::build_depth_chain_tree(K_MODULE, K_ALIAS, K_BLOCK, K_DELETE, K_NAME, DEPTH);
    let matcher = MatcherService::new(Off);
    let mut scratch = matcher.new_scratch();
    let mut session = MatcherSessionService::from((&matcher, &mut scratch, &tree));
    let mut line_starts = Vec::new();
    let mut extra_ancestors = Vec::new();
    let mut hits = fixtures::empty_hits();
    let src = vec![b'x'; 4_000];
    let mut step = NodeStep {
        source: SourceBytes(&src),
        line_starts: &mut line_starts,
        base_ancestors: &[],
        base_anc_counts: &[],
        extra_ancestors: &mut extra_ancestors,
        line_tokens: &[],
    };
    session.begin_node(ChainNodeId(0), RootTokenCache::Direct);
    let mut target = VmMatchTarget {
        step: &mut step,
        hits: &mut hits,
    };
    session
        .match_root(
            &mut target,
            ClauseId(0),
            ChainNodeId(0),
            tree.node(ChainNodeId(0)),
            &prog.body.clauses[0],
        )
        .expect("match_root succeeds");

    assert!(
        session.state_for_test().desc_index.anc_walk_steps.0 <= 2_500,
        "R4.08: depth-2,000 ancestor walk steps must be O(D) (<= 2,500, NOT Theta(D^2)), got {}",
        session.state_for_test().desc_index.anc_walk_steps.0
    );
    assert!(
        session.state_for_test().anc_pool_peak.0 <= 16,
        "R4.08: streaming emit must unwind anc_pool after each candidate (<= 16), got {}",
        session.state_for_test().anc_pool_peak.0
    );
    assert_eq!(hits.headers.len(), DEPTH / 2);

    let first_hdr = hits.headers[0];
    let first_bindings = fixtures::bindings_of(&hits, first_hdr);
    let mut corrupted = fixtures::empty_hits();
    fixtures::push_raw(&mut corrupted, first_hdr.clause, first_bindings, &[]);
    let eval_svc = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let err = fixtures::eval_hits(
        &eval_svc,
        &tree,
        &prog,
        FileContext::from("corrupted.txt"),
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
