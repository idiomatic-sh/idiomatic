//! Unit cases for `NameFactsService`.

use super::interface::NameFactsServicePort as _;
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
    <&str>::from(reader().comment_content(NameText::from(raw)))
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Construct the reader with its production dependencies.
fn reader() -> impl super::interface::NameFactsServicePort {
    let instruments = crate::fixtures::contract::QuietKit;
    let views = crate::domain::file_view::factory::new(instruments);
    let syntax = crate::domain::syntax_reading::factory::new(instruments, views.clone());
    super::factory::new(instruments, views, syntax)
}
