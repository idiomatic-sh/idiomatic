//! Unit cases for `SyntaxReadingService` and `WordSink`.

use super::interface::SyntaxReading as _;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::model::types::WordBuffer;
use ryo_language::{ByteSlice, FrozenDictionary, Intern as _, NameText, Offset, Symbol, TextBytes};

/// Scenarios testing composite name assembly and lookup in `WordSink`.
#[derive(Clone, Copy, Debug)]
enum Scenario {
    /// Building a composite name from text and span parts returns the joined string and truncates the buffer.
    CompositeName,
}

type Input = Scenario;
type Value = String;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("composite_name_assembles_and_truncates_buffer"),
    word: Word::Succeeds,
    input: || Scenario::CompositeName,
    expect: Expect::Value(String::new()),
}];

fn subject(scenario: Scenario) -> String {
    match scenario {
        Scenario::CompositeName => {
            let mut words = ryo_language::Dictionaries::layer(
                &ryo_language::DictionaryFactory::new(crate::fixtures::contract::QuietKit),
                &FrozenDictionary::default(),
            );
            let mut buf = WordBuffer::default();
            let mut sink = crate::fixtures::syntax(crate::fixtures::contract::QuietKit)
                .word_sink(&mut words, &mut buf);
            let src = ByteSlice::from(&b"alpha.beta"[..]);
            let mark =
                crate::fixtures::syntax(crate::fixtures::contract::QuietKit).begin_name(&mut sink);
            crate::fixtures::syntax(crate::fixtures::contract::QuietKit)
                .push_text(&mut sink, NameText::from("pre:"));
            crate::fixtures::syntax(crate::fixtures::contract::QuietKit).push_span(
                &mut sink,
                src,
                Offset::from(0_u32),
                Offset::from(5_u32),
            );
            let sym = crate::fixtures::syntax(crate::fixtures::contract::QuietKit)
                .end_name(&mut sink, mark);
            let got = crate::fixtures::syntax(crate::fixtures::contract::QuietKit)
                .text_of(&sink, sym)
                .map(<&str>::from);
            assert_eq!(got, Some("pre:alpha"), "composite name must match");
            assert!(sink.built.0.is_empty(), "end_name must truncate buffer");
            String::new()
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
    let mut words = ryo_language::Dictionaries::layer(
        &ryo_language::DictionaryFactory::new(crate::fixtures::contract::QuietKit),
        &FrozenDictionary::default(),
    );
    let bad = Symbol::from(u32::from(
        words.intern(TextBytes::from(b"part\xff".as_slice())),
    ));
    let mut buf = WordBuffer::default();
    let mut sink = crate::fixtures::syntax(crate::fixtures::contract::QuietKit)
        .word_sink(&mut words, &mut buf);
    let empty = crate::fixtures::syntax(crate::fixtures::contract::QuietKit)
        .derived(&mut sink, NameText::from(""));
    assert_eq!(
        crate::fixtures::syntax(crate::fixtures::contract::QuietKit).text_of(&sink, empty),
        Some(NameText::from(""))
    );
    assert_eq!(
        crate::fixtures::syntax(crate::fixtures::contract::QuietKit).text_of(&sink, bad),
        None
    );
    crate::fixtures::syntax(crate::fixtures::contract::QuietKit)
        .push_text(&mut sink, NameText::from("known"));
    crate::fixtures::syntax(crate::fixtures::contract::QuietKit).push_name(&mut sink, bad);
    assert_eq!(sink.built.0, "known");
}
