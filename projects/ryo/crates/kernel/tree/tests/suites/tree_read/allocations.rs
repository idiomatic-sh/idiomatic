use crate::builder::{read, token_file};

#[test]
fn tree_reads_cross_no_owned_cell() {
    if !crate::isolated(concat!(module_path!(), "::tree_reads_cross_no_owned_cell")) {
        return;
    }
    let _prof = dhat::Profiler::builder().testing().build();
    for n in [256, 1024] {
        let mut tree = crate::trees(instrumentation::Off).empty();
        token_file(&mut tree, n);
        let before = crate::blocks();
        let before_live = crate::live_bytes();
        read(&tree, n);
        assert_eq!(crate::blocks() - before, 0);
        assert_eq!(crate::live_bytes(), before_live);
    }
}

use ryo_tree::trees::interface::TreesServicePort as _;
