//! The `literal_expression_parsing` service's cases: the name of each outcome.
use super::interface::{
    LiteralExpressionParsingProjectionServicePort as _, LiteralExpressionParsingServicePort,
};
use super::types::{LiteralAnswer, LiteralParseOutcome};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::model_names::types::FixedWords;
use crate::fixtures::SyntaxFixture;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts::{Projected, symbol};
use crate::fixtures::{self as syntax_files, contracts};
use ruff_python_ast::PySourceType;
use ruff_python_parser::ParseOptions;
use ryo_language::ByteSpan;
use ryo_language::FileId;
use ryo_language::LiteralExpressionParse;
use ryo_language::LiteralExpressionParseRow;
use ryo_language::Offset;
use ryo_language::TextBytes;
use ryo_language::TextId;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::connection::types::FillExtent;

/// Nothing is given.
type Input = ();
/// The name of every outcome, joined by `|`.
type Value = &'static str;
/// Nothing is refused.
type Failure = ();

/// The rows of this concept's cases.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("each_outcome_has_its_name"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value("parsed|malformed|unavailable"),
}];

fn subject((): Input) -> &'static str {
    let service = super::factory::new(
        FileTrees::lookup(&ryo_provider_fixtures::trees(QuietKit)).clone(),
        contracts::spelling(),
        contracts::nodes(),
        QuietKit,
    );
    outcomes(&service)
}
/// Read all three projections from a single selected worker.
fn outcomes<S>(service: &S) -> &'static str
where
    S: LiteralExpressionParsingServicePort,
{
    let mut words = contracts::projection_words();
    let mut rows = Projected::default();
    syntax_files::with_file(syntax_files::PERCENT_LITERAL, &mut |file| {
        let id = syntax_files::literal_id(file);
        let answers = [
            LiteralParseOutcome::Parsed,
            LiteralParseOutcome::Malformed,
            LiteralParseOutcome::Unavailable,
        ]
        .into_iter()
        .map(|outcome| LiteralAnswer { id, outcome });
        S::Projection::from((service, &mut rows)).parse_rows(
            file,
            answers,
            &mut words,
            &mut FixedWords::default(),
        );
    });
    assert_eq!(rows.partial, 1);
    let names = rows
        .rows
        .iter()
        .map(|row| {
            let bytes: &[u8] = TextBytes::from(&words[TextId::from(u32::from(row.outcome))]).into();
            std::str::from_utf8(bytes).expect("literal outcome label")
        })
        .collect::<Vec<_>>();
    Box::leak(names.join("|").into_boxed_str())
}

/// A module and expression statement precede the string, then its token follows.
fn expected_projection() -> Projected<LiteralExpressionParseRow> {
    let occurrence = contracts::node(2);
    let span = ByteSpan {
        start: Offset::from(0),
        end: Offset::from(4),
    };
    let file_id = FileId::from(0);
    let mut vocabulary = contracts::projection_words();
    Projected {
        rows: vec![LiteralExpressionParseRow {
            id: occurrence,
            dialect: symbol(&mut vocabulary, "python-string-annotation"),
            outcome: symbol(&mut vocabulary, "malformed"),
            file: file_id,
            span,
        }],
        partial: 0,
    }
}

/// Check the worker projection on a single string expression.
fn check<S>(service: &S)
where
    S: LiteralExpressionParsingServicePort,
{
    let expected = expected_projection();
    let source = syntax_files::PERCENT_LITERAL;
    let parsed =
        ruff_python_parser::parse_unchecked(source, ParseOptions::from(PySourceType::Python));
    let fixture = SyntaxFixture::new(
        source,
        parsed.syntax(),
        FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit)),
    );
    let file = fixture.file();
    let id = syntax_files::literal_id(&file);
    assert_eq!(
        service.decoded(file.table, id),
        ryo_language::TokenText::AsWritten
    );
    let encoded_tree = syntax_files::decoded_literal();
    assert_eq!(
        service.decoded(encoded_tree.as_ref(), ryo_language::Position::from(1_u32)),
        ryo_language::TokenText::Decoded(ryo_language::NameText::from("A"))
    );

    let mut words = contracts::projection_words();
    let mut memo = FixedWords::default();

    let answers = std::iter::once(LiteralAnswer {
        id,
        outcome: LiteralParseOutcome::Malformed,
    });
    let mut emitted = Projected::default();
    assert_ne!(emitted, expected);
    S::Projection::from((service, &mut emitted)).parse_rows(&file, answers, &mut words, &mut memo);
    assert_eq!(emitted, expected);
    check_boundaries(service);
}

/// Keep the original boundary checks alongside the complete row comparison.
fn check_boundaries<S>(service: &S)
where
    S: LiteralExpressionParsingServicePort,
{
    syntax_files::with_file("'value'\n", &mut |file| {
        let mut words = contracts::projection_words();
        let mut memo = FixedWords::default();
        let id = syntax_files::literal_id(file);

        let mut rows = Projected::default();
        let answers = [LiteralAnswer {
            id,
            outcome: LiteralParseOutcome::Parsed,
        }];
        S::Projection::from((service, &mut rows)).parse_rows(
            file,
            answers.into_iter(),
            &mut words,
            &mut memo,
        );
        assert_eq!(rows.rows.len(), 1);
        assert_eq!(rows.rows[0].id, contracts::node(u32::from(id)));
        assert_eq!(rows.partial, 0);
    });
}

#[test]
fn succeeds() {
    contracts::projection_point::<LiteralExpressionParse>(
        "ryo_python::domain::literal_expression_parsing::service::LiteralParseWriter.parse_rows",
        "literal_expression_parse",
        FillExtent::Whole,
        &[(
            "input.py",
            include_str!("../../../tests/fixtures/relations/literal_expression_parse/input.py"),
        )],
    );
    check(&super::factory::new(
        FileTrees::lookup(&ryo_provider_fixtures::trees(QuietKit)).clone(),
        contracts::spelling(),
        contracts::nodes(),
        QuietKit,
    ));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
