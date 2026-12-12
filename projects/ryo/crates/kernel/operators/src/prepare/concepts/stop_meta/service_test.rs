//! Unit tests for static `StopFlags` and `StopDeps` precomputation.

use super::service::{has_stop_flag, populate_stop_metadata};
use crate::prepare::constants::{STOP_FLAG_FILE, STOP_FLAG_KIND};
use crate::prepare::types::{PreparedProgram, StopFlags};
use ryo_tree::Presence;

#[test]
fn has_stop_flag_checks_bitmask_membership_and_handles_empty_graph() {
    let mut graph = PreparedProgram::default();
    populate_stop_metadata(&mut graph);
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
