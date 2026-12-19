//! Public demand behavior in an admitted job.
use crate::scan_harness;
#[test]
fn independent_selections_are_interned_once() {
    let log = scan_harness::visit_files(&[
        (b"a_fn", 0, 1),
        (b"b_fn", 0, 1),
        (b"c_fn", 1, 1),
        (b"d_fn", 0, 1),
    ]);
    assert_eq!(
        log.outcomes("execute.scan.demand"),
        ["computed", "reused", "computed", "reused"]
    );
}
