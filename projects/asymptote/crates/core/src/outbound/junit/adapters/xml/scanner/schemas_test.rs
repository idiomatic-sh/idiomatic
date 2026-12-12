//! What the XML scanner's entity decoder and tokenizer accept and refuse.

use super::{RawTextSchema, unescape};
use crate::cases::{Case, CaseName, Expect, Selection, Word, run};

type Input = &'static str;
type Value = std::borrow::Cow<'static, str>;
type Failure = String;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("standard_entities_decode_once_without_double_unescaping"),
        word: Word::Succeeds,
        input: || "&lt;&gt;&amp;&quot;&apos;&amp;lt;",
        expect: Expect::Value(std::borrow::Cow::Borrowed("<>&\"'&lt;")),
    },
    Case {
        name: CaseName("decimal_and_hex_character_references_decode"),
        word: Word::Succeeds,
        input: || "&#65;&#x42;&#X43;",
        expect: Expect::Value(std::borrow::Cow::Borrowed("ABC")),
    },
    Case {
        name: CaseName("unterminated_entity_is_refused"),
        word: Word::Refuses,
        input: || "a &amp b",
        expect: Expect::Refusal(|actual| {
            if actual.contains("entity") {
                Selection::Matches
            } else {
                Selection::Differs
            }
        }),
    },
    Case {
        name: CaseName("zero_codepoint_character_reference_is_refused"),
        word: Word::Refuses,
        input: || "&#0;",
        expect: Expect::Refusal(|actual| {
            if actual.contains("entity") {
                Selection::Matches
            } else {
                Selection::Differs
            }
        }),
    },
];

fn subject(raw: Input) -> Result<Value, Failure> {
    let via_try = String::try_from(RawTextSchema(raw))?;
    let direct = unescape(raw)?;
    assert_eq!(via_try, direct, "TryFrom and unescape must agree");
    Ok(std::borrow::Cow::Owned(direct))
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    run(CASES, Word::Refuses, subject);
}
