//! Unit tests for the `semantic_syntax` service.

use super::interface::SemanticSyntaxServicePort;

use super::types::TypingForm;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contracts::Projected;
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
    super::factory::new(
        crate::fixtures::contracts::spelling(),
        crate::domain::node::factory::new(),
        crate::fixtures::contract::QuietKit,
    )
    .typing_form(NameText::from(path))
}

/// A module and expression statement precede the string, then its token follows.
fn expected_projection() -> Projected<ryo_language::EmbeddedExpressionRow> {
    use crate::fixtures::contracts::{node, symbol};
    use ryo_language::{ByteSpan, FileId, Offset};
    let occurrence = node(2);
    let span = ByteSpan {
        start: Offset::from(0),
        end: Offset::from(4),
    };
    let file_id = FileId::from(0);
    let mut vocabulary = crate::fixtures::contracts::projection_words();
    Projected {
        rows: vec![ryo_language::EmbeddedExpressionRow {
            root: occurrence,
            host: node(1),
            context: symbol(&mut vocabulary, "deferred-type-expression"),
            mapping: symbol(&mut vocabulary, "whole-host"),
            file: file_id,
            span,
        }],
        partial: 0,
    }
}

/// Check the worker projection on a single string expression.
fn check(service: &impl SemanticSyntaxServicePort) {
    use crate::fixtures::syntax_files::{SyntaxFixture, literal_id};
    let expected = expected_projection();
    let source = crate::fixtures::syntax_files::PERCENT_LITERAL;
    let parsed = ruff_python_parser::parse_unchecked(
        source,
        ruff_python_parser::ParseOptions::from(ruff_python_ast::PySourceType::Python),
    );
    let fixture = SyntaxFixture::new(
        source,
        parsed.syntax(),
        ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(
            crate::fixtures::contract::QuietKit,
        )),
    );
    let file = fixture.file();
    let id = literal_id(&file);

    let mut words = crate::fixtures::contracts::projection_words();
    let mut memo = crate::domain::model_names::types::FixedWords::default();

    assert_eq!(
        service.typing_form(NameText::from("typing.cast")),
        TypingForm::Cast
    );
    assert_eq!(
        service.operand_place(std::iter::once(id), id, TypingForm::Cast, |_| {
            crate::domain::nodes::types::Category::Expression
        }),
        super::types::TypeContext::Type
    );
    let mut view = file;
    let sites = [crate::domain::model_lexical::types::EmbeddedSite {
        host: ryo_language::Position::from(1),
        first: id,
        root: id,
        mapping: ryo_language::EmbeddedMapping::WholeHost,
    }];
    view.tree.segments = &sites;

    let mut emitted = Projected::default();
    assert_ne!(emitted, expected);
    service.embedded_rows(&view, &mut memo, &mut words, &mut emitted);
    assert_eq!(emitted, expected);
    check_boundaries(service);
}

/// Keep the original boundary checks alongside the complete row comparison.
fn check_boundaries(service: &impl SemanticSyntaxServicePort) {
    crate::fixtures::syntax_files::with_file("'value'\n", &mut |file| {
        let mut words = crate::fixtures::contracts::projection_words();
        let mut memo = crate::domain::model_names::types::FixedWords::default();

        let mut rows = Projected::default();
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
        crate::fixtures::contracts::spelling(),
        crate::domain::node::factory::new(),
        crate::fixtures::contract::QuietKit,
    ));
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
