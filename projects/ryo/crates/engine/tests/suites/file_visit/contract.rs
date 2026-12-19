//! Public file visit behavior in an admitted job.
use crate::scan_harness;
#[test]
fn one_open_prepares_multiple_files_and_closes_once() {
    let log = scan_harness::visit_files(&[(b"a_fn", 0, 1), (b"b_fn c_fn", 0, 2)]);
    for point in [
        "execute.share",
        "execute.open.tree",
        "execute.open.seeded",
        "execute.close",
    ] {
        assert_eq!(log.pair(point), (1, 1), "{point}");
    }
    assert_eq!(log.pair("execute.scan"), (2, 2));
}
