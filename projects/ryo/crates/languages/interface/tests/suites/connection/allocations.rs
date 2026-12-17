//! Regression check for the ownership transfer of a validated batch.
use crate::subject::{FileId, ProjectFileRows, Rows, WorkspaceMemberRow};
use dhat::Profiler;
use instrumentation::Off;
use ryo_language::connection::concepts::project_rows::factory;

ryo_replay::allocation_cases! {
    fn validated_rows_move_without_a_second_allocation() {
        measure_delivery();
    }
}

fn measure_delivery() {
    let _profiler = Profiler::builder().testing().build();
    let mut batch = ProjectFileRows::default();
    batch.write(WorkspaceMemberRow {
        workspace: FileId::from(1),
        package: FileId::from(2),
    });
    let expected = batch.clone();
    let mut destination = ProjectFileRows::default();
    let service = factory::new(Off);
    let before = crate::blocks();
    let retained = crate::live_bytes();
    service.deliver(batch, &mut destination);
    assert_eq!(crate::blocks(), before);
    assert_eq!(crate::live_bytes(), retained);
    assert_eq!(destination, expected);
}
