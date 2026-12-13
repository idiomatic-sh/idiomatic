//! Unit cases for `ProloguesService`.

use super::interface::Prologues as _;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::model::types::WordBuffer;
use crate::domain::relations::interface::ReadPrologues as _;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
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
    let mut sink =
        crate::fixtures::syntax(crate::fixtures::contract::QuietKit).word_sink(&mut dict, &mut buf);
    let sym = crate::fixtures::quiet_readers()
        .prologues()
        .argument(&mut sink);
    crate::fixtures::syntax(crate::fixtures::contract::QuietKit)
        .text_of(&sink, sym)
        .map_or_else(String::new, |text| <&str>::from(text).to_owned())
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
