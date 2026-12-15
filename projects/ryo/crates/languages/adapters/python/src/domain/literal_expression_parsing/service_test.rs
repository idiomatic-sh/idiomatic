//! The `literal_expression_parsing` service's cases: the name of each outcome.

use super::interface::LiteralExpressionParsingServicePort;

use super::types::LiteralParseOutcome;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contracts::Projected;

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
        ryo_language::FileTrees::lookup(&ryo_language::testing::trees::factory::new(
            crate::fixtures::contract::QuietKit,
        ))
        .clone(),
        crate::fixtures::contracts::spelling(),
        crate::domain::node::factory::new(),
        crate::fixtures::contract::QuietKit,
    );
    let mut words = crate::fixtures::contracts::projection_words();
    let mut rows = Projected::default();
    crate::fixtures::syntax_files::with_file(
        crate::fixtures::syntax_files::PERCENT_LITERAL,
        &mut |file| {
            let id = crate::fixtures::syntax_files::literal_id(file);
            let answers = [
                LiteralParseOutcome::Parsed,
                LiteralParseOutcome::Malformed,
                LiteralParseOutcome::Unavailable,
            ]
            .into_iter()
            .map(|outcome| super::types::LiteralAnswer { id, outcome });
            service.parse_rows(
                file,
                answers,
                &mut words,
                &mut crate::domain::model_names::types::FixedWords::default(),
                &mut rows,
            );
        },
    );
    assert_eq!(rows.partial, 1);
    let names = rows
        .rows
        .iter()
        .map(|row| {
            let bytes: &[u8] = ryo_language::TextBytes::from(
                &words[ryo_language::TextId::from(u32::from(row.outcome))],
            )
            .into();
            std::str::from_utf8(bytes).expect("literal outcome label")
        })
        .collect::<Vec<_>>();
    Box::leak(names.join("|").into_boxed_str())
}

/// A module and expression statement precede the string, then its token follows.
fn expected_projection() -> Projected<ryo_language::LiteralExpressionParseRow> {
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
        rows: vec![ryo_language::LiteralExpressionParseRow {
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
fn check(service: &impl LiteralExpressionParsingServicePort) {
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
    assert_eq!(
        service.decoded(file.table, id),
        ryo_language::TokenText::AsWritten
    );
    let encoded_tree = crate::fixtures::syntax_files::decoded_literal();
    assert_eq!(
        service.decoded(encoded_tree.as_ref(), ryo_language::Position::from(1_u32)),
        ryo_language::TokenText::Decoded(ryo_language::NameText::from("A"))
    );

    let mut words = crate::fixtures::contracts::projection_words();
    let mut memo = crate::domain::model_names::types::FixedWords::default();

    let answers = std::iter::once(super::types::LiteralAnswer {
        id,
        outcome: LiteralParseOutcome::Malformed,
    });
    let mut emitted = Projected::default();
    assert_ne!(emitted, expected);
    service.parse_rows(&file, answers, &mut words, &mut memo, &mut emitted);
    assert_eq!(emitted, expected);
    check_boundaries(service);
}

/// Keep the original boundary checks alongside the complete row comparison.
fn check_boundaries(service: &impl LiteralExpressionParsingServicePort) {
    crate::fixtures::syntax_files::with_file("'value'\n", &mut |file| {
        let mut words = crate::fixtures::contracts::projection_words();
        let mut memo = crate::domain::model_names::types::FixedWords::default();
        let id = crate::fixtures::syntax_files::literal_id(file);

        let mut rows = Projected::default();
        let answers = [super::types::LiteralAnswer {
            id,
            outcome: LiteralParseOutcome::Parsed,
        }];
        service.parse_rows(file, answers.into_iter(), &mut words, &mut memo, &mut rows);
        assert_eq!(rows.rows.len(), 1);
        assert_eq!(
            rows.rows[0].id,
            crate::fixtures::contracts::node(u32::from(id))
        );
        assert_eq!(rows.partial, 0);
    });
}

#[test]
fn succeeds() {
    crate::fixtures::contracts::projection_point::<ryo_language::LiteralExpressionParse>(
        "ryo_python::domain::literal_expression_parsing::service::LiteralParseWriter.parse_rows",
        "literal_expression_parse",
        ryo_language::FillExtent::Whole,
        &[(
            "input.py",
            include_str!("../../../tests/fixtures/relations/literal_expression_parse/input.py"),
        )],
    );
    check(&super::factory::new(
        ryo_language::FileTrees::lookup(&ryo_language::testing::trees::factory::new(
            crate::fixtures::contract::QuietKit,
        ))
        .clone(),
        crate::fixtures::contracts::spelling(),
        crate::domain::node::factory::new(),
        crate::fixtures::contract::QuietKit,
    ));
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
