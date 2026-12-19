//! Exercise both reuse of normal storage and shrinking after an oversized document.
use super::interface::BuffersServicePort;
use super::service::{
    SOFT_CAP_DECODED_BYTES, SOFT_CAP_DECODINGS, SOFT_CAP_MODEL_ITEMS, SOFT_CAP_OPEN,
};
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::file_view::types::JsonScratch;
use crate::fixtures::contract::QuietKit;
use ryo_language::Offset;
use ryo_language::walk::concepts::walk_provider::interface::WalkScratchServicePort as _;

use ryo_replay::PointProbe;

type Input = usize;
type Value = usize;
type Failure = ();
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("reset_clears_oversized_document"),
    word: Word::Succeeds,
    input: || 8192,
    expect: Expect::Value(0),
}];
fn subject(input: Input) -> Value {
    let mut service = super::factory::new(QuietKit, JsonScratch::default());
    reset(&mut service, input)
}
fn check(service: &mut impl BuffersServicePort) {
    assert_eq!(reset(service, 4), 0);
}
fn reset(service: &mut impl BuffersServicePort, size: usize) -> usize {
    let state = service.state();
    state.model.line_starts.resize(size, Offset::from(1_u32));
    state.parser.decodings.text.0.push_str("small");
    let capacity = state.parser.decodings.text.0.capacity();
    service.reset_after_file();
    let cleared = service.state();
    assert_eq!(cleared.model.line_starts, []);
    assert!(cleared.model.line_starts.capacity() <= 4096);
    assert_eq!(cleared.parser.decodings.text.0, "");
    assert_eq!(cleared.parser.decodings.text.0.capacity(), capacity);

    cleared.model.line_starts.len()
}
#[test]
fn succeeds() {
    check_worker_capacity_after_reset();
    let name = "ryo_json::domain::buffers::service::BuffersService.reset_after_file";
    let probe = PointProbe::new(name);
    let mut service = super::factory::new(probe.worker().at_point(name), JsonScratch::default());
    probe
        .verify_once(|| check(&mut service))
        .expect("one measured reset");
    cases::run(CASES, Word::Succeeds, |input| {
        Ok::<Value, Failure>(subject(input))
    });
}

/// Bound the storage retained by the entire worker after an unusually large file.
fn check_worker_capacity_after_reset() {
    let mut owner = super::factory::new(QuietKit, JsonScratch::default());
    let scratch = owner.state();
    scratch
        .parser
        .decodings
        .places
        .reserve(SOFT_CAP_DECODINGS * 8);
    scratch
        .parser
        .decodings
        .text
        .0
        .reserve(SOFT_CAP_DECODED_BYTES * 4);
    scratch.parser.open.reserve(SOFT_CAP_OPEN * 8);
    scratch.model.places.reserve(SOFT_CAP_MODEL_ITEMS * 4);
    scratch.model.line_starts.reserve(SOFT_CAP_MODEL_ITEMS * 4);
    let old_capacity = scratch.parser.decodings.places.capacity();
    scratch.parser.decodings.text.0.push_str("leftover");
    owner.reset_after_file();
    let cleared = owner.state();
    assert_eq!(
        cleared.parser.decodings,
        crate::domain::file_view::types::Decodings::default()
    );
    assert_eq!(cleared.parser.open.len(), 0);
    // Hash table capacity rounds up to a bucket count.
    assert!(cleared.parser.decodings.places.capacity() < old_capacity);
    assert!(cleared.parser.decodings.text.0.capacity() <= SOFT_CAP_DECODED_BYTES);
    assert!(cleared.parser.open.capacity() <= SOFT_CAP_OPEN);
    assert!(cleared.model.places.capacity() <= SOFT_CAP_MODEL_ITEMS);
    assert!(cleared.model.line_starts.capacity() <= SOFT_CAP_MODEL_ITEMS);
}
