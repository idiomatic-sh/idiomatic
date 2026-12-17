//! Exercise both reuse of normal storage and shrinking after an oversized document.
use super::interface::BuffersServicePort;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::file_view::types::HtmlScratch;
use crate::fixtures::contract::QuietKit;
use ryo_language::Offset;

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
    let mut service = super::factory::new(QuietKit, HtmlScratch::default());
    reset(&mut service, input)
}
fn check(service: &mut impl BuffersServicePort) {
    assert_eq!(reset(service, 4), 0);
}
fn reset(service: &mut impl BuffersServicePort, size: usize) -> usize {
    let state = service.state();
    state.line_starts.resize(size, Offset::from(1_u32));
    state.text_scratch.0.push_str(&"word".repeat(size));
    // Compare with the allocator's shrink_to result, which can exceed its requested size.
    let mut lines = Vec::<Offset>::with_capacity(state.line_starts.capacity());
    lines.shrink_to(4096);
    let mut text = String::with_capacity(state.text_scratch.0.capacity());
    text.shrink_to(16 * 1024);
    service.reset_after_file();
    let cleared = service.state();
    assert_eq!(cleared.line_starts, []);
    assert_eq!(cleared.line_starts.capacity(), lines.capacity());
    assert_eq!(cleared.text_scratch.0, "");
    assert_eq!(cleared.text_scratch.0.capacity(), text.capacity());

    cleared.line_starts.len()
}
#[test]
fn succeeds() {
    let name = "ryo_html::domain::buffers::service::BuffersService.reset_after_file";
    let probe = PointProbe::new(name);
    let mut service = super::factory::new(probe.worker().at_point(name), HtmlScratch::default());
    probe
        .verify_once(|| check(&mut service))
        .expect("one measured reset");
    cases::run(CASES, Word::Succeeds, |input| {
        Ok::<Value, Failure>(subject(input))
    });
}
