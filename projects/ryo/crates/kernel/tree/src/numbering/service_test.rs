//! Sequential ordinals include deferred token children.
use crate::{FileTrees as _, TreeRead as _, tree_write::service_test::small};
#[test]
fn ordinals_include_deferred_tokens() {
    let mut tree = crate::tree_write::service_test::trees(instrumentation::Off).empty();
    let mut writer_state = small(&mut tree);
    let read = writer_state.finished();
    assert_eq!(
        [2, 1, 4].map(|i| u32::from(read.ordinal_of(i.into()))),
        [0, 1, 2]
    );
}

#[test]
fn a_new_grammar_bucket_keeps_writes_in_encounter_order() {
    let mut buckets = Vec::new();
    super::service::list(&mut buckets, 3, 9.into());
    super::service::list(&mut buckets, 3, 6.into());
    assert_eq!(buckets.len(), 4);
    assert_eq!(buckets[2], []);
    assert_eq!(buckets[3], [9.into(), 6.into()]);
}

use crate::tree_write::interface::TreePublication as _;
