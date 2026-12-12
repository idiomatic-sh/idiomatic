//! Unit proofs for `run::concepts::prefix::service` lifecycle and shrinking.
#![cfg(test)]

use super::service::{
    begin_active_selection, clear_request, compiled_matcher_count, compiled_node_count,
    end_file_and_shrink, has_matchers,
};
use crate::prepare::types::PreparedProgram;
use crate::run::concepts::prefix::constants::SOFT_CAP_PREFIX_HITS;
use crate::run::service::open;
use crate::test_tables::Store;
use ryo_table::{Position, WorkerShare};
use ryo_tree::Presence;

#[test]
fn empty_program_reports_absent_and_end_file_shrinks_oversized_hits() {
    let program = PreparedProgram::default();
    assert_eq!(has_matchers(&program), Presence::Absent);
    assert_eq!(usize::from(compiled_matcher_count(&program)), 0_usize);
    assert_eq!(usize::from(compiled_node_count(&program)), 0_usize);

    let store = Store::<false>::default();
    let mut buffers = open(&store, WorkerShare(1_usize.into()));
    begin_active_selection(&mut buffers);
    let scratch = buffers.as_mut().prefix_mut();
    scratch
        .hit_positions
        .resize(SOFT_CAP_PREFIX_HITS * 2, Position::from(0));
    end_file_and_shrink(scratch);
    assert_eq!(scratch.hit_positions.len(), 0_usize);
    assert!(scratch.hit_positions.capacity() <= SOFT_CAP_PREFIX_HITS);
    clear_request(scratch);
    assert_eq!(scratch.root_matchers.len(), 0_usize);
}
