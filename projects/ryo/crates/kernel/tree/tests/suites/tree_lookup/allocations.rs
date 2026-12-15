//! Cached postings must lend row positions directly.
use dhat::Profiler;
use instrumentation::Off;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort as _;
use ryo_tree::trees::interface::TreesServicePort as _;
#[test]
fn cached_offsets_borrow_postings() {
    if !crate::isolated(concat!(module_path!(), "::cached_offsets_borrow_postings")) {
        return;
    }
    let _prof = Profiler::builder().testing().build();
    let trees = crate::trees(Off);
    let mut tree = trees.empty();
    for n in [256, 1024] {
        crate::builder::token_file(&mut tree, n);
        let warm = trees.lookup().starting_at(tree.as_ref(), 0.into()).count();
        assert_eq!(warm, 2);
        let before = crate::blocks();
        let before_live = crate::live_bytes();
        for at in 1..n - 1 {
            assert_eq!(
                trees.lookup().starting_at(tree.as_ref(), at.into()).next(),
                Some((at + 1).into())
            );
        }
        assert_eq!(crate::blocks(), before);
        assert_eq!(crate::live_bytes(), before_live);
    }
}
