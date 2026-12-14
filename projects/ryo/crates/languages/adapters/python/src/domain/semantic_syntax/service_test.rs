//! Unit tests for the `semantic_syntax` service.

use super::interface::SemanticSyntax as _;
use super::interface::SemanticSyntaxServicePort;
use super::service::SemanticSyntaxService;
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
    SemanticSyntaxService.typing_form(NameText::from(path))
}

/// Check the worker projection on a single string expression.
fn check(service: &impl SemanticSyntaxServicePort) {
    crate::fixtures::syntax_files::with_file("'value'\n", &mut |file| {
        let mut words = crate::fixtures::contracts::projection_words();
        let mut memo = crate::domain::model_names::types::FixedWords::default();

        let mut rows = crate::fixtures::contracts::Projected::default();
        service.embedded_rows(file, &mut memo, &mut words, &mut rows);
        assert_eq!(rows.rows.len(), 0);
        assert_eq!(rows.partial, 0);
    });
}

#[test]
fn succeeds() {
    crate::fixtures::contracts::projection_point::<ryo_language::EmbeddedExpression>(
        "ryo_python::domain::semantic_syntax::service::EmbeddedExpressionWriter.embedded_rows",
        "embedded_expression",
        ryo_language::FillExtent::Asked,
        &[(
            "input.py",
            include_str!("../../../tests/fixtures/relations/embedded_expression/input.py"),
        )],
    );
    check(&super::factory::new(
        crate::domain::node::factory::new(),
        crate::fixtures::contract::QuietKit,
    ));
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
