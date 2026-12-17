//! Steady-state file lend memory checks.
use crate::scan_measure::{self, Paths};
#[test]
fn borrowed_file_storage_is_reusable_after_large_deliveries() {
    if !crate::isolated(concat!(
        module_path!(),
        "::borrowed_file_storage_is_reusable_after_large_deliveries"
    )) {
        return;
    }
    let _profiler = crate::profile("file_lend/storage");
    let small = scan_measure::build_source_with_rows(1);
    let large = scan_measure::build_source_with_rows(256);
    let samples = scan_measure::measure(
        Paths::Same,
        &[
            (&large, 0),
            (&small, 0),
            (&large, 0),
            (&small, 0),
            (&large, 0),
            (&small, 0),
        ],
    );
    assert_eq!(samples[2].blocks, samples[4].blocks);
    assert_eq!(
        samples[3].live, samples[5].live,
        "prior loans must not retain another copy of file words"
    );
}
