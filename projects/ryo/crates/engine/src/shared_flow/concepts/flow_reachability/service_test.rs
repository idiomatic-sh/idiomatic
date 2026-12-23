//! Boundaries of a region and repeated visits.
use super::interface::FlowReachabilityServicePort;
use crate::pack_compile::schema::Capture;
use instrumentation::Off;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::FlowEdge;
use ryo_language::walk::concepts::syntax_stream::schema::{FileFlow, FlowBlock, FlowEnd, FlowSite};
use ryo_language::{ByteSpan, Flag};
use ryo_ryoql::pattern::types::{InstructionSelector, OccurrenceTest, PathQuery, WitnessSelection};
use std::collections::BTreeMap;

#[test]
fn projects_repeated_occurrences_in_source_order() {
    check(&super::factory::new(Off));
}
fn check(evaluator: &impl FlowReachabilityServicePort) {
    let owner = Capture {
        field_index: 0_usize.into(),
        slot: 0_usize.into(),
        id: 1,
        start: 0,
        end: 12,
    };
    let site = |start: u32, index: usize| FlowSite {
        kind: "action",
        operator: "",
        span: ByteSpan {
            start: start.into(),
            end: (start + 1).into(),
        },
        parent: index.into(),
        ordinal: index.into(),
        block: 0_usize.into(),
    };
    let graph = FileFlow {
        sites: vec![site(2, 0), site(6, 1)],
        blocks: vec![FlowBlock {
            reachable: Flag::Raised,
            members: vec![],
            instructions: vec![0_usize.into(), 1_usize.into()],
            edges: vec![],
            end: FlowEnd::Implicit,
        }],
    };
    let query = |mode| {
        PathQuery::Count(
            mode,
            vec![InstructionSelector {
                kinds: vec!["action".to_owned().into()],
                operators: BTreeMap::new(),
                selection: WitnessSelection::All,
            }],
        )
    };
    assert_eq!(
        evaluator.paths(
            &graph,
            0_usize.into(),
            &query(OccurrenceTest::Repeated),
            owner
        ),
        Ok(vec![site(6, 1).span])
    );
    assert_eq!(
        evaluator.paths(
            &graph,
            0_usize.into(),
            &query(OccurrenceTest::Missing),
            owner
        ),
        Ok(vec![])
    );
    assert_eq!(
        evaluator.paths(&graph, 1_usize.into(), &PathQuery::Void, owner),
        Err(WalkError::Library)
    );
}

#[test]
fn ignores_independent_entries_and_terminates_on_cycles() {
    let evaluator = super::factory::new(Off);
    let owner = Capture {
        field_index: 0_usize.into(),
        slot: 0_usize.into(),
        id: 1,
        start: 0,
        end: 12,
    };
    let block = |end| FlowBlock {
        reachable: Flag::Raised,
        members: vec![],
        instructions: vec![],
        edges: vec![],
        end,
    };
    let mut graph = FileFlow {
        sites: vec![],
        blocks: vec![block(FlowEnd::Open), block(FlowEnd::Implicit)],
    };
    graph.blocks[0].edges = vec![(FlowEdge::Control, 0_usize.into())];
    assert_eq!(
        evaluator.paths(&graph, 0_usize.into(), &PathQuery::Void, owner),
        Ok(vec![])
    );
}

fn owner() -> Capture {
    Capture {
        field_index: 0_usize.into(),
        slot: 0_usize.into(),
        id: 1,
        start: 0,
        end: 100,
    }
}

fn block(end: FlowEnd, edges: &[(FlowEdge, usize)]) -> FlowBlock {
    FlowBlock {
        reachable: Flag::Raised,
        end,
        members: vec![],
        instructions: vec![],
        edges: edges.iter().map(|&(edge, to)| (edge, to.into())).collect(),
    }
}

