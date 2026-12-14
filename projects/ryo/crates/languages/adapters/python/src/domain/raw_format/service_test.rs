//! The `raw_format` service's cases: the body of a raw token.

use super::interface::RawFormat as _;
use super::interface::RawFormatServicePort;
use super::service::RawFormatService;
use super::types::RawFormatToken;
use crate::cases::{Case, CaseName, Expect, Word, run};

/// A raw string token.
type Input = &'static str;
/// The body, as text.
type Value = &'static str;
/// Nothing is refused.
type Failure = ();

/// The rows of this concept's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_bytes_token_has_no_format_body"),
        word: Word::Succeeds,
        input: || "rb'%d'",
        expect: Expect::Value("None"),
    },
    Case {
        name: CaseName("a_triple_quoted_token_has_its_inner_body"),
        word: Word::Succeeds,
        input: || "'''%s'''",
        expect: Expect::Value("Some(\"%s\")"),
    },
];

fn subject(token: Input) -> &'static str {
    Box::leak(
        format!(
            "{:?}",
            RawFormatService
                .body(RawFormatToken(token))
                .map(|each| each.0)
        )
        .into_boxed_str(),
    )
}

/// A string whose original token could not be read.
struct UnavailableSegment(bool);

impl super::interface::SegmentStream for UnavailableSegment {
    fn next_segments(&mut self) -> Option<super::types::RawSegments<'_>> {
        std::mem::take(&mut self.0).then(|| super::types::RawSegments {
            id: ryo_language::Position::from(0),
            tokens: &[],
            parses: &[],
        })
    }
}

/// Check the worker projection on a single string expression.
fn check(service: &impl RawFormatServicePort) {
    crate::fixtures::syntax_files::with_file("'value'\n", &mut |file| {
        let mut words = crate::fixtures::contracts::projection_words();
        let mut memo = crate::domain::model_names::types::FixedWords::default();

        let mut rows = crate::fixtures::contracts::Projected::default();
        service.field_rows(
            UnavailableSegment(true),
            file,
            &mut words,
            &mut memo,
            &mut rows,
        );
        assert_eq!(rows.rows.len(), 0);
        assert_eq!(rows.partial, 1);
    });
}

#[test]
fn succeeds() {
    crate::fixtures::contracts::projection_point::<ryo_language::RawFormatField>(
        "ryo_python::domain::raw_format::service::RawFieldWriter.field_rows",
        "raw_format_field",
        ryo_language::FillExtent::Whole,
        &[(
            "input.py",
            include_str!("../../../tests/fixtures/relations/raw_format_field/input.py"),
        )],
    );
    check(&super::factory::new(
        crate::domain::node::factory::new(),
        crate::fixtures::contract::QuietKit,
    ));
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
