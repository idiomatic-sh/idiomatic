//! Unit cases for `BindingsService`.

use super::interface::BindingsServicePort as _;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::model::types::{BoundName, WordBuffer};
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort as _;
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
    let mut sink = crate::factory::tree_readers(crate::fixtures::contract::QuietKit)
        .1
        .word_sink(&mut dict, &mut buf);
    let sym = reader().certainty(&mut sink, &candidates);
    let word = crate::factory::tree_readers(crate::fixtures::contract::QuietKit)
        .1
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

/// Construct the reader with its production dependencies.
fn reader() -> impl super::interface::BindingsServicePort {
    let instruments = crate::fixtures::contract::QuietKit;
    let views = crate::domain::file_view::factory::new(instruments);
    let syntax = crate::domain::syntax_reading::factory::new(instruments, views.clone());
    let names = crate::domain::name_facts::factory::new(instruments, views.clone(), syntax.clone());
    let scopes =
        crate::domain::scopes::factory::new(instruments, views, syntax.clone(), names.clone());
    super::factory::new(instruments, syntax, names, scopes)
}
