//! Exercise both reuse of normal storage and shrinking after an oversized document.
use super::interface::BuffersServicePort;
use super::service::{SOFT_CAP_DECODED_BYTES, SOFT_CAP_ITEMS, SOFT_CAP_LINE_STARTS};
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::file_view::types::WorkerScratch;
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
    let mut service = super::factory::new(QuietKit, WorkerScratch::<()>::default());
    reset(&mut service, input)
}
fn check(service: &mut impl BuffersServicePort) {
    assert_eq!(reset(service, 4), 0);
}
fn reset(service: &mut impl BuffersServicePort, size: usize) -> usize {
    let state = service.state();
    state.view.line_starts.resize(size, Offset::from(1_u32));
    state.parser.decodings.text.0.push_str("small");
    let capacity = state.parser.decodings.text.0.capacity();
    service.reset_after_file();
    let cleared = service.state();
    assert_eq!(cleared.view.line_starts, []);
    assert!(cleared.view.line_starts.capacity() <= SOFT_CAP_LINE_STARTS);
    assert_eq!(cleared.parser.decodings.text.0, "");
    assert_eq!(cleared.parser.decodings.text.0.capacity(), capacity);

    cleared.view.line_starts.len()
}
#[test]
fn succeeds() {
    check_worker_capacity_after_reset();
    let name = "ryo_toml::domain::buffers::service::BuffersService.reset_after_file";
    let probe = PointProbe::new(name);
    let mut service = super::factory::new(
        probe.worker().at_point(name),
        WorkerScratch::<()>::default(),
    );
    probe
        .verify_once(|| check(&mut service))
        .expect("one measured reset");
    cases::run(CASES, Word::Succeeds, |input| {
        Ok::<Value, Failure>(subject(input))
    });
}

/// Exercise the decoded strings and model after a large input.
fn check_worker_capacity_after_reset() {
    let mut owner = super::factory::new(QuietKit, WorkerScratch::<()>::default());
    let state = owner.state();
    state
        .parser
        .decodings
        .text
        .0
        .push_str(&"x".repeat(SOFT_CAP_DECODED_BYTES * 2));
    state.parser.decodings.places.reserve(SOFT_CAP_ITEMS * 4);
    let capacity = state.parser.decodings.places.capacity();
    state.view.model.entries.reserve(SOFT_CAP_ITEMS * 4);
    owner.reset_after_file();
    let cleared = owner.state();
    assert!(cleared.parser.decodings.places.capacity() < capacity);
    assert_eq!(cleared.parser.decodings.text.0, "");
    assert!(cleared.parser.decodings.text.0.capacity() <= SOFT_CAP_DECODED_BYTES);
    assert!(cleared.view.model.entries.capacity() <= SOFT_CAP_ITEMS);
}
