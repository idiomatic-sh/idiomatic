//! Unit cases for `VisibilitiesService`.

use super::interface::VisibilitiesServicePort as _;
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
    let ByteSpan { start, end } = reader().span(&visible);
    (u32::from(start), u32::from(end))
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Construct the reader with its production dependencies.
fn reader() -> impl super::interface::VisibilitiesServicePort {
    let instruments = crate::fixtures::contract::QuietKit;
    let views = crate::domain::file_view::factory::new(instruments);
    let syntax = crate::domain::syntax_reading::factory::new(instruments, views.clone());
    let names = crate::domain::name_facts::factory::new(instruments, views.clone(), syntax.clone());
    super::factory::new(instruments, views, syntax, names)
}
