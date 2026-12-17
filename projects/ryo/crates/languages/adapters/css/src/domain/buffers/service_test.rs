//! Exercise both reuse of normal storage and shrinking after an oversized stylesheet.
use super::interface::BuffersServicePort;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::file_view::types::CssScratch;
use crate::fixtures::contract::QuietKit;
use ryo_language::Offset;

use ryo_replay::PointProbe;

type Input = usize;
type Value = usize;
type Failure = ();
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("reset_clears_oversized_stylesheet"),
    word: Word::Succeeds,
    input: || 8192,
    expect: Expect::Value(0),
}];
fn subject(input: Input) -> Value {
    let mut service = super::factory::new(QuietKit, CssScratch::default());
    reset(&mut service, input)
}
fn check(service: &mut impl BuffersServicePort) {
    assert_eq!(reset(service, 4), 0);
}
fn reset(service: &mut impl BuffersServicePort, size: usize) -> usize {
    let state = service.state();
    state.line_starts.resize(size, Offset::from(1_u32));
    state.parser.url_text.0.push_str("small");
    let capacity = state.parser.url_text.0.capacity();
    service.reset_after_file();
    let cleared = service.state();
    assert_eq!(cleared.line_starts, []);
    assert!(cleared.line_starts.capacity() <= 4096);
    assert_eq!(cleared.parser.url_text.0, "");
    assert_eq!(cleared.parser.url_text.0.capacity(), capacity);

    cleared.line_starts.len()
}
#[test]
fn succeeds() {
    let name = "ryo_css::domain::buffers::service::BuffersService.reset_after_file";
    let probe = PointProbe::new(name);
    let mut service = super::factory::new(probe.worker().at_point(name), CssScratch::default());
    probe
        .verify_once(|| check(&mut service))
        .expect("one measured reset");
    cases::run(CASES, Word::Succeeds, |input| {
        Ok::<Value, Failure>(subject(input))
    });
}
