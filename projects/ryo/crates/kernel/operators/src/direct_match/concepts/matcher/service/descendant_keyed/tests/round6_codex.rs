//! Executable Round-6 Codex proofs for R6.04 (enclosing ancestors during nested key build),
//! R6.05 (structural shard membership vs overlapping/identical/zero-width siblings),
//! and R6.10 (linear built & retained candidates under nearest-first ancestor discovery).

use super::super::super::super::interface::{
    MatcherServicePort as _, MatcherSessionServicePort as _,
};
use super::super::super::super::types::{MatchTarget, NodeStep, RootTokenCache};
use super::super::super::MatcherService;
use super::{ChainNode, ChainTree, default_test_caps, make_eval_session, mk_facts};
use crate::direct_match::concepts::compiler;
use crate::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use crate::direct_match::concepts::decision_dag;
use crate::direct_match::concepts::decision_dag::interface::{
    DecisionDagInput, DecisionDagOutput, DecisionDagScratch, DecisionDagServicePort,
    DecisionDagSessionServicePort,
};
use crate::direct_match::concepts::evaluator;
use crate::direct_match::concepts::evaluator::interface::EvaluatorSessionServicePort as _;
use crate::direct_match::concepts::screener;
use crate::direct_match::concepts::screener::interface::{
    ScreenerServicePort, ScreenerTableSessionServicePort as _,
};
use crate::direct_match::concepts::screener::types::ScreenerScratch;
use crate::direct_match::schema::{FileContext, SourceBytes};
use crate::direct_walk::schema::AncestorFrame;
use instrumentation::Off;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort as _;
use ryo_language::{Count, FieldCode, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchCondition, MatchElement, MatchExtent, MatchPlan, MatchProperty, MatchValue, Navigation,
    Seal, StructuralEdge, StructuralMatch, StructuralTest,
};
use ryo_relations::cells::types::Integer;

pub(super) struct Round6Metrics {
    pub(super) starts: Vec<u32>,
    pub(super) total_built_cands: u64,
    pub(super) owner_lookup_steps: u64,
    pub(super) shard_register_steps: u64,
    pub(super) stop_resolve_steps: u64,
    pub(super) probe_work_steps: u64,
    pub(super) slots_len: usize,
    pub(super) retained_cands: usize,
}

fn make_screener_session<'a, S>(
    svc: &'a S,
    scratch: &'a mut ScreenerScratch,
    tree: &'a ChainTree,
) -> S::TableSession<'a, ChainTree>
where
    S: ScreenerServicePort,
{
    S::TableSession::from((svc, scratch, tree))
}

fn make_dag_session<'a, D>(
    svc: &'a D,
    scratch: &'a mut DecisionDagScratch,
    tree: &'a ChainTree,
) -> D::Session<'a, ChainTree>
where
    D: DecisionDagServicePort,
{
    D::Session::from((svc, scratch, tree))
}

struct RootDispatchCtx<'a> {
    prog: &'a crate::direct_match::schema::DirectProgram,
    tree: &'a ChainTree,
    active: screener::types::ActiveScreenView<'a>,
    src: &'a [u8],
}

