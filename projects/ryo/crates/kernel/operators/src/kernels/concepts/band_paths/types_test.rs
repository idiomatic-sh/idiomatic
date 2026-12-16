//! Probe loans retain the reader pair and contribute to one publication stream.
use super::types::{BandAttempt, MatchedPair};
use ryo_table::table::types::RowNumber;

#[test]
fn nested_probe_and_parent_publish_into_the_same_stream() {
    let left = RowNumber::from(7);
    let right = RowNumber::from(2);
    let rows = [left, right];
    let mut emitted = Vec::new();
    let parent = BandAttempt::from((&rows, &mut emitted));
    let nested = BandAttempt::from((parent.read, &mut *parent.write));
    nested.write.push(MatchedPair {
        left: nested.read[0],
        right: nested.read[1],
    });
    parent.write.push(MatchedPair {
        left: parent.read[1],
        right: parent.read[0],
    });
    assert_eq!(emitted.len(), 2);
    assert_eq!([emitted[0].left, emitted[0].right], [left, right]);
    assert_eq!([emitted[1].left, emitted[1].right], [right, left]);
    emitted.sort_unstable();
    assert_eq!([emitted[0].left, emitted[0].right], [right, left]);
}
