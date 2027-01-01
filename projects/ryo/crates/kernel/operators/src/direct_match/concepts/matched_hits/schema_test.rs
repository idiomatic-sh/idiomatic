//! Sibling proof for `matched_hits::schema` capacity conversion.

use super::schema::MatchedHits;
use ryo_relations::table::types::Count;

#[test]
fn matched_hits_from_count_reserves_header_capacity_without_entries() {
    let empty: MatchedHits<u32> = MatchedHits::from(Count(0));
    assert!(empty.headers.is_empty());
    assert!(empty.bindings.is_empty());
    assert!(empty.anc_counts.is_empty());
    assert_eq!(empty.headers.capacity(), 0);

    let reserved: MatchedHits<u32> = MatchedHits::from(Count(8));
    assert!(reserved.headers.is_empty());
    assert!(reserved.headers.capacity() >= 8);
}