fn dispatch_one_root<D>(
    dag_session: &mut D,
    matcher_session: &mut super::super::super::MatcherSessionService<
        '_,
        MatcherService<Off>,
        ChainTree,
    >,
    ctx: &RootDispatchCtx<'_>,
    root_id: usize,
    base_anc: &[AncestorFrame<usize>],
    hits: &mut crate::direct_match::schema::hit_slab::HitSlab<usize>,
) where
    D: DecisionDagSessionServicePort<usize>,
{
    let mut base_counts = vec![0_u32; 32];
    for frame in base_anc {
        let kidx = usize::from(u16::from(frame.kind));
        if kidx < base_counts.len() {
            base_counts[kidx] += 1;
        }
    }
    let root_facts = ctx.tree.node(root_id);
    let root_trie = ctx
        .prog
        .body
        .kind_tries
        .get(usize::from(u16::from(root_facts.kind)))
        .copied()
        .unwrap_or(crate::direct_match::concepts::vm_ir::schema::TRIE_EMPTY);
    let mut candidates = Vec::new();
    let mut resumes = Vec::new();
    let start = usize::try_from(root_facts.span.start.0).unwrap_or(0);
    let end = usize::try_from(root_facts.span.end.0).unwrap_or(0);
    let nbytes = ctx.src.get(start..end).unwrap_or(&[]);
    let dag_in = DecisionDagInput {
        program: ctx.prog,
        trie_id: root_trie,
        root: root_id,
        root_facts,
        source: SourceBytes(ctx.src),
        nbytes: SourceBytes(nbytes),
        ancestors: base_anc,
        active_guards: 0,
    };
    let dag_out = DecisionDagOutput {
        candidates: &mut candidates,
        resumes: &mut resumes,
        hits,
    };
    dag_session
        .dispatch(ctx.active, dag_in, dag_out)
        .expect("dag dispatch succeeds");
    let mut line_starts = Vec::new();
    let mut extra_ancestors = Vec::new();
    let mut step = NodeStep {
        source: SourceBytes(ctx.src),
        line_starts: &mut line_starts,
        base_ancestors: base_anc,
        base_anc_counts: &base_counts,
        extra_ancestors: &mut extra_ancestors,
        line_tokens: &[],
    };
    matcher_session.begin_node(root_id, RootTokenCache::Direct);
    let mut target = MatchTarget {
        step: &mut step,
        hits,
    };
    for &cid in &candidates {
        matcher_session
            .match_root(
                &mut target,
                cid,
                root_id,
                root_facts,
                &ctx.prog.body.clauses[cid.0],
            )
            .expect("match_root succeeds");
    }
    for resume in &resumes {
        matcher_session
            .match_root_resume(
                &mut target,
                ctx.prog,
                resume,
                root_id,
                root_facts,
                &ctx.prog.body.clauses[resume.cid.0],
            )
            .expect("match_root_resume succeeds");
    }
}

pub(super) fn eval_roots_with_ancestors(
    plan: MatchPlan,
    tree: &ChainTree,
    roots_and_ancs: &[(usize, Vec<AncestorFrame<usize>>)],
    src_len: usize,
) -> Round6Metrics {
    let prog = compiler::factory::new(Off)
        .compile_with_capabilities(&[], default_test_caps(), &[plan])
        .expect("compile plan");
    let eval_for_screen = evaluator::factory::new(
        crate::direct_match::concepts::flow_reachability::factory::new(Off),
        Off,
    );
    let screener_svc = screener::factory::new(eval_for_screen, Off);
    let mut screen_scratch = screener_svc.new_scratch();
    let dag_svc = decision_dag::factory::new(Off);
    let mut dag_scratch = dag_svc.new_scratch();
    let matcher = MatcherService::new(Off);
    let mut scratch = matcher.new_scratch();
    let mut session =
        super::super::super::MatcherSessionService::from((&matcher, &mut scratch, tree));
    let mut hits = crate::direct_match::schema::hit_slab::HitSlab::new();
    let src = vec![b'x'; src_len];
    let _admitted = screener_svc.screen_file(
        &mut screen_scratch,
        &prog,
        FileContext::from("r6.py"),
        SourceBytes(&src),
    );
    {
        let mut table_sess = make_screener_session(&screener_svc, &mut screen_scratch, tree);
        let _tok_plan = table_sess.prepare_tables(&prog, SourceBytes(&src));
    }
    let active = screener_svc.active_view(&screen_scratch);
    let mut dag_session = make_dag_session(&dag_svc, &mut dag_scratch, tree);
    let ctx = RootDispatchCtx {
        prog: &prog,
        tree,
        active,
        src: &src,
    };
    for (root_id, base_anc) in roots_and_ancs {
        dispatch_one_root(
            &mut dag_session,
            &mut session,
            &ctx,
            *root_id,
            base_anc,
            &mut hits,
        );
    }
    let total_built_cands = session.core.state.desc_index.total_built_cands;
    let owner_lookup_steps = session.core.state.desc_index.owner_lookup_steps;
    let shard_register_steps = session.core.state.desc_index.shard_register_steps;
    let stop_resolve_steps = session.core.state.desc_index.stop_resolve_steps;
    let probe_work_steps = session.core.state.desc_index.probe_work_steps;
    let slots_len = session.core.state.desc_index.slots.len();
    let retained_cands: usize = session
        .core
        .state
        .desc_index
        .slots
        .iter()
        .map(|slot| slot.cands.len())
        .sum();
    let eval_svc = evaluator::factory::new(
        crate::direct_match::concepts::flow_reachability::factory::new(Off),
        Off,
    );
    let eval_session = make_eval_session(&eval_svc, tree);
    let emitted = eval_session
        .evaluate(
            &prog,
            FileContext::from("r6.py"),
            SourceBytes(&src),
            &mut hits,
        )
        .expect("evaluate succeeds");
    let starts = emitted.into_iter().map(|hit| hit.start.0).collect();
    Round6Metrics {
        starts,
        total_built_cands,
        owner_lookup_steps,
        shard_register_steps,
        stop_resolve_steps,
        probe_work_steps,
        slots_len,
        retained_cands,
    }
}

