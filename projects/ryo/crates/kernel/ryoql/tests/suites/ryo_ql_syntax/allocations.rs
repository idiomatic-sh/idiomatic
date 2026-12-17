//! Count the allocations owned by checked standalone bundle construction.
use dhat::HeapStats;
use dhat::Profiler;
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::ryo_ql_syntax::errors::QueryBundleError;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;

#[test]
fn borrowed_standalone_allocations() {
    if !crate::isolated(concat!(module_path!(), "::borrowed_standalone_allocations")) {
        return;
    }
    let _profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    let empty = RyoQlQuery::try_from(QueryView::from("  "));
    let after_blank = HeapStats::get().total_blocks;
    let bundle = RyoQlQuery::try_from(QueryView::from("query")).expect("nonblank source");
    let after_bundle = HeapStats::get().total_blocks;
    assert_eq!(empty, Err(QueryBundleError::BlankQuery));
    assert_eq!(
        after_blank - before.total_blocks,
        0,
        "blank roots need no storage"
    );
    assert_eq!(
        after_bundle - after_blank,
        3,
        "shared source id, original text and empty catalog"
    );
    drop(std::hint::black_box(bundle));
    assert_eq!(
        HeapStats::get().curr_bytes,
        before.curr_bytes,
        "dropping standalone bundle releases all retained heap bytes"
    );
}
