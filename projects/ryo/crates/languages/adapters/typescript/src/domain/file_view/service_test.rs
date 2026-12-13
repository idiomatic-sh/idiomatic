//! Unit cases for `FileViewService`.

use super::interface::FileView as _;
use super::service::FileViewService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::{FrozenDictionary, NameText};

/// Scenarios exercising `FileViewService::word`.
#[derive(Clone, Copy, Debug)]
enum Scenario {
    /// Interning the same word twice returns the same symbol.
    IdempotentIntern,
}

type Input = Scenario;
type Value = bool;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("interning_same_text_returns_identical_symbol"),
    word: Word::Succeeds,
    input: || Scenario::IdempotentIntern,
    expect: Expect::Value(true),
}];

fn subject(scenario: Scenario) -> bool {
    match scenario {
        Scenario::IdempotentIntern => {
            let mut words = ryo_language::Dictionaries::layer(
                &ryo_language::DictionaryFactory::new(crate::fixtures::contract::QuietKit),
                &FrozenDictionary::default(),
            );
            let views = FileViewService::new(
                crate::fixtures::contract::QuietKit,
                ryo_language::CellsService,
            );
            let first = views.word(&mut words, NameText::from("alpha"));
            let second = views.word(&mut words, NameText::from("alpha"));
            let third = views.word(&mut words, NameText::from("beta"));
            first == second && first != third
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