fn occurrence(graph: &mut FileFlow, block: usize, kind: &'static str) -> ByteSpan {
    let id = graph.sites.len();
    let start = u32::try_from(id).unwrap() * 2 + 1;
    let span = ByteSpan {
        start: start.into(),
        end: (start + 1).into(),
    };
    let region = &mut graph.blocks[block];
    graph.sites.push(FlowSite {
        kind,
        operator: "",
        span,
        parent: id.into(),
        ordinal: region.members.len().into(),
        block: block.into(),
    });
    region.members.push(id.into());
    region.instructions.push(id.into());
    span
}

fn count(graph: &FileFlow, mode: OccurrenceTest) -> Vec<ByteSpan> {
    let query = PathQuery::Count(
        mode,
        vec![InstructionSelector {
            kinds: vec!["action".to_owned().into()],
            operators: BTreeMap::new(),
            selection: WitnessSelection::All,
        }],
    );
    super::factory::new(Off)
        .paths(graph, 0_usize.into(), &query, owner())
        .unwrap()
}

fn region() -> ByteSpan {
    ByteSpan {
        start: 0_u32.into(),
        end: 100_u32.into(),
    }
}

#[test]
fn branch_order_cannot_turn_an_alternative_into_a_repeat() {
    let mut graph = FileFlow {
        sites: vec![],
        blocks: vec![
            block(
                FlowEnd::Open,
                &[(FlowEdge::Control, 1), (FlowEdge::Control, 2)],
            ),
            block(FlowEnd::Open, &[(FlowEdge::Control, 3)]),
            block(FlowEnd::Open, &[(FlowEdge::Control, 3)]),
            block(FlowEnd::Implicit, &[]),
        ],
    };
    let _then = occurrence(&mut graph, 1, "action");
    let _otherwise = occurrence(&mut graph, 2, "action");
    let third = occurrence(&mut graph, 2, "action");
    for _ in 0_usize..2 {
        assert_eq!(count(&graph, OccurrenceTest::Repeated), [third]);
        assert_eq!(count(&graph, OccurrenceTest::Missing), vec![]);
        graph.blocks[0].edges.reverse();
    }
    graph.blocks[1].instructions.clear();
    assert_eq!(count(&graph, OccurrenceTest::Missing), [region()]);
    graph.blocks[0].edges.reverse();
    assert_eq!(count(&graph, OccurrenceTest::Missing), [region()]);
    let after = occurrence(&mut graph, 3, "action");
    assert_eq!(count(&graph, OccurrenceTest::Repeated), [third, after]);
    assert_eq!(count(&graph, OccurrenceTest::Missing), vec![]);
}

#[test]
fn while_can_skip_and_do_while_must_enter_but_both_can_repeat() {
    let mut graph = FileFlow {
        sites: vec![],
        blocks: vec![
            block(FlowEnd::Open, &[(FlowEdge::Control, 1)]),
            block(
                FlowEnd::Open,
                &[(FlowEdge::Control, 2), (FlowEdge::Control, 3)],
            ),
            block(FlowEnd::Open, &[(FlowEdge::Control, 1)]),
            block(FlowEnd::Implicit, &[]),
        ],
    };
    let body = occurrence(&mut graph, 2, "action");
    assert_eq!(count(&graph, OccurrenceTest::Missing), [region()]);
    assert_eq!(count(&graph, OccurrenceTest::Repeated), [body]);
    graph.blocks[0].edges[0].1 = 2_usize.into();
    assert_eq!(count(&graph, OccurrenceTest::Missing), vec![]);
    assert_eq!(count(&graph, OccurrenceTest::Repeated), [body]);
}

