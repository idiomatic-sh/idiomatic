//! A warm frame can lend access and reset between files without allocating.
use crate::tables::Store;
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_operators::frame_owner::{factory, interface::FrameOwnerServicePort};

#[test]
fn repeated_frame_loans_and_file_cleanup_are_allocation_free() {
    if !crate::isolated(concat!(
        module_path!(),
        "::repeated_frame_loans_and_file_cleanup_are_allocation_free"
    )) {
        return;
    }
    let _session = Profiler::builder().testing().build();
    let mut frame = factory::new(
        Store::<false>::default(),
        Off,
        ryo_operators::write_policy::factory::new,
    );
    cycle(&mut frame);
    let before = HeapStats::get();
    for _ in 0_usize..64 {
        cycle(&mut frame);
    }
    let after = HeapStats::get();
    assert_eq!(after.total_blocks, before.total_blocks);
    assert_eq!(after.curr_bytes, before.curr_bytes);
}

/// Exercise both ordinary and restricted borrows, including guard restoration.
fn cycle(frame: &mut impl FrameOwnerServicePort<Store = Store>) {
    let _view = std::hint::black_box(frame.view());
    let _loan = std::hint::black_box(frame.lend());
    {
        let mut restricted = frame.restricted_frame();
        let _restricted_view = std::hint::black_box(restricted.view());
        let _restricted_loan = std::hint::black_box(restricted.lend());
        let mut nested = restricted.restricted_frame();
        let _nested_loan = std::hint::black_box(nested.lend());
    }
    frame.ended();
}
