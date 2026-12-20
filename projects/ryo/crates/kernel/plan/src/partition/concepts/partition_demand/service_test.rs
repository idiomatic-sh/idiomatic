//! Unit tests for unified keyed crossing demand proofs across selects and hierarchy axes.

use crate::cases;
use crate::cases::{ALPHA_ROOT_QUERY, TestEventLog, count_enters, count_leaves};
use crate::cases_test::graph as setup;
use crate::cases_test::lower_fixture;
use crate::expansion::interface::{ExpandRequest, ExpansionServicePort as _};
use crate::lower::interface::LowerServicePort as _;
use crate::lower::types::LowerRequest;
use crate::partition::concepts::anchors::types::AnchorMode;
use crate::partition::concepts::columns::types::{Locality, StepReach};
use crate::partition::concepts::locality::interface::LocalityServicePort as _;
use crate::partition::concepts::partition_demand::interface::PartitionDemandServicePort;

use crate::partition::types::{CrossingBound, NodeDemand, RuleCut};
use instrumentation::Off;
use ryo_operators::operands::types::Direction;
use ryo_operators::operands::types::ExistsMark;
use ryo_operators::operator_catalog::types::AxisArguments;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::steps::types::StepNumber;

use ryo_table::table::schema::ColumnNumber;
use ryo_tree::tree_read::types::Presence;

#[test]
fn demand_collectors_return_empty_when_no_crossing_inputs_exist() {
    let log = TestEventLog::default();
    let point = "ryo_plan::partition::concepts::demand::service::collect_keyed_domains";
    assert_eq!(count_enters(&log.events(), point), 0);
    check(&super::factory::new(
        setup::columns(log.clone()),
        log.clone(),
        setup::origin(log.clone()),
    ));
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
}

