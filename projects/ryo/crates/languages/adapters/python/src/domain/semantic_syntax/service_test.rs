//! Unit tests for the `semantic_syntax` service.

use super::interface::SemanticSyntax as _;

use super::types::TypingForm;
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::NameText;

type Input = &'static str;
type Value = TypingForm;
type Failure = ();

/// Case rows checking typing form classification for qualified paths.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("builtins_list_is_generic"),
        word: Word::Succeeds,
        input: || "builtins.list",
        expect: Expect::Value(TypingForm::Generic),
    },
    Case {
        name: CaseName("typing_annotated_is_annotated"),
        word: Word::Succeeds,
        input: || "typing.Annotated",
        expect: Expect::Value(TypingForm::Annotated),
    },
    Case {
        name: CaseName("typing_cast_is_cast"),
        word: Word::Succeeds,
        input: || "typing.cast",
        expect: Expect::Value(TypingForm::Cast),
    },
    Case {
        name: CaseName("unknown_path_is_other"),
        word: Word::Succeeds,
        input: || "custom.Thing",
        expect: Expect::Value(TypingForm::Other),
    },
];

/// Classifies `path` via `SemanticSyntaxService::typing_form`.
fn subject(path: Input) -> Value {
    crate::composition::semantic_syntax(
        crate::model_names(&crate::fixtures::contract::QuietKit),
        crate::fixtures::contract::QuietKit,
    )
    .typing_form(NameText::from(path))
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
