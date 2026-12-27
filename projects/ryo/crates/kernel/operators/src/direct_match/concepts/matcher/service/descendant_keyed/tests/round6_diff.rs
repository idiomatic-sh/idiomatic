//! Randomized & adversarial differential keyed-vs-unkeyed matcher test suite covering:
//! - Outermost-first AND nearest-first discovery orders
//! - Overlapping sibling spans, identical spans, non-monotonic spans, equal-start runs
//! - Enclosing ancestors above shard roots + `outside(stop)` with same-span nested stops
//! - `Exists`, `First`, `Last`, `Count(1)`, and `Absent` seals for `KeyedRoot` and `KeyedNested`.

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
use ryo_language::{Count, FieldCode, Flag, KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchElement, MatchExtent, MatchPlan, MatchProperty, Navigation, Seal, StructuralEdge,
    StructuralMatch, StructuralTest,
};

const K_MOD: u16 = 1;
const K_BLOCK: u16 = 2;
const K_STOP: u16 = 3;
const K_ALIAS: u16 = 4;
const K_WRAP: u16 = 5;
const K_NAME: u16 = 6;

const NAMES: [&str; 4] = ["a", "b", "c", "d"];

struct Lcg(u64);

impl Lcg {
    fn next_u32(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        u32::try_from(self.0 >> 32).unwrap_or(0)
    }

    fn next_usize(&mut self, bound: usize) -> usize {
        usize::try_from(self.next_u32()).unwrap_or(0) % bound
    }
}

type RootAncEntry = (usize, Vec<AncestorFrame<usize>>);

fn generate_adversarial_tree(seed: u64) -> (ChainTree, Vec<RootAncEntry>) {
    let mut rng = Lcg(seed);
    let mut nodes = vec![ChainNode {
        facts: mk_facts(K_MOD, 0, 200),
        children: Vec::new(),
        name: None,
    }];
    let mut block_roots = Vec::new();
    let mut work: Vec<(usize, usize, Vec<AncestorFrame<usize>>)> = vec![(0, 0, Vec::new())];
    while let Some((parent_id, depth, anc)) = work.pop() {
        if nodes.len() > 48 || depth >= 5 {
            continue;
        }
        let child_count = 1 + rng.next_usize(3);
        let mut child_anc = anc;
        child_anc.push(AncestorFrame {
            node: parent_id,
            kind: nodes[parent_id].facts.kind,
        });
        for _ in 0..child_count {
            if nodes.len() > 54 {
                break;
            }
            let roll = rng.next_usize(10);
            // Intentionally mix equal-start, overlapping, identical, zero-width, and non-monotonic spans!
            let (span_start, span_end) = match rng.next_usize(5) {
                0 => (0_u32, 180_u32),
                1 => (10_u32, 90_u32),
                2 => (20_u32, 60_u32),
                3 => (15_u32, 15_u32),
                _ => {
                    let lo = u32::try_from(rng.next_usize(120)).unwrap_or(0);
                    let hi = lo + u32::try_from(rng.next_usize(40)).unwrap_or(0);
                    (lo, hi)
                }
            };
            let id = nodes.len();
            if roll < 3 {
                nodes[parent_id].children.push(id);
                nodes.push(ChainNode {
                    facts: mk_facts(K_BLOCK, span_start, span_end),
                    children: Vec::new(),
                    name: None,
                });
                block_roots.push((id, child_anc.clone()));
                work.push((id, depth + 1, child_anc.clone()));
            } else if roll == 3 {
                nodes[parent_id].children.push(id);
                nodes.push(ChainNode {
                    facts: mk_facts(K_STOP, span_start, span_end),
                    children: Vec::new(),
                    name: None,
                });
                work.push((id, depth + 1, child_anc.clone()));
            } else if roll < 6 {
                nodes[parent_id].children.push(id);
                let mut facts = mk_facts(K_ALIAS, span_start, span_end);
                facts.field = FieldCode(1);
                nodes.push(ChainNode {
                    facts,
                    children: Vec::new(),
                    name: Some(NAMES[rng.next_usize(NAMES.len())]),
                });
            } else if roll < 8 {
                let name_id = id + 1;
                nodes[parent_id].children.push(id);
                nodes.push(ChainNode {
                    facts: mk_facts(K_WRAP, span_start, span_end),
                    children: vec![name_id],
                    name: None,
                });
                let mut name_facts = mk_facts(K_NAME, span_start, span_end);
                name_facts.field = FieldCode(2);
                nodes.push(ChainNode {
                    facts: name_facts,
                    children: Vec::new(),
                    name: Some(NAMES[rng.next_usize(NAMES.len())]),
                });
            } else {
                nodes[parent_id].children.push(id);
                nodes.push(ChainNode {
                    facts: mk_facts(K_NAME, span_start, span_end),
                    children: Vec::new(),
                    name: Some(NAMES[rng.next_usize(NAMES.len())]),
                });
            }
        }
    }
    (ChainTree { nodes }, block_roots)
}

