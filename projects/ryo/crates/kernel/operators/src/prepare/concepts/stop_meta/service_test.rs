//! Unit tests for static `StopFlags` and `StopDeps` precomputation.
use super::interface::StopMetaServicePort;
use super::service::has_stop_flag;
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::constants::{STOP_FLAG_BASE_FACT, STOP_FLAG_FILE, STOP_FLAG_KIND};
use crate::prepare::types::{PlanInput, StopDeps};
use crate::prepare::types::{PreparedProgram, StopFlags};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_tree::tree_read::types::Presence;

#[test]
fn has_stop_flag_checks_bitmask_membership_and_handles_empty_graph() {
    let mut graph = PreparedProgram::default();
    let kit = Recorder::default();
    let planner = super::factory::new(kit.clone());
    planner.populate_stop_metadata(&mut graph);
    let snapshot = kit.snapshot().expect("empty program closes its span");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    let measured =
        &points["ryo_operators::prepare::concepts::stop_meta::service::populate_stop_metadata"];
    assert_eq!(measured.calls, 1);
    assert_eq!(measured.counts["rows_in"], 0);
    assert_eq!(
        has_stop_flag(StopFlags(0_u8), STOP_FLAG_KIND),
        Presence::Absent
    );
    assert_eq!(
        has_stop_flag(STOP_FLAG_KIND, STOP_FLAG_KIND),
        Presence::Present
    );
    assert_eq!(
        has_stop_flag(STOP_FLAG_KIND, STOP_FLAG_FILE),
        Presence::Absent
    );
}

#[test]
fn relation_base_replaces_stale_stop_flags_and_predecessors() {
    check(&super::factory::new(Off));
}

fn check(service: &impl StopMetaServicePort) {
    let shape = Shape::from(vec![ShapeColumn {
        name: "id".to_owned().into(),
        kind: CellKind::Node,
    }]);
    let mut graph = crate::test_worker::restore(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &OperatorCall::Base(0.into()),
        [PlanInput::Relation(0.into())],
        &[shape],
        Vec::new(),
        Off,
    )
    .unwrap()
    .plan;
    assert_eq!(graph.as_ref().nodes[0].stop_flags, STOP_FLAG_BASE_FACT);
    graph.0.nodes[0].stop_flags = STOP_FLAG_FILE;
    graph.0.nodes[0].stop_deps = StopDeps::One(1.into());
    service.populate_stop_metadata(&mut graph);
    assert_eq!(graph.as_ref().nodes[0].stop_flags, STOP_FLAG_BASE_FACT);
    assert!(matches!(graph.as_ref().nodes[0].stop_deps, StopDeps::None));
}
