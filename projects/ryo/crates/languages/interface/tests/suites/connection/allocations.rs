//! Regression check for the ownership transfer of a validated batch.
use crate::subject::connection::concepts::project_rows::factory;
use crate::subject::connection::concepts::project_rows::interface::ProjectRowsServicePort as _;
use crate::subject::connection::concepts::project_rows::types::ProjectFileRows;
use dhat::Profiler;
use instrumentation::Off;
ryo_replay::allocation_cases! {
    fn validated_rows_move_without_a_second_allocation() {
        measure_delivery();
    }
}

/// Measure allocations for an ordered project delivery.
fn measure_delivery() {
    let _profiler = Profiler::builder().testing().build();
    let batch = crate::sample_rows::batch();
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
