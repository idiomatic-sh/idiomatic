use crate::builder::{read, token_file};
#[test]
fn tree_reads_cross_no_owned_cell() {
    if !crate::isolated(concat!(module_path!(), "::tree_reads_cross_no_owned_cell")) {
        return;
    }
    let _prof = dhat::Profiler::builder().testing().build();
    for n in [256, 1024] {
        let mut tree = ryo_tree::FileTree::<instrumentation::Off>::default();
        token_file(&mut tree, n);
        let before = crate::blocks();
        read(&tree, n);
        assert_eq!(crate::blocks() - before, 0);
    }
}
