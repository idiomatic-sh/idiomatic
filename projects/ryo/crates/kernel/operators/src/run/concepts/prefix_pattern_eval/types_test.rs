//! A worker lends only the current file's pattern buffers to a deferred evaluation.
use super::types::PatternState;
use crate::prefix::types::{MatcherEvalStatus, MatcherFileState, PrefixEpoch, PrefixScratch};
use crate::prepare::concepts::prefix::types::PrefixMatcherId;

#[test]
fn pattern_updates_reach_the_file_without_retiring_other_worklists() {
    let mut file = PrefixScratch {
        file_epoch: PrefixEpoch(4),
        states: vec![MatcherFileState::default()],
        pattern_active: vec![PrefixMatcherId(0)],
        union_active: vec![PrefixMatcherId(1)],
        ..PrefixScratch::default()
    };
    let loan = PatternState::from(&mut file);
    assert_eq!(loan.file_epoch, PrefixEpoch(4));
    loan.states[0].status = MatcherEvalStatus::HitsOwn;
    loan.hit_positions.push(7_u32.into());
    loan.pattern_active.clear();
    loan.desc_stack.0.push(2_u32.into());
    assert_eq!(file.states[0].status, MatcherEvalStatus::HitsOwn);
    assert_eq!(file.hit_positions, [7_u32.into()]);
    assert_eq!(file.pattern_active, []);
    assert_eq!(file.union_active, [PrefixMatcherId(1)]);
    assert_eq!(file.desc_stack.0, [2_u32.into()]);
}
