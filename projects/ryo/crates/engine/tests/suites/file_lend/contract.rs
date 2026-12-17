//! Public file_lend behavior in an admitted job.
use crate::scan_harness;
#[test]
fn each_delivery_uses_only_its_own_tree() {
    let log = scan_harness::visit_files(&[
        (b"a_fn b_fn c_fn", 0, 3),
        (b"d_fn", 0, 1),
        (b"e_fn f_fn", 0, 2),
    ]);
    for point in [
        "language.walk",
        "execute.scan.read_parse",
        "execute.scan.clear",
    ] {
        assert_eq!(log.pair(point), (3, 3), "{point}");
    }
}
