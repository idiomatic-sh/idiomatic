//! A warmed worker lends table handles without cloning any source rows.
use crate::producer;
use crate::tables::Store;
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_operators::fact_reader::{interface::FactReaderServicePort as _, types::FactSource};
use ryo_operators::fact_selection::{factory, interface::FactSelectionServicePort};
use ryo_operators::frame_owner::{self, interface::FrameOwnerServicePort as _};
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use std::cell::OnceCell;

#[test]
fn repeated_file_demands_and_cached_loans_are_allocation_free() {
    if !crate::isolated(concat!(
        module_path!(),
        "::repeated_file_demands_and_cached_loans_are_allocation_free"
    )) {
        return;
    }
    let _session = Profiler::builder().testing().build();
    for rows in [4, 4096] {
        measure_warm_demands(
            &factory::new(Off, ryo_operators::write_policy::factory::new),
            rows,
        );
    }
}

fn measure_warm_demands<F>(selection: &F, rows: usize)
where
    F: FactSelectionServicePort,
{
    let mut work = producer::projection(Off, rows, false);
    let mut frame = frame_owner::factory::new(
        Store::<false>::default(),
        Off,
        ryo_operators::write_policy::factory::new,
    );
    let shape = work.input.tables[0].shape().clone();
    let source = FactSource {
        program: &work.plan,
        relation: 0.into(),
        shape: &shape,
    };
    let mut cycle = || {
        for cached in [false, true] {
            work.input.fail_next_fill = cached;
            let slot = OnceCell::new();
            let reader =
                F::Session::from((selection, frame.lend(), &mut work.input, &mut work.context))
                    .read_fact(source, &slot)
                    .unwrap();
            assert_eq!(reader, slot.get().unwrap().reader());
            assert_eq!(slot.get().unwrap().shape(), &shape);
            assert_eq!(work.input.fail_next_fill, cached);
        }
        frame.ended();
    };
    cycle();
    let before = HeapStats::get();
    for _ in 0_usize..64 {
        cycle();
    }
    let after = HeapStats::get();
    assert_eq!(after.total_blocks, before.total_blocks);
    assert_eq!(after.curr_bytes, before.curr_bytes);
}
