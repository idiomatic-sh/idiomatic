//! Unit tests for static `StopFlags` and `StopDeps` precomputation.

use super::interface::StopMetaServicePort as _;
use super::service::has_stop_flag;
use crate::prepare::constants::{STOP_FLAG_FILE, STOP_FLAG_KIND};
use crate::prepare::types::{PreparedProgram, StopFlags};
use ryo_tree::tree_read::types::Presence;

#[test]
fn has_stop_flag_checks_bitmask_membership_and_handles_empty_graph() {
    let mut graph = PreparedProgram::default();
    let kit = instrumentation::recording::Recorder::default();
    let planner = crate::PrepareService::new(
        crate::test_worker::kernels(ryo_symbols::factory::new(instrumentation::Off), kit.clone()),
        ryo_symbols::factory::new(kit.clone()),
        kit.clone(),
    );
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
