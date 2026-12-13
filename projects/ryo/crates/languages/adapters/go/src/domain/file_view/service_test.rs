//! Tests for `FileViewService`.

use super::interface::FileView as _;
use super::types::GoFillScratch;
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::{FrozenDictionary, Intern as _, TextBytes};

/// Scenarios exercising `FileViewService`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Interns a word through `WalkWords` and reuses the dotted scratch buffer.
    WordsReuse,
}

type Input = Scenario;
type Value = &'static str;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("words_interns_and_shares_dotted_buffer"),
    word: Word::Succeeds,
    input: || Scenario::WordsReuse,
    expect: Expect::Value("ok"),
}];

fn subject(scenario: Input) -> Result<Value, Failure> {
    match scenario {
        Scenario::WordsReuse => {
            let base = FrozenDictionary::default();
            let mut dictionary = ryo_language::Dictionaries::layer(
                &ryo_language::DictionaryFactory::new(crate::fixtures::contract::QuietKit),
                &base,
            );
            let mut scratch = GoFillScratch::default();
            let words = crate::fixtures::contracts::readers()
                .views
                .words(&mut dictionary, &mut scratch);
            let first = words
                .dictionary
                .borrow_mut()
                .intern(TextBytes::from(b"fmt.Println".as_slice()));
            let second = words
                .dictionary
                .borrow_mut()
                .intern(TextBytes::from(b"fmt.Println".as_slice()));
            words.dotted.borrow_mut().0.push_str("fmt.Println");
            if first == second && words.dotted.borrow().0 == "fmt.Println" {
                Ok("ok")
            } else {
                Err(())
            }
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}
