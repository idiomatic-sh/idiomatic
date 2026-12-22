//! Source spans and composite names remain readable after the buffer grows.
use super::interface::SpellingServicePort;
use super::types::{Names, RustSpelling};
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::types::ByteSlice;
use ryo_language::{ByteSpan, NameText, Offset};
use ryo_replay::PointProbe;

type Input = &'static str;
type Value = bool;
type Failure = ();
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("composite_names_use_byte_offsets"),
    word: Word::Succeeds,
    input: || "Δ",
    expect: Expect::Value(true),
}];

fn check(reader: &impl SpellingServicePort, raw: Input) -> Value {
    let mut names = Names::default();
    let source = ByteSlice::from(raw.as_bytes());
    let token = RustSpelling::Source(ByteSpan {
        start: Offset::from(0),
        end: Offset::from(2),
    });
    let start = reader.begin_name(&names);
    reader.push_name(&mut names, source, token);
    reader.push_text(&mut names, NameText::from("::x"));
    let path = reader.end_name(&names, start);
    reader.push_name(&mut names, source, path);
    assert_eq!(names.text.0, "Δ::xΔ::x");
    assert_eq!(
        reader.text_of(&names, source, RustSpelling::Missing),
        SymbolText::NoBytes
    );
    assert_eq!(
        reader.text_of(&names, source, token),
        SymbolText::Text(raw.into())
    );
    reader.text_of(&names, source, path) == SymbolText::Text("Δ::x".into())
}

fn subject(input: Input) -> Value {
    let reader = super::factory::new(QuietKit);
    check(&reader, input)
}

#[test]
fn succeeds() {
    let name = "ryo_rust::domain::spelling::service::SpellingService.end_name";
    let probe = PointProbe::new(name);
    let reader = super::factory::new(probe.worker().at_point(name));
    probe
        .verify_once(|| {
            let _checked = check(&reader, "Δ");
        })
        .expect("one measured operation");
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
