//! Steady-state file visit memory checks.
use crate::scan_measure::{self, Paths};
#[test]
fn one_worker_releases_its_storage_on_close() {
    if !crate::isolated(concat!(
        module_path!(),
        "::one_worker_releases_its_storage_on_close"
    )) {
        return;
    }
    let _profiler = crate::profile("file_visit/storage");
    let src = scan_measure::build_source_with_rows(64);
    drop(scan_measure::measure(Paths::Same, &[(src.as_slice(), 0)]));
    let before = crate::live_bytes();
    let base_start = crate::blocks();
    drop(scan_measure::measure(
        Paths::Same,
        &[(src.as_slice(), 0); 4],
    ));
    let base = crate::blocks() - base_start;
    let quad_start = crate::blocks();
    let samples = scan_measure::measure(Paths::Same, &[(src.as_slice(), 0); 16]);
    assert!(
        crate::blocks() - quad_start < 4 * base,
        "one worker amortizes the cost of opening each job"
    );
    assert_eq!(samples[3].live, samples[15].live, "worker slots are reused");
    drop(samples);
    assert_eq!(
        crate::live_bytes(),
        before,
        "worker must release its buffers"
    );
}
