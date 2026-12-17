//! Opening the file session and requesting cached results must use only borrowed state.
use crate::producer;
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_operators::file_run::interface::FileSessionServicePort as _;
use ryo_operators::run::interface::RunServicePort as _;

#[test]
fn binding_and_reusing_file_does_not_allocate() {
    if !crate::isolated(concat!(
        module_path!(),
        "::binding_and_reusing_file_does_not_allocate"
    )) {
        return;
    }
    let _session = Profiler::builder().testing().build();
    for rows in [256, 4096] {
        let mut work = producer::projection(Off, rows, true);
        work.worker.file()(&mut work.input, &mut work.context)
            .run(&work.plan, work.node)
            .unwrap();
        let before = HeapStats::get();
        {
            let mut file = work.worker.file()(&mut work.input, &mut work.context);
            for _ in 0_usize..8 {
                file.run(&work.plan, work.node).unwrap();
            }
        }
        let after = HeapStats::get();
        assert_eq!(after.total_blocks, before.total_blocks);
        assert_eq!(after.curr_bytes, before.curr_bytes);
    }
}