fn mk_field_facts(
    kind: u16,
    field: u16,
    start: u32,
    end: u32,
) -> ryo_language::walk::concepts::syntax_tree::schema::NodeFacts {
    let mut facts = mk_facts(kind, start, end);
    facts.field = FieldCode(field);
    facts
}

fn build_r6_04_delete_target() -> StructuralMatch {
    const K_MODULE: u16 = 1;
    const K_DELETE: u16 = 5;
    const K_NAME: u16 = 6;
    StructuralMatch {
        line_spatial: LineSpatialFilter::Any,
        element: MatchElement::Node,
        kinds: vec![KindBits(K_DELETE)],
        tests: Vec::new(),
        edges: vec![
            StructuralEdge {
                navigation: Navigation::Ancestor,
                through: EdgePath::Direct,
                seal: Seal::Exists,
                key: EdgeKey::Unkeyed,
                target: StructuralMatch {
                    line_spatial: LineSpatialFilter::Any,
                    element: MatchElement::Node,
                    kinds: vec![KindBits(K_MODULE)],
                    tests: Vec::new(),
                    edges: Vec::new(),
                    capture: CaptureMode::Local,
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
                    kinds: vec![KindBits(K_NAME)],
                    tests: vec![StructuralTest::Join {
                        other_slot: Count(1),
                        other_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
                        self_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
                        comparison: Comparison::Equal,
                    }],
                    edges: Vec::new(),
                    capture: CaptureMode::Operand(Count(2)),
                },
            },
        ],
        capture: CaptureMode::Project,
    }
}

fn build_r6_04_plan(keyed: bool) -> MatchPlan {
    const K_MODULE: u16 = 1;
    const K_FUNC: u16 = 2;
    const K_IMPORT: u16 = 3;
    const K_ALIAS: u16 = 4;
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(K_FUNC)],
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
                            kinds: vec![KindBits(K_IMPORT)],
                            tests: Vec::new(),
                            edges: vec![StructuralEdge {
                                navigation: Navigation::Field(FieldCode(2)),
                                through: EdgePath::Direct,
                                seal: Seal::Exists,
                                key: EdgeKey::Unkeyed,
                                target: StructuralMatch {
                                    line_spatial: LineSpatialFilter::Any,
                                    element: MatchElement::Node,
                                    kinds: vec![KindBits(K_ALIAS)],
                                    tests: Vec::new(),
                                    edges: Vec::new(),
                                    capture: CaptureMode::Operand(Count(1)),
                                },
                            }],
                            capture: CaptureMode::Local,
                        },
                    },
                    StructuralEdge {
                        navigation: Navigation::Descendant,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: if keyed {
                            EdgeKey::Equal {
                                sibling: Count(2),
                                owner: Count(1),
                                property: MatchProperty::Fact(SyntaxProperty::StaticName),
                            }
                        } else {
                            EdgeKey::Unkeyed
                        },
                        target: build_r6_04_delete_target(),
                    },
                ],
                capture: CaptureMode::Local,
            },
            conditions: vec![
                MatchCondition {
                    left: MatchValue::AncestorCount(Count(0), vec![KindBits(K_MODULE)]),
                    comparison: Comparison::Equal,
                    right: MatchValue::Number(Integer::from(1_i64)),
                },
                MatchCondition {
                    left: MatchValue::AncestorCount(Count(2), vec![KindBits(K_FUNC)]),
                    comparison: Comparison::Equal,
                    right: MatchValue::Number(Integer::from(1_i64)),
                },
            ],
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    }
}

