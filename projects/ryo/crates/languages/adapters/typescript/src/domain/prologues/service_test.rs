//! Unit cases for `ProloguesService`.

use super::interface::Prologues as _;
use super::service::ProloguesService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::model::types::WordBuffer;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;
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
    let mut sink = SyntaxReadingService.word_sink(&mut dict, &mut buf);
    let sym = ProloguesService::new(
        &crate::fixtures::contract::QuietKit,
        &crate::name_facts(crate::fixtures::contract::QuietKit),
    )
    .argument(&mut sink);
    SyntaxReadingService
        .text_of(&sink, sym)
        .map_or_else(String::new, |text| <&str>::from(text).to_owned())
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
