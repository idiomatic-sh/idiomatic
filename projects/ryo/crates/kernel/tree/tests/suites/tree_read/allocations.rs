use crate::builder;
use dhat::Profiler;
use instrumentation::Off;
use ryo_tree::trees::interface::TreesServicePort as _;

#[test]
fn tree_reads_cross_no_owned_cell() {
    if !crate::isolated(concat!(module_path!(), "::tree_reads_cross_no_owned_cell")) {
        return;
    }
    let _prof = Profiler::builder().testing().build();
    for n in [256, 1024] {
        let mut tree = crate::trees(Off).empty();
        builder::token_file(&mut tree, n);
        let before = crate::blocks();
        let before_live = crate::live_bytes();
        builder::read(&tree, n);
        assert_eq!(crate::blocks() - before, 0);
        assert_eq!(crate::live_bytes(), before_live);
    }
}
