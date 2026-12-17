//! Exercise both reuse of normal storage and shrinking after an oversized document.
use super::interface::BuffersServicePort;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::file_view::types::{MarkdownScratch, TextSlice, TokenSpan};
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
    let mut service = super::factory::new(QuietKit, MarkdownScratch::default());
    reset(&mut service, input)
}
fn check(service: &mut impl BuffersServicePort) {
    assert_eq!(reset(service, 4), 0);
}
fn reset(service: &mut impl BuffersServicePort, size: usize) -> usize {
    let state = service.state();
    state.parser.decodings.text.0.push_str(&"text".repeat(size));
    let _previous = state.parser.decodings.places.insert(
        TokenSpan {
            start: 0_u32.into(),
            end: 4_u32.into(),
        },
        TextSlice {
            start: 0_usize.into(),
            end: 4_usize.into(),
        },
    );
    state.line_starts.resize(size, Offset::from(1_u32));
    state.parser.walk.pending_text.0.push_str("small");
    let capacity = state.parser.walk.pending_text.0.capacity();
    service.reset_after_file();
    let cleared = service.state();
    assert_eq!(cleared.line_starts, []);
    assert_eq!(cleared.parser.decodings.text.0, "");
    assert!(cleared.parser.decodings.text.0.capacity() <= 16384);
    assert!(cleared.parser.decodings.places.is_empty());
    assert!(cleared.line_starts.capacity() <= 4096);
    assert_eq!(cleared.parser.walk.pending_text.0, "");
    assert_eq!(cleared.parser.walk.pending_text.0.capacity(), capacity);

    cleared.line_starts.len()
}
#[test]
fn succeeds() {
    let name = "ryo_markdown::domain::buffers::service::BuffersService.reset_after_file";
    let probe = PointProbe::new(name);
    let mut service =
        super::factory::new(probe.worker().at_point(name), MarkdownScratch::default());
    probe
        .verify_once(|| check(&mut service))
        .expect("one measured reset");
    cases::run(CASES, Word::Succeeds, |input| {
        Ok::<Value, Failure>(subject(input))
    });
}
