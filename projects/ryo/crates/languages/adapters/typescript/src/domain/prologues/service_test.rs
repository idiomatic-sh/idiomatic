//! Unit cases for `ProloguesService`.

use super::interface::ProloguesServicePort as _;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::model::types::WordBuffer;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort as _;
use ryo_language::FrozenDictionary;

type Input = ();
type Value = String;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("directive_argument_is_empty_text"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value(String::new()),
}];

fn subject((): ()) -> String {
    let mut dict = ryo_language::Dictionaries::layer(
        &ryo_language::DictionaryFactory::new(crate::fixtures::contract::QuietKit),
        &FrozenDictionary::default(),
    );
    let mut buf = WordBuffer::default();
    let mut sink = crate::factory::tree_readers(crate::fixtures::contract::QuietKit)
        .1
        .word_sink(&mut dict, &mut buf);
    let sym = reader().argument(&mut sink);
    crate::factory::tree_readers(crate::fixtures::contract::QuietKit)
        .1
        .text_of(&sink, sym)
        .map_or_else(String::new, |text| <&str>::from(text).to_owned())
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Construct the reader with its production dependencies.
fn reader() -> impl super::interface::ProloguesServicePort {
    let instruments = crate::fixtures::contract::QuietKit;
    let views = crate::domain::file_view::factory::new(instruments);
    let syntax = crate::domain::syntax_reading::factory::new(instruments, views.clone());
    let names = crate::domain::name_facts::factory::new(instruments, views.clone(), syntax.clone());
    super::factory::new(instruments, views, syntax, names)
}
