//! Unit tests for static `StopFlags` and `StopDeps` precomputation.
use super::interface::StopMetaServicePort;
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::constants::{STOP_FLAG_BASE_FACT, STOP_FLAG_FILE, STOP_FLAG_KIND};
use crate::prepare::schema::StopMask;
use crate::prepare::types::{PlanInput, StopDeps};
use crate::prepare::types::{PreparedProgram, StopFlags};
use crate::prepare::types_test as prepared;
use crate::run::service_test::Calls;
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
        Presence::from(StopMask(StopFlags(0_u8), STOP_FLAG_KIND)),
        Presence::Absent
    );
    assert_eq!(
        Presence::from(StopMask(STOP_FLAG_KIND, STOP_FLAG_KIND)),
        Presence::Present
    );
    assert_eq!(
        Presence::from(StopMask(STOP_FLAG_KIND, STOP_FLAG_FILE)),
        Presence::Absent
    );
}

#[test]
fn relation_base_replaces_stale_stop_flags_and_predecessors() {
    check(&super::factory::new(Off));
    let kit = Recorder::default();
    check(&super::factory::new(kit.clone()));
    assert_eq!(
        kit,
        Calls(
            "ryo_operators::prepare::concepts::stop_meta::service::populate_stop_metadata",
            1
        )
    );
}

fn check(service: &impl StopMetaServicePort) {
    let shape = Shape::from(vec![ShapeColumn {
        name: "id".to_owned().into(),
        kind: CellKind::Node,
    }]);
    let mut graph = crate::test_worker::restore(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &OperatorCall::Base(0.into()),
        [PlanInput::Relation(0.into())],
        &[shape],
        Vec::new(),
        Off,
    )
    .unwrap()
    .plan;
    assert_eq!(graph.as_ref().nodes[0].stop_flags, STOP_FLAG_BASE_FACT);
    prepared::edit_graph(&mut graph).nodes[0].stop_flags = STOP_FLAG_FILE;
    prepared::edit_graph(&mut graph).nodes[0].stop_deps = StopDeps::One(1.into());
    let expected = BaseMetadata(STOP_FLAG_BASE_FACT);
    assert_ne!(graph, expected);
    service.populate_stop_metadata(&mut graph);
    assert_eq!(graph, expected);
}

/// A single relation base has no predecessor to consult.
#[derive(Debug)]
struct BaseMetadata(StopFlags);

impl PartialEq<BaseMetadata> for PreparedProgram {
    fn eq(&self, other: &BaseMetadata) -> bool {
        let [node] = self.as_ref().nodes.as_slice() else {
            return false;
        };
        node.stop_flags == other.0 && matches!(node.stop_deps, StopDeps::None)
    }
}
