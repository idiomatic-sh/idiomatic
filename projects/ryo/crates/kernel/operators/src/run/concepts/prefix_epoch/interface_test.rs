//! A wrapped epoch must not reuse a previous matcher or span result.
use super::interface::PrefixEpochServicePort;
use crate::prefix::types::{MatcherFileState, PrefixEpoch, PrefixScratch, SpanEpochs};

#[test]
fn wrapping_invalidates_matcher_and_span_epochs() {
    let mut scratch = PrefixScratch {
        file_epoch: PrefixEpoch(u32::MAX),
        states: vec![MatcherFileState {
            epoch: PrefixEpoch(1),
            ..MatcherFileState::default()
        }],
        span_epochs: SpanEpochs {
            spans_valid_own: vec![PrefixEpoch(1); 2],
            spans_invalid_own: vec![PrefixEpoch(1); 2],
            spans_valid_whole: vec![PrefixEpoch(1); 2],
            spans_invalid_whole: vec![PrefixEpoch(1); 2],
            all_spans_valid_own: PrefixEpoch(1),
            all_spans_invalid_own: PrefixEpoch(1),
            all_spans_valid_whole: PrefixEpoch(1),
            all_spans_invalid_whole: PrefixEpoch(1),
        },
        ..PrefixScratch::default()
    };
    check_wrap(&mut scratch);
    let spans = &scratch.span_epochs;
    assert_eq!(spans.spans_valid_own, [PrefixEpoch(0); 2]);
    assert_eq!(spans.spans_invalid_own, [PrefixEpoch(0); 2]);
    assert_eq!(spans.spans_valid_whole, [PrefixEpoch(0); 2]);
    assert_eq!(spans.spans_invalid_whole, [PrefixEpoch(0); 2]);
    assert_eq!(spans.all_spans_valid_own, PrefixEpoch(0));
    assert_eq!(spans.all_spans_invalid_own, PrefixEpoch(0));
    assert_eq!(spans.all_spans_valid_whole, PrefixEpoch(0));
    assert_eq!(spans.all_spans_invalid_whole, PrefixEpoch(0));
    assert_eq!(scratch.states[0].epoch, PrefixEpoch(0));
    scratch.span_epochs.spans_valid_whole[1] = PrefixEpoch(1);
    assert_eq!((&mut scratch).bump_file_epoch(), PrefixEpoch(2));
    assert_eq!(
        scratch.span_epochs.spans_valid_whole,
        [PrefixEpoch(0), PrefixEpoch(1)]
    );
}
fn check_wrap(file: impl PrefixEpochServicePort) {
    assert_eq!(file.bump_file_epoch(), PrefixEpoch(1));
}