fn check(service: &impl PartitionDemandServicePort) {
    let pack = lower_fixture::single_pack("r0", ALPHA_ROOT_QUERY);
    let ops = setup::operators(Off);
    let expanded = setup::expansion(setup::relations(Off), ops, Off).expand(ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    let rule = RuleOrdinal::from(0_u32);
    let local =
        setup::locality(Off).compute_local_steps(&expanded.steps, rule, AnchorMode::Ordinary, &[]);
    let reached = vec![StepReach::Reached; expanded.steps[..].len()];
    let empty_cut = crate::partition::concepts::columns::types::StepSet::default();
    assert_eq!(
        service.collect_keyed_domains(&expanded.steps, rule, &local, &reached, &empty_cut),
        crate::partition::concepts::partition_demand::types::KeyedDomains::default()
    );
    assert!(
        service
            .collect_ancestor_domains(&expanded.steps, rule, &local, &reached, &empty_cut)
            .is_empty()
    );
    assert_eq!(
        service.collect_reach_domains(&expanded.steps, rule, &local, &reached, &empty_cut),
        crate::partition::concepts::partition_demand::types::ReachDomains::default()
    );
}

/// Return the `CrossingBound` of the `syntax-child` `(parent, child, ...)` crossing for `query`.
fn edge_crossing_bound(name: &str, query: &str) -> CrossingBound {
    let plan = lower_fixture::lower_service().lower(LowerRequest {
        packs: &[lower_fixture::single_pack(name, query)],
        hosted: &[],
        declared: &[],
        kinds: &cases::sample_kinds(),
    });
    assert!(plan.unplanned.is_empty(), "{:?}", plan.unplanned);
    let RuleCut::Split(cut) = &plan.rules[0].cut else {
        panic!("expected Split cut for {name}");
    };
    cut.crossing
        .iter()
        .find(|cross| {
            matches!(
                cross.shape.as_ref(),
                [first, second, ..]
                    if first.name.as_ref() == "parent" && second.name.as_ref() == "child"
            )
        })
        .expect("syntax-child crossing")
        .bound
        .clone()
}

#[test]
fn mixed_select_and_descendant_axis_on_syntax_child_produce_parent_keyed_bound() {
    let query = "\
let roots = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";
let deps = select source, target, span from \"source-dependency\";
let wide_roots = select l.id, l.file, l.span from roots as l join deps as r on l.file = r.source;
let direct_children = select l.id, l.file, l.span, e.child from wide_roots as l join \"syntax-child\" as e on l.id = e.parent;
let all_nodes = select id from \"syntax-tree\";
let desc = axis(from=wide_roots, relation=\"syntax-child\", direction=descendant, domain=all_nodes);
let out = select l.file, l.span, r.related from direct_children as l join desc as r on l.id = r.id;
emit out subject \"file\" key(\"span\");";

    let bound = edge_crossing_bound("mixed-parent-keyed", query);
    assert!(
        matches!(
            bound,
            CrossingBound::KeyedBy { column, .. } if column == ColumnNumber::from(0_u32)
        ),
        "mixed Select(parent) + Axis(Descendant) must produce KeyedBy parent (col 0), got {bound:?}"
    );
}

#[test]
fn axis_directions_key_parent_or_child_precisely() {
    let child_q = "\
let roots = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";
let deps = select source, target, span from \"source-dependency\";
let wide_roots = select l.id, l.file, l.span from roots as l join deps as r on l.file = r.source;
let all_nodes = select id from \"syntax-tree\";
let kids = axis(from=wide_roots, relation=\"syntax-child\", direction=child, domain=all_nodes);
emit kids subject \"file\" key(\"span\");";
    let child_bound = edge_crossing_bound("child-axis", child_q);
    assert!(
        matches!(
            &child_bound,
            CrossingBound::KeyedBy {
                column,
                nodes: NodeDemand::Column { .. }
            } if *column == ColumnNumber::from(0_u32)
        ),
        "Child axis must key col 0 with exact start (no Below), got {child_bound:?}"
    );

    let nearest_q = "\
let items = select id, file, span from \"syntax-tree\" where kind = \"alpha-item\";
let deps = select source, target, span from \"source-dependency\";
let wide_items = select l.id, l.file, l.span from items as l join deps as r on l.file = r.source;
let parents = select l.id, l.file, l.span, e.parent from wide_items as l join \"syntax-child\" as e on l.id = e.child;
let roots = select id from \"syntax-tree\" where kind = \"alpha-root\";
let near = axis(from=wide_items, relation=\"syntax-child\", direction=nearest-ancestor, domain=roots);
let out = select l.file, l.span, r.related from parents as l join near as r on l.id = r.id;
emit out subject \"file\" key(\"span\");";
    let nearest_bound = edge_crossing_bound("nearest-mixed", nearest_q);
    assert!(
        matches!(
            nearest_bound,
            CrossingBound::KeyedBy { column, .. } if column == ColumnNumber::from(1_u32)
        ),
        "mixed Select(child) + NearestAncestor must key col 1, got {nearest_bound:?}"
    );
}

#[test]
fn mismatched_select_and_axis_key_columns_refuse_keyed_bound() {
    let mismatch_q = "\
let items = select id, file, span from \"syntax-tree\" where kind = \"alpha-item\";
let deps = select source, target, span from \"source-dependency\";
let wide_items = select l.id, l.file, l.span from items as l join deps as r on l.file = r.source;
let by_parent = select l.id, l.file, l.span, e.child from wide_items as l join \"syntax-child\" as e on l.id = e.parent;
let all_nodes = select id from \"syntax-tree\";
let par = axis(from=wide_items, relation=\"syntax-child\", direction=parent, domain=all_nodes);
let out = select l.file, l.span, r.related from by_parent as l join par as r on l.id = r.id;
emit out subject \"file\" key(\"span\");";
    let bound = edge_crossing_bound("mismatch-cols", mismatch_q);
    assert_eq!(
        bound,
        CrossingBound::All,
        "readers keying different columns (col 0 vs col 1) must fall back to All"
    );
}

#[test]
fn axis_from_equal_to_source_is_refused() {
    let pack = lower_fixture::single_pack(
        "r0",
        "let e = select parent, child from \"syntax-child\";\nemit e subject \"parent\" key(\"child\");",
    );
    let ops = setup::operators(Off);
    let mut expanded = setup::expansion(setup::relations(Off), ops, Off).expand(ExpandRequest {
        pack: &pack,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    });
    // Synthesize a cross-file Axis step where `from == relation == step 0`.
    let base_step = StepNumber::from(0_usize);
    let axis_step = StepNumber::from(expanded.steps.0.calls.len());
    let inner = &mut expanded.steps.0;
    inner.calls.push(OperatorCall::Axis(AxisArguments {
        from: base_step,
        relation: base_step,
        domain: StepNumber::from(1_usize),
        direction: Direction::Child,
        exists: ExistsMark::Unmarked,
    }));
    inner.inputs.push(vec![base_step]);
    inner.shapes.push(inner.shapes[0].clone());
    inner.bases.push(Vec::new());
    inner.emitted.push(Presence::Absent);
    inner.readers.push(Vec::new());
    inner.readers[0].push(axis_step);

    let local = vec![Locality::Local, Locality::Local, Locality::Wide];
    let reached = vec![StepReach::Reached; inner.calls.len()];
    let mut inputs = crate::partition::concepts::columns::types::StepSet::default();
    let _ins = inputs.insert(base_step);
    let keyed = setup::partition_demand(Off).collect_keyed_domains(
        &expanded.steps,
        RuleOrdinal::from(99_u32),
        &local,
        &reached,
        &inputs,
    );
    assert!(
        !keyed.contains_key(&base_step),
        "Axis with from == relation must be refused"
    );
}
