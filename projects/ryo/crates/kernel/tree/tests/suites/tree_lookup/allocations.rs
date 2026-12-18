//! Cached postings must lend row positions directly.
use dhat::Profiler;
use instrumentation::Off;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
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
        crate::factory::token_file(&mut tree, n);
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

#[test]
fn recycled_offset_indexes_are_reused_by_shared_lookup_clones() {
    if !crate::isolated(concat!(
        module_path!(),
        "::recycled_offset_indexes_are_reused_by_shared_lookup_clones"
    )) {
        return;
    }
    let _prof = Profiler::builder().testing().build();
    let trees = crate::trees(Off);
    let shared_lookup = trees.lookup().clone();
    let mut tree = trees.empty();
    let n = 1024_u32;

    crate::factory::token_file(&mut tree, n);
    assert_eq!(
        shared_lookup.starting_at(tree.as_ref(), 0.into()).count(),
        2
    );
    assert_eq!(
        shared_lookup
            .ending_at(tree.as_ref(), (n - 1).into())
            .count(),
        2
    );

    crate::factory::token_file(&mut tree, n);
    let before = crate::blocks();
    let before_live = crate::live_bytes();
    assert_eq!(
        shared_lookup.starting_at(tree.as_ref(), 0.into()).count(),
        2
    );
    assert_eq!(
        shared_lookup
            .ending_at(tree.as_ref(), (n - 1).into())
            .count(),
        2
    );
    assert_eq!(
        crate::blocks() - before,
        0,
        "rebuilding offset indexes via a shared lookup clone after tree recycle must allocate 0 blocks"
    );
    assert_eq!(
        crate::live_bytes(),
        before_live,
        "rebuilding offset indexes via a shared lookup clone must retain 0 extra bytes"
    );

    tree.clear();
    crate::factory::token_file(&mut tree, n);
    let before_clear_reuse = crate::blocks();
    let before_clear_live = crate::live_bytes();
    assert_eq!(
        trees.lookup().starting_at(tree.as_ref(), 0.into()).count(),
        2
    );
    assert_eq!(
        trees
            .lookup()
            .ending_at(tree.as_ref(), (n - 1).into())
            .count(),
        2
    );
    assert_eq!(
        crate::blocks() - before_clear_reuse,
        0,
        "rebuilding offset indexes via trees.lookup() after tree.clear() must allocate 0 blocks"
    );
    assert_eq!(crate::live_bytes(), before_clear_live);
}
