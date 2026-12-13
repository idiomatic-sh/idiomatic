//! Unit cases for `VisibilitiesService`.

use super::interface::Visibilities as _;
use super::service::VisibilitiesService;
use super::types::Visible;
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::{ByteSpan, Offset, Position};

type Input = ();
type Value = (u32, u32);
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("visible_span_preserves_start_and_end_offsets"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value((4_u32, 10_u32)),
}];

fn subject((): Input) -> Value {
    let visible = Visible {
        holder: Position::from(0_u32),
        occurrence: Position::from(1_u32),
        declaration: Position::from(2_u32),
        from: Offset::from(4_u32),
        to: Offset::from(10_u32),
    };
    let ByteSpan { start, end } = VisibilitiesService::new(
        &crate::fixtures::contract::QuietKit,
        &crate::name_facts(crate::fixtures::contract::QuietKit),
    )
    .span(&visible);
    (u32::from(start), u32::from(end))
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