#[test]
fn catch_observes_the_entry_and_finally_joins_both_completions() {
    let mut graph = FileFlow {
        sites: vec![],
        blocks: vec![
            block(
                FlowEnd::Open,
                &[(FlowEdge::Exception, 1), (FlowEdge::Control, 2)],
            ),
            block(FlowEnd::Open, &[(FlowEdge::Control, 2)]),
            block(FlowEnd::Open, &[(FlowEdge::Control, 3)]),
            block(FlowEnd::Empty, &[]),
        ],
    };
    let _attempt = occurrence(&mut graph, 0, "action");
    assert_eq!(count(&graph, OccurrenceTest::Missing), [region()]);
    let handler = occurrence(&mut graph, 1, "action");
    assert_eq!(count(&graph, OccurrenceTest::Repeated), [handler]);
    assert_eq!(count(&graph, OccurrenceTest::Missing), vec![]);
    let cleanup = occurrence(&mut graph, 2, "action");
    assert_eq!(count(&graph, OccurrenceTest::Repeated), [handler, cleanup]);
    graph.blocks[0].end = FlowEnd::Throw;
    let _edge = graph.blocks[0].edges.pop();
    assert_eq!(count(&graph, OccurrenceTest::Repeated), [handler, cleanup]);
}

#[test]
fn before_stops_at_the_boundary_but_follows_the_uncompleted_exception_edge() {
    let mut graph = FileFlow {
        sites: vec![],
        blocks: vec![
            block(FlowEnd::Open, &[(FlowEdge::Control, 1)]),
            block(FlowEnd::Implicit, &[]),
        ],
    };
    let _call = occurrence(&mut graph, 0, "call");
    let _callee = occurrence(&mut graph, 0, "callee");
    graph.sites[1].parent = 0_usize.into();
    let _read = occurrence(&mut graph, 1, "read");
    let query = PathQuery::Before(
        vec!["read".to_owned().into()],
        "call".to_owned().into(),
        "callee".to_owned().into(),
    );
    let before = |file: &FileFlow| {
        super::factory::new(Off)
            .paths(file, 0_usize.into(), &query, owner())
            .unwrap()
    };
    assert_eq!(before(&graph), vec![]);
    graph.blocks[0]
        .edges
        .push((FlowEdge::Exception, 1_usize.into()));
    assert_eq!(before(&graph), [region()]);
    let _edge = graph.blocks[0].edges.pop();
    graph.sites[0].kind = "read";
    assert_eq!(before(&graph), [region()]);
}

#[test]
fn throw_after_completion_carries_the_repeat_into_the_handler() {
    let mut graph = FileFlow {
        sites: vec![],
        blocks: vec![
            block(FlowEnd::Throw, &[(FlowEdge::Exception, 1)]),
            block(FlowEnd::Implicit, &[]),
        ],
    };
    let _first = occurrence(&mut graph, 0, "action");
    let _throw = occurrence(&mut graph, 0, "throw");
    let caught = occurrence(&mut graph, 1, "action");
    assert_eq!(count(&graph, OccurrenceTest::Repeated), [caught]);
    assert_eq!(count(&graph, OccurrenceTest::Missing), vec![]);
}

#[test]
fn before_includes_conditional_operands_but_excludes_deferred_bodies() {
    let mut graph = FileFlow {
        sites: vec![],
        blocks: vec![
            block(FlowEnd::Open, &[(FlowEdge::Control, 1)]),
            block(
                FlowEnd::Open,
                &[(FlowEdge::Control, 2), (FlowEdge::Control, 3)],
            ),
            block(FlowEnd::Open, &[(FlowEdge::Control, 3)]),
            block(FlowEnd::Implicit, &[]),
        ],
    };
    let _call = occurrence(&mut graph, 0, "call");
    let _callee = occurrence(&mut graph, 0, "callee");
    let _condition = occurrence(&mut graph, 1, "condition");
    let read = occurrence(&mut graph, 2, "read");
    graph.sites[0].span.end = read.end;
    graph.sites[1].parent = 0_usize.into();
    graph.sites[2].parent = 0_usize.into();
    graph.sites[3].parent = 2_usize.into();
    let query = PathQuery::Before(
        vec!["read".to_owned().into()],
        "call".to_owned().into(),
        "callee".to_owned().into(),
    );
    let evaluator = super::factory::new(Off);
    assert_eq!(
        evaluator.paths(&graph, 0_usize.into(), &query, owner()),
        Ok(vec![region()])
    );
    let _deferred = graph.blocks[1].edges.remove(0);
    assert_eq!(
        evaluator.paths(&graph, 0_usize.into(), &query, owner()),
        Ok(vec![])
    );
}

