//! Unit cases for `BindingsService`.

use super::interface::Bindings as _;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::model::types::{BoundName, WordBuffer};
use crate::domain::relations::interface::ReadBindings as _;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use ryo_language::{FrozenDictionary, Offset, Position};

type Input = usize;
type Value = &'static str;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("single_candidate_is_unique"),
        word: Word::Succeeds,
        input: || 1_usize,
        expect: Expect::Value("unique"),
    },
    Case {
        name: CaseName("multiple_candidates_are_alternative"),
        word: Word::Succeeds,
        input: || 2_usize,
        expect: Expect::Value("alternative"),
    },
];

fn subject(count: usize) -> &'static str {
    let candidates: Vec<BoundName> = (0..count)
        .map(|idx| BoundName {
            start: Offset::from(u32::try_from(idx).unwrap_or(0_u32)),
            at: Position::from(0_u32),
            redeclares: None,
        })
        .collect();
    let mut dict = ryo_language::Dictionaries::layer(
        &ryo_language::DictionaryFactory::new(crate::fixtures::contract::QuietKit),
        &FrozenDictionary::default(),
    );
    let mut buf = WordBuffer::default();
    let mut sink =
        crate::fixtures::syntax(crate::fixtures::contract::QuietKit).word_sink(&mut dict, &mut buf);
    let sym = crate::fixtures::quiet_readers()
        .bindings()
        .certainty(&mut sink, &candidates);
    let word = crate::fixtures::syntax(crate::fixtures::contract::QuietKit)
        .text_of(&sink, sym)
        .map(<&str>::from);
    if word == Some("unique") {
        "unique"
    } else {
        "alternative"
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
