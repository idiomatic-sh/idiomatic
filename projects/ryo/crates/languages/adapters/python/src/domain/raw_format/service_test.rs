//! The `raw_format` service's cases: the body of a raw token.

use super::interface::RawFormatServicePort;
use super::types::RawFormatToken;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::literal_facts::interface::WriteLiteralFacts as _;
use crate::fixtures::contracts::Projected;

/// A raw string token.
type Input = &'static str;
/// The body, as text.
type Value = Option<&'static str>;
/// Nothing is refused.
type Failure = ();

/// The rows of this concept's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_bytes_token_has_no_format_body"),
        word: Word::Succeeds,
        input: || "rb'%d'",
        expect: Expect::Value(None),
    },
    Case {
        name: CaseName("a_triple_quoted_token_has_its_inner_body"),
        word: Word::Succeeds,
        input: || "'''%s'''",
        expect: Expect::Value(Some("%s")),
    },
    Case {
        name: CaseName("an_empty_body_is_present"),
        word: Word::Succeeds,
        input: || "r''",
        expect: Expect::Value(Some("")),
    },
    Case {
        name: CaseName("a_mismatched_envelope_has_no_body"),
        word: Word::Succeeds,
        input: || r#"'%s""#,
        expect: Expect::Value(None),
    },
];

fn subject(token: Input) -> Value {
    crate::domain::literal_facts::service::LiteralWriter::new(
        crate::fixtures::contracts::spelling(),
        crate::domain::node::factory::new(),
        crate::fixtures::contract::QuietKit,
    )
    .raw_body(RawFormatToken(token))
    .map(|body| body.0)
}

/// The module, statement, expression and string literal occupy indices zero through three.
fn expected_projection() -> Projected<ryo_language::RawFormatFieldRow> {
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
        rows: vec![ryo_language::RawFormatFieldRow {
            id: occurrence,
            ordinal: ryo_language::Integer::from(0),
            argument_kind: symbol(&mut vocabulary, "positional"),
            mapping_key: symbol(&mut vocabulary, ""),
            conversion: symbol(&mut vocabulary, "s"),
            width_mode: symbol(&mut vocabulary, "none"),
            precision_mode: symbol(&mut vocabulary, "none"),
            file: file_id,
            span,
            segment: node(4),
            segment_ordinal: ryo_language::Integer::from(0),
            segment_field_ordinal: ryo_language::Integer::from(0),
            flags: symbol(&mut vocabulary, ""),
        }],
        partial: 0,
    }
}

/// Check the worker projection on a single string expression.
fn check(service: &impl RawFormatServicePort) {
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

    let token = ryo_language::Position::from(
        u32::try_from(usize::from(
            ryo_language::FileSummary::from(file.table).nodes,
        ))
        .expect("first token"),
    );
    assert_eq!(
        service.source_whole(file.completeness),
        ryo_language::SyntaxCompleteness::Complete
    );
    assert_eq!(
        service.segments_whole(&[]),
        ryo_language::SyntaxCompleteness::Incomplete
    );
    assert_eq!(
        service.segments_whole(&[Some(crate::fixtures::contracts::positional_string())]),
        ryo_language::SyntaxCompleteness::Complete
    );
    let segments = std::iter::once(Some(super::types::RawSegment {
        id,
        token,
        ordinal: super::types::SegmentOrdinal(0),
        result: crate::fixtures::contracts::positional_string(),
    }));
    let mut emitted = Projected::default();
    assert_ne!(emitted, expected);
    service.field_rows(segments, &file, &mut words, &mut memo, &mut emitted);
    assert_eq!(emitted, expected);
    check_boundaries(service);
}

/// Keep the original boundary checks alongside the complete row comparison.
fn check_boundaries(service: &impl RawFormatServicePort) {
    crate::fixtures::syntax_files::with_file("'value'\n", &mut |file| {
        let mut words = crate::fixtures::contracts::projection_words();
        let mut memo = crate::domain::model_names::types::FixedWords::default();

        let mut rows = Projected::default();
        service.field_rows(
            std::iter::once(None),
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
