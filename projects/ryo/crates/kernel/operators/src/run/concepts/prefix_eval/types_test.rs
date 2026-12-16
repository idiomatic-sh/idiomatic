//! A kind bucket writes through the current file loan without disturbing other queues.
use super::types::KindState;
use crate::prefix::types::{
    MatcherEvalStatus, MatcherFileState, PrefixEpoch, PrefixHit, PrefixScratch,
};
use crate::prepare::concepts::prefix::types::{PrefixFingerprint, PrefixMatcherId};
use ryo_table::table::types::Position;

#[test]
fn bucket_changes_are_visible_to_the_file_without_consuming_other_matchers() {
    let mut file = PrefixScratch {
        active_epoch: PrefixEpoch(9),
        active_marks: vec![PrefixEpoch(9)],
        states: vec![MatcherFileState::default()],
        union_active: vec![PrefixMatcherId(1)],
        pattern_active: vec![PrefixMatcherId(2)],
        ..PrefixScratch::default()
    };
    let bucket = KindState::from(&mut file);
    assert_eq!(bucket.active_epoch, PrefixEpoch(9));
    assert_eq!(bucket.active_marks, [PrefixEpoch(9)]);
    bucket.states[0].status = MatcherEvalStatus::HitsOwn;
    bucket.hit_positions.push(7.into());
    bucket.multi_hits.push(PrefixHit {
        matcher: PrefixMatcherId(0),
        position: 8.into(),
    });
    bucket.kind_active.push(PrefixMatcherId(0));
    bucket.dispatch_cache.fingerprint = PrefixFingerprint(42);
    assert_eq!(file.states[0].status, MatcherEvalStatus::HitsOwn);
    assert_eq!(file.hit_positions, [Position::from(7)]);
    assert_eq!(file.multi_hits[0].position, Position::from(8));
    assert_eq!(file.kind_active, [PrefixMatcherId(0)]);
    assert_eq!(file.dispatch_cache.fingerprint, PrefixFingerprint(42));
    assert_eq!(file.union_active, [PrefixMatcherId(1)]);
    assert_eq!(file.pattern_active, [PrefixMatcherId(2)]);
}
