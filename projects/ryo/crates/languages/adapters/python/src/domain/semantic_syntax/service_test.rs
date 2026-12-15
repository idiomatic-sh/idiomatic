//! Unit tests for the `semantic_syntax` service.
use super::interface::SemanticSyntaxServicePort;
use super::types::TypingForm;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::model_lexical::types::EmbeddedSite;
use crate::domain::model_names::types::FixedWords;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts::{Projected, symbol};
use crate::fixtures::syntax_files::SyntaxFixture;
use crate::fixtures::{contracts, syntax_files};
use ruff_python_ast::PySourceType;
use ruff_python_parser::ParseOptions;
use ryo_language::{
    ByteSpan, EmbeddedExpression, EmbeddedExpressionRow, EmbeddedMapping, FileId, FileTrees,
    FillExtent, NameText, Offset, Position,
};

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
        contracts::spelling(),
        crate::domain::node::factory::new(),
        QuietKit,
    )
    .typing_form(NameText::from(path))
}

/// A module and expression statement precede the string, then its token follows.
fn expected_projection() -> Projected<EmbeddedExpressionRow> {
    let occurrence = contracts::node(2);
    let span = ByteSpan {
        start: Offset::from(0),
        end: Offset::from(4),
    };
    let file_id = FileId::from(0);
    let mut vocabulary = contracts::projection_words();
    Projected {
        rows: vec![EmbeddedExpressionRow {
            root: occurrence,
            host: contracts::node(1),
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
    let expected = expected_projection();
    let source = syntax_files::PERCENT_LITERAL;
    let parsed =
        ruff_python_parser::parse_unchecked(source, ParseOptions::from(PySourceType::Python));
    let fixture = SyntaxFixture::new(
        source,
        parsed.syntax(),
        FileTrees::empty(&ryo_language::testing::trees::factory::new(QuietKit)),
    );
    let file = fixture.file();
    let id = syntax_files::literal_id(&file);

    let mut words = contracts::projection_words();
    let mut memo = FixedWords::default();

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
    let sites = [EmbeddedSite {
        host: Position::from(1),
        first: id,
        root: id,
        mapping: EmbeddedMapping::WholeHost,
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
    syntax_files::with_file("'value'\n", &mut |file| {
        let mut words = contracts::projection_words();
        let mut memo = FixedWords::default();

        let mut rows = Projected::default();
        service.embedded_rows(file, &mut memo, &mut words, &mut rows);
        assert_eq!(rows.rows.len(), 0);
        assert_eq!(rows.partial, 0);
    });
}

#[test]
fn succeeds() {
    contracts::projection_point::<EmbeddedExpression>(
        "ryo_python::domain::semantic_syntax::service::EmbeddedExpressionWriter.embedded_rows",
        "embedded_expression",
        FillExtent::Asked,
        &[(
            "input.py",
            include_str!("../../../tests/fixtures/relations/embedded_expression/input.py"),
        )],
    );
    check(&super::factory::new(
        contracts::spelling(),
        crate::domain::node::factory::new(),
        QuietKit,
    ));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
