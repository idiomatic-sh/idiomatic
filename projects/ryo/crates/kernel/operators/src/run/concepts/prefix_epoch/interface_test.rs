//! A wrapped epoch must not reuse a previous matcher or span result.
use super::interface::PrefixEpochServicePort;
use crate::prefix::constants::SOFT_CAP_PREFIX_ACTIVE;
use crate::prefix::types::{MatcherFileState, PrefixEpoch, PrefixScratch, SpanEpochs};
use crate::prepare::concepts::prefix::types::{PrefixFingerprint, PrefixMatcherId};
use ryo_table::table::types::Position;
use std::ops::DerefMut;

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
fn check_wrap(mut file: impl PrefixEpochServicePort) {
    assert_eq!(file.bump_file_epoch(), PrefixEpoch(1));
}

#[test]
fn file_cleanup_reuses_dispatch_until_the_request_ends() {
    check(&mut PrefixScratch::default());
    check(Box::new(PrefixScratch::default()));
}

fn check(mut scratch: impl PrefixEpochServicePort + DerefMut<Target = PrefixScratch>) {
    scratch.file_epoch = PrefixEpoch(6);
    assert_eq!(scratch.bump_file_epoch(), PrefixEpoch(7));
    scratch.root_cache_fp = PrefixFingerprint(31);
    let _previous = scratch
        .root_matchers
        .insert(2.into(), Box::new([PrefixMatcherId(3)]));
    scratch.dispatch_cache.fingerprint = PrefixFingerprint(47);
    let pending = &mut scratch.desc_stack;
    pending.resize(2 * SOFT_CAP_PREFIX_ACTIVE, Position::from(2_u32));
    let large = pending.capacity();
    scratch.clear_file();
    assert_eq!(scratch.file_epoch, PrefixEpoch(8));
    assert_eq!(scratch.desc_stack, []);
    assert_eq!(scratch.desc_stack.capacity(), large);
    scratch.hit_positions.push(Position::from(3_u32));
    scratch.end_file_and_shrink();
    assert_eq!(scratch.file_epoch, PrefixEpoch(9));
    assert!(scratch.hit_positions.is_empty());
    assert!(scratch.desc_stack.capacity() < large);
    assert_eq!(scratch.root_cache_fp, PrefixFingerprint(31));
    assert_eq!(
        scratch.root_matchers[&2.into()].as_ref(),
        [PrefixMatcherId(3)]
    );
    assert_eq!(scratch.dispatch_cache.fingerprint, PrefixFingerprint(47));
    scratch.active_list.push(PrefixMatcherId(3));
    scratch.clear_request();
    assert_eq!(scratch.file_epoch, PrefixEpoch(10));
    assert!(scratch.active_list.is_empty());
    assert_eq!(scratch.root_cache_fp, PrefixFingerprint(0));
    assert_eq!(scratch.root_matchers.len(), 0);
    assert_eq!(scratch.dispatch_cache.fingerprint, PrefixFingerprint(0));
}