#[test]
fn r6_04_nested_keyed_descendant_preserves_enclosing_ancestors_and_counts() {
    const K_MODULE: u16 = 1;
    const K_FUNC: u16 = 2;
    const K_IMPORT: u16 = 3;
    const K_ALIAS: u16 = 4;
    const K_DELETE: u16 = 5;
    const K_NAME: u16 = 6;

    let tree = ChainTree {
        nodes: vec![
            ChainNode {
                facts: mk_facts(K_MODULE, 0, 100),
                children: vec![1],
                name: None,
            },
            ChainNode {
                facts: mk_facts(K_FUNC, 1, 90),
                children: vec![2, 4],
                name: None,
            },
            ChainNode {
                facts: mk_field_facts(K_IMPORT, 1, 5, 15),
                children: vec![3],
                name: None,
            },
            ChainNode {
                facts: mk_field_facts(K_ALIAS, 2, 12, 13),
                children: Vec::new(),
                name: Some("x"),
            },
            ChainNode {
                facts: mk_facts(K_DELETE, 20, 30),
                children: vec![5],
                name: None,
            },
            ChainNode {
                facts: mk_field_facts(K_NAME, 3, 24, 25),
                children: Vec::new(),
                name: Some("x"),
            },
        ],
    };
    let roots = [(
        1,
        vec![AncestorFrame {
            node: 0,
            kind: KindBits(K_MODULE),
        }],
    )];
    let unkeyed = eval_roots_with_ancestors(build_r6_04_plan(false), &tree, &roots, 128).starts;
    let keyed = eval_roots_with_ancestors(build_r6_04_plan(true), &tree, &roots, 128).starts;
    assert_eq!(unkeyed, vec![20]);
    assert_eq!(
        keyed, unkeyed,
        "R6.04: KeyedNested must preserve enclosing module ancestor and ancestor_count identically to unkeyed"
    );
}