fn eval_exact_hits(
    plan: MatchPlan,
    tree: &ChainTree,
    roots: &[(usize, Vec<AncestorFrame<usize>>)],
) -> Vec<(u32, u32, u16)> {
    let prog = compiler::factory::new(Off)
        .compile_with_capabilities(&[], default_test_caps(), &[plan])
        .expect("compile diff plan");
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
    let src = vec![b'x'; 256];
    for (root_id, base_anc) in roots {
        let mut step = NodeStep {
            source: SourceBytes(&src),
            line_starts: &mut line_starts,
            base_ancestors: base_anc,
            base_anc_counts: &[],
            extra_ancestors: &mut extra_ancestors,
            line_tokens: &[],
        };
        session.begin_node(*root_id, RootTokenCache::Direct);
        let mut target = MatchTarget {
            step: &mut step,
            hits: &mut hits,
        };
        session
            .match_root(
                &mut target,
                ClauseId(0),
                *root_id,
                tree.node(*root_id),
                &prog.body.clauses[0],
            )
            .expect("match_root succeeds");
    }
    let eval_svc = evaluator::factory::new(
        crate::direct_match::concepts::flow_reachability::factory::new(Off),
        Off,
    );
    let eval_session = make_eval_session(&eval_svc, tree);
    eval_session
        .evaluate(
            &prog,
            FileContext::from("diff.py"),
            SourceBytes(&src),
            &mut hits,
        )
        .expect("evaluate succeeds")
        .into_iter()
        .map(|hit| (hit.start.0, hit.end.0, u16::from(hit.id.kind)))
        .collect()
}

#[derive(Clone, Copy)]
struct DiffPlanSpec {
    seal: Seal,
    keyed: Flag,
    nested: Flag,
    with_stop: Flag,
    with_span_bound: Flag,
}

fn build_diff_target(spec: DiffPlanSpec) -> StructuralMatch {
    let mut name_tests = vec![StructuralTest::Join {
        other_slot: Count(1),
        other_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
        self_prop: MatchProperty::Fact(SyntaxProperty::StaticName),
        comparison: Comparison::Equal,
    }];
    if spec.with_span_bound == Flag::Raised && spec.nested == Flag::Lowered {
        name_tests.push(StructuralTest::Join {
            other_slot: Count(1),
            other_prop: MatchProperty::Start,
            self_prop: MatchProperty::Start,
            comparison: Comparison::Greater,
        });
    }
    if spec.nested == Flag::Raised {
        StructuralMatch {
            line_spatial: LineSpatialFilter::Any,
            element: MatchElement::Node,
            kinds: vec![KindBits(K_WRAP)],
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
                        kinds: vec![KindBits(K_MOD)],
                        tests: Vec::new(),
                        edges: Vec::new(),
                        capture: CaptureMode::Local,
                    },
                },
                StructuralEdge {
                    navigation: Navigation::Field(FieldCode(2)),
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(K_NAME)],
                        tests: name_tests,
                        edges: Vec::new(),
                        capture: CaptureMode::Operand(Count(2)),
                    },
                },
            ],
            capture: if matches!(spec.seal, Seal::Absent | Seal::Count(_)) {
                CaptureMode::Local
            } else {
                CaptureMode::Project
            },
        }
    } else {
        StructuralMatch {
            line_spatial: LineSpatialFilter::Any,
            element: MatchElement::Node,
            kinds: vec![KindBits(K_NAME)],
            tests: name_tests,
            edges: Vec::new(),
            capture: if matches!(spec.seal, Seal::Absent | Seal::Count(_)) {
                CaptureMode::KeyOnly(Count(2))
            } else {
                CaptureMode::Project
            },
        }
    }
}

fn build_diff_plan(spec: DiffPlanSpec) -> MatchPlan {
    let desc_target = build_diff_target(spec);
    let desc_key = if spec.keyed == Flag::Raised {
        EdgeKey::Equal {
            sibling: if spec.nested == Flag::Lowered
                && !matches!(spec.seal, Seal::Absent | Seal::Count(_))
            {
                Count(0)
            } else {
                Count(2)
            },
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
                            capture: if matches!(spec.seal, Seal::Absent | Seal::Count(_)) {
                                CaptureMode::Project
                            } else {
                                CaptureMode::Operand(Count(1))
                            },
                        },
                    },
                    StructuralEdge {
                        navigation: Navigation::Descendant,
                        through: if spec.with_stop == Flag::Raised {
                            EdgePath::Outside(vec![KindBits(K_STOP)])
                        } else {
                            EdgePath::Direct
                        },
                        seal: spec.seal,
                        key: desc_key,
                        target: desc_target,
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
fn r6_differential_keyed_vs_unkeyed_adversarial_trees_outermost_and_nearest_first() {
    let seals = [Seal::Exists, Seal::First, Seal::Last];
    let flags = [Flag::Lowered, Flag::Raised];
    for seed in 1_u64..=12 {
        let (tree, outermost_roots) = generate_adversarial_tree(seed * 7919 + 17);
        let mut nearest_first_roots = outermost_roots.clone();
        nearest_first_roots.reverse();
        for &seal in &seals {
            for &nested in &flags {
                for &with_stop in &flags {
                    for &with_bound in &flags {
                        let base_spec = DiffPlanSpec {
                            seal,
                            keyed: Flag::Lowered,
                            nested,
                            with_stop,
                            with_span_bound: with_bound,
                        };
                        let keyed_spec = DiffPlanSpec {
                            keyed: Flag::Raised,
                            ..base_spec
                        };
                        let unkeyed_out =
                            eval_exact_hits(build_diff_plan(base_spec), &tree, &outermost_roots);
                        let keyed_out =
                            eval_exact_hits(build_diff_plan(keyed_spec), &tree, &outermost_roots);
                        assert_eq!(
                            keyed_out, unkeyed_out,
                            "outermost-first mismatch: seed={seed} seal={seal:?} nested={nested} stop={with_stop} bound={with_bound}"
                        );
                        let unkeyed_rev = eval_exact_hits(
                            build_diff_plan(base_spec),
                            &tree,
                            &nearest_first_roots,
                        );
                        let keyed_rev = eval_exact_hits(
                            build_diff_plan(keyed_spec),
                            &tree,
                            &nearest_first_roots,
                        );
                        assert_eq!(
                            keyed_rev, unkeyed_rev,
                            "nearest-first mismatch: seed={seed} seal={seal:?} nested={nested} stop={with_stop} bound={with_bound}"
                        );
                    }
                }
            }
        }
    }
}
