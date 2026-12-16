//! Union settlement writes through to the file's matcher states.
use super::types::UnionState;
use crate::prefix::types::{MatcherEvalStatus, MatcherFileState, PrefixEpoch, PrefixScratch};
use crate::prepare::concepts::prefix::types::PrefixMatcherId;

#[test]
fn settling_one_union_leaves_the_remaining_queue_and_pattern_work_intact() {
    let mut file = PrefixScratch {
        file_epoch: PrefixEpoch(17),
        states: vec![MatcherFileState::default(); 2],
        union_active: vec![PrefixMatcherId(0), PrefixMatcherId(1)],
        pattern_active: vec![PrefixMatcherId(2)],
        ..PrefixScratch::default()
    };
    let pending = UnionState::from(&mut file);
    assert_eq!(pending.file_epoch, PrefixEpoch(17));
    assert_eq!(pending.union_active.pop(), Some(PrefixMatcherId(1)));
    pending.states[1].status = MatcherEvalStatus::EmptyOwn;
    assert_eq!(file.states[1].status, MatcherEvalStatus::EmptyOwn);
    assert_eq!(file.states[0].status, MatcherEvalStatus::Unevaluated);
    assert_eq!(file.union_active, [PrefixMatcherId(0)]);
    assert_eq!(file.pattern_active, [PrefixMatcherId(2)]);
}
