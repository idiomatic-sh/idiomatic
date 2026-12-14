//! The `literal_expression_parsing` service's cases: the name of each outcome.

use super::interface::LiteralExpressionParsing as _;
use super::interface::LiteralExpressionParsingServicePort;
use super::service::LiteralExpressionParsingService;
use super::types::LiteralParseOutcome;
use crate::cases::{Case, CaseName, Expect, Word, run};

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
    let names: Vec<&str> = [
        LiteralParseOutcome::Parsed,
        LiteralParseOutcome::Malformed,
        LiteralParseOutcome::Unavailable,
    ]
    .into_iter()
    .map(|each| <&str>::from(LiteralExpressionParsingService.outcome_name(each)))
    .collect();
    Box::leak(names.join("|").into_boxed_str())
}

/// Check the worker projection on a single string expression.
fn check(service: &impl LiteralExpressionParsingServicePort) {
    crate::fixtures::syntax_files::with_file("'value'\n", &mut |file| {
        let mut words = crate::fixtures::contracts::projection_words();
        let mut memo = crate::domain::model_names::types::FixedWords::default();
        let id = crate::fixtures::syntax_files::literal_id(file);

        let mut rows = crate::fixtures::contracts::Projected::default();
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
        crate::domain::node::factory::new(),
        crate::fixtures::contract::QuietKit,
    ));
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
