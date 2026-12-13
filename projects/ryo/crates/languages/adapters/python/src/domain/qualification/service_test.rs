//! The `qualification` service's cases: the builtin catalog answers for builtins only.

use super::interface::BuiltinCatalog as _;
use super::service::QualificationService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::NameText;

/// A name.
type Input = &'static str;
/// Whether the catalog knows it.
type Value = bool;
/// Nothing is refused.
type Failure = ();

/// The rows of this concept's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_builtin_is_in_the_catalog"),
        word: Word::Succeeds,
        input: || "exec",
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("another_name_is_not"),
        word: Word::Succeeds,
        input: || "not_a_builtin_name",
        expect: Expect::Value(false),
    },
];

fn subject(name: Input) -> bool {
    QualificationService
        .builtin_named(NameText::from(name))
        .is_some()
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
