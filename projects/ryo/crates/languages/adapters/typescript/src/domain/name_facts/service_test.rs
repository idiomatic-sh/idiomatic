//! Unit cases for `NameFactsService`.

use super::interface::NameFacts as _;
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::NameText;

type Input = &'static str;
type Value = &'static str;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("line_comment_strips_double_slash"),
        word: Word::Succeeds,
        input: || "// hello",
        expect: Expect::Value(" hello"),
    },
    Case {
        name: CaseName("block_comment_strips_delimiters"),
        word: Word::Succeeds,
        input: || "/* body */",
        expect: Expect::Value(" body "),
    },
    Case {
        name: CaseName("hashbang_strips_prefix"),
        word: Word::Succeeds,
        input: || "#!/usr/bin/env node",
        expect: Expect::Value("/usr/bin/env node"),
    },
];

fn subject(raw: Input) -> Value {
    <&str>::from(
        crate::fixtures::name_facts(crate::fixtures::contract::QuietKit)
            .comment_content(NameText::from(raw)),
    )
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