fn build_r6_05_plan(keyed: bool) -> MatchPlan {
    const K_BLOCK: u16 = 2;
    const K_ALIAS: u16 = 3;
    const K_NAME: u16 = 4;
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(K_BLOCK)],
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
                            kinds: vec![KindBits(K_ALIAS)],
                            tests: Vec::new(),
                            edges: Vec::new(),
                            capture: CaptureMode::Project,
                        },
                    },
                    StructuralEdge {
                        navigation: Navigation::Descendant,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: if keyed {
                            EdgeKey::Equal {
                                sibling: Count(1),
                                owner: Count(0),
                                property: MatchProperty::Fact(SyntaxProperty::StaticName),
                            }
                        } else {
                            EdgeKey::Unkeyed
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
fn r6_05_overlapping_identical_and_zero_width_siblings_are_never_dropped() {
    const K_MOD: u16 = 1;
    const K_BLOCK: u16 = 2;
    const K_ALIAS: u16 = 3;
    const K_NAME: u16 = 4;

    for (a_span, b_span, a_ch_s, b_ch_s) in [
        ((1_u32, 90_u32), (10_u32, 50_u32), 2_u32, 12_u32),
        ((10, 50), (10, 50), 11, 20),
        ((10, 10), (10, 10), 10, 10),
    ] {
        let tree = ChainTree {
            nodes: vec![
                ChainNode {
                    facts: mk_facts(K_MOD, 0, 100),
                    children: vec![1, 4],
                    name: None,
                },
                ChainNode {
                    facts: mk_facts(K_BLOCK, a_span.0, a_span.1),
                    children: vec![2, 3],
                    name: None,
                },
                ChainNode {
                    facts: mk_field_facts(K_ALIAS, 1, a_ch_s, a_ch_s),
                    children: Vec::new(),
                    name: Some("y"),
                },
                ChainNode {
                    facts: mk_facts(K_NAME, a_ch_s, a_ch_s),
                    children: Vec::new(),
                    name: Some("x"),
                },
                ChainNode {
                    facts: mk_facts(K_BLOCK, b_span.0, b_span.1),
                    children: vec![5, 6],
                    name: None,
                },
                ChainNode {
                    facts: mk_field_facts(K_ALIAS, 1, b_ch_s, b_ch_s),
                    children: Vec::new(),
                    name: Some("x"),
                },
                ChainNode {
                    facts: mk_facts(K_NAME, b_ch_s, b_ch_s),
                    children: Vec::new(),
                    name: Some("x"),
                },
            ],
        };
        let mod_anc = vec![AncestorFrame {
            node: 0,
            kind: KindBits(K_MOD),
        }];
        let roots = [(1, mod_anc.clone()), (4, mod_anc)];
        let unkeyed = eval_roots_with_ancestors(build_r6_05_plan(false), &tree, &roots, 128).starts;
        let keyed = eval_roots_with_ancestors(build_r6_05_plan(true), &tree, &roots, 128).starts;
        assert_eq!(unkeyed, vec![b_ch_s]);
        assert_eq!(
            keyed, unkeyed,
            "R6.05: sibling B must never be dropped when sibling A={a_span:?} builds a shard"
        );
    }
}

fn build_r6_10_plan() -> MatchPlan {
    const K_BLOCK: u16 = 1;
    const K_ALIAS: u16 = 2;
    const K_NAME: u16 = 3;
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(K_ALIAS)],
                tests: Vec::new(),
                edges: vec![StructuralEdge {
                    navigation: Navigation::Ancestor,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(K_BLOCK)],
                        tests: Vec::new(),
                        edges: vec![StructuralEdge {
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
                        }],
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
    }
}

#[test]
fn r6_10_nearest_first_ancestor_discovery_keeps_built_and_retained_cands_linear() {
    const K_BLOCK: u16 = 1;
    const K_ALIAS: u16 = 2;
    const K_NAME: u16 = 3;

    let run_depth = |depth: usize, match_outermost: bool| {
        let mut nodes = Vec::with_capacity(depth * 2 + 1);
        let mut anc = Vec::with_capacity(depth);
        for level in 0..depth {
            let block_id = nodes.len();
            let name_id = block_id + 1;
            let next_id = block_id + 2;
            let pos = u32::try_from(level).unwrap_or(0);
            nodes.push(ChainNode {
                facts: mk_facts(K_BLOCK, pos, 10_000),
                children: vec![name_id, next_id],
                name: None,
            });
            nodes.push(ChainNode {
                facts: mk_facts(K_NAME, pos + 2_000, pos + 2_001),
                children: Vec::new(),
                name: Some(if match_outermost && level == 0 {
                    "y"
                } else {
                    "x"
                }),
            });
            anc.push(AncestorFrame {
                node: block_id,
                kind: KindBits(K_BLOCK),
            });
        }
        let alias_id = nodes.len();
        nodes.push(ChainNode {
            facts: mk_facts(K_ALIAS, 5_000, 5_001),
            children: Vec::new(),
            name: Some("y"),
        });
        let tree = ChainTree { nodes };
        eval_roots_with_ancestors(build_r6_10_plan(), &tree, &[(alias_id, anc)], 10_000)
    };

    let m500 = run_depth(500, false);
    let m1000 = run_depth(1_000, false);
    assert!(m500.starts.is_empty() && m1000.starts.is_empty());
    assert!(
        m500.total_built_cands <= 1_500 && m1000.total_built_cands <= 3_000,
        "R6.10: total constructed candidates must be O(D) (D=500 -> {}, D=1000 -> {}, NOT 500,500!)",
        m500.total_built_cands,
        m1000.total_built_cands
    );
    assert!(
        m500.retained_cands <= 500 && m1000.retained_cands <= 1_000,
        "R6.10: retained candidate copies must be O(D) (D=500 -> {}, D=1000 -> {})",
        m500.retained_cands,
        m1000.retained_cands
    );
    assert!(
        m500.slots_len <= 4 && m1000.slots_len <= 4,
        "R6.10: reclaimed unpinned slots must be reused (slots_500={}, slots_1000={})",
        m500.slots_len,
        m1000.slots_len
    );
    let pos = run_depth(500, true);
    assert_eq!(
        pos.starts,
        vec![5_000],
        "R6.10: escalated shard must preserve outermost match"
    );
}