#[test]
fn one_instruction_projects_all_witnesses_once_in_completion_order() {
    let mut graph = FileFlow {
        sites: vec![],
        blocks: vec![block(FlowEnd::Implicit, &[])],
    };
    let _root = occurrence(&mut graph, 0, "expression");
    for _ in 0_usize..3 {
        let parent = graph.sites.len();
        let _call = occurrence(&mut graph, 0, "call");
        let leaf = occurrence(&mut graph, 0, "callee");
        graph.sites[parent].parent = 0_usize.into();
        graph.sites[parent].span.end = leaf.end;
        graph.sites[parent + 1].parent = parent.into();
        graph.sites[0].span.end = leaf.end;
    }
    graph.blocks[0].instructions.truncate(1);
    let selector = |selection| InstructionSelector {
        kinds: ["expression", "call", "callee"]
            .map(|word| word.to_owned().into())
            .to_vec(),
        operators: BTreeMap::new(),
        selection,
    };
    let second = selector(WitnessSelection::At(1_usize.into()));
    let evaluator = super::factory::new(Off);
    let selected = PathQuery::Count(OccurrenceTest::Present, vec![second.clone()]);
    assert_eq!(
        evaluator.paths(&graph, 0_usize.into(), &selected, owner()),
        Ok(vec![graph.sites[3].span])
    );
    let repeated = PathQuery::Count(
        OccurrenceTest::Repeated,
        vec![selector(WitnessSelection::All), second],
    );
    assert_eq!(
        evaluator.paths(&graph, 0_usize.into(), &repeated, owner()),
        Ok(vec![graph.sites[3].span, graph.sites[5].span])
    );
}

#[test]
fn before_reaches_handlers_and_finalizers_with_explicit_errors() {
    let query = PathQuery::Before(
        vec!["read".to_owned().into()],
        "call".to_owned().into(),
        "callee".to_owned().into(),
    );
    let evaluator = super::factory::new(Off);
    for target in [1, 2, 3] {
        let mut graph = FileFlow {
            sites: vec![],
            blocks: vec![
                block(
                    FlowEnd::Open,
                    &[(FlowEdge::Exception, 1), (FlowEdge::Control, 2)],
                ),
                block(FlowEnd::Open, &[(FlowEdge::Control, 3)]),
                block(FlowEnd::Implicit, &[]),
                block(FlowEnd::Implicit, &[]),
            ],
        };
        let _read = occurrence(&mut graph, target, "read");
        assert_eq!(
            evaluator.paths(&graph, 0_usize.into(), &query, owner()),
            Ok(vec![region()])
        );
    }
}

#[test]
fn before_follows_a_caught_throw_and_void_checks_the_handler_exit() {
    let mut graph = FileFlow {
        sites: vec![],
        blocks: vec![
            block(FlowEnd::Throw, &[(FlowEdge::Exception, 1)]),
            block(FlowEnd::Value, &[]),
        ],
    };
    let _read = occurrence(&mut graph, 1, "read");
    let query = PathQuery::Before(
        vec!["read".to_owned().into()],
        "call".to_owned().into(),
        "callee".to_owned().into(),
    );
    let evaluator = super::factory::new(Off);
    assert_eq!(
        evaluator.paths(&graph, 0_usize.into(), &query, owner()),
        Ok(vec![region()])
    );
    graph.blocks[0].end = FlowEnd::Open;
    assert_eq!(
        evaluator.paths(&graph, 0_usize.into(), &PathQuery::Void, owner()),
        Ok(vec![])
    );
    graph.blocks[1].end = FlowEnd::Empty;
    assert_eq!(
        evaluator.paths(&graph, 0_usize.into(), &PathQuery::Void, owner()),
        Ok(vec![region()])
    );
}
