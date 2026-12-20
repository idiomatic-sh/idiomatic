//! The `raw_format` service's cases: the body of a raw token.
use super::interface::{RawFormatProjectionServicePort as _, RawFormatServicePort};
use super::types::{RawFormatToken, RawSegment, RawSegmentItem, SegmentOrdinal};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::format_syntax::types::FormatParseSlot;
use crate::domain::literal_facts::interface::LiteralFactsServicePort as _;
use crate::domain::literal_facts::types::RawFormatBodyMatch;
use crate::domain::model_names::types::FixedWords;
use crate::fixtures::SyntaxFixture;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts::{Projected, symbol};
use crate::fixtures::{self as syntax_files, contracts};
use ruff_python_ast::PySourceType;
use ruff_python_parser::ParseOptions;
use ryo_language::ByteSpan;
use ryo_language::FileId;
use ryo_language::FileSummary;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::RawFormatField;
use ryo_language::RawFormatFieldRow;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::connection::types::FillExtent;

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
    match crate::domain::literal_facts::factory::new(
        contracts::spelling(),
        contracts::nodes(),
        QuietKit,
    )
    .raw_body(RawFormatToken(token))
    {
        RawFormatBodyMatch::Body(body) => Some(body.0),
        RawFormatBodyMatch::NotOrdinaryString => None,
    }
}

/// The module, statement, expression and string literal occupy indices zero through three.
fn expected_projection() -> Projected<RawFormatFieldRow> {
    let occurrence = contracts::node(2);
    let span = ByteSpan {
        start: Offset::from(0),
        end: Offset::from(4),
    };
    let file_id = FileId::from(0);
    let mut vocabulary = contracts::projection_words();
    Projected {
        rows: vec![RawFormatFieldRow {
            id: occurrence,
            ordinal: ryo_language::Integer::from(0),
            argument_kind: symbol(&mut vocabulary, "positional"),
            mapping_key: symbol(&mut vocabulary, ""),
            conversion: symbol(&mut vocabulary, "s"),
            width_mode: symbol(&mut vocabulary, "none"),
            precision_mode: symbol(&mut vocabulary, "none"),
            file: file_id,
            span,
            segment: contracts::node(4),
            segment_ordinal: ryo_language::Integer::from(0),
            segment_field_ordinal: ryo_language::Integer::from(0),
            flags: symbol(&mut vocabulary, ""),
        }],
        partial: 0,
    }
}

/// Check the worker projection on a single string expression.
fn check<S>(service: &S)
where
    S: RawFormatServicePort,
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
        service.decoded(encoded_tree.as_ref(), Position::from(1_u32)),
        ryo_language::TokenText::Decoded(ryo_language::NameText::from("A"))
    );

    let mut words = contracts::projection_words();
    let mut memo = FixedWords::default();

    let token = Position::from(
        u32::try_from(usize::from(FileSummary::from(file.table).nodes)).expect("first token"),
    );
    assert_eq!(
        service.source_whole(file.completeness),
        ryo_language::author::types::SyntaxCompleteness::Complete
    );
    assert_eq!(
        service.segments_whole(&[]),
        ryo_language::author::types::SyntaxCompleteness::Incomplete
    );
    assert_eq!(
        service.segments_whole(&[FormatParseSlot::Parsed(contracts::positional_string())]),
        ryo_language::author::types::SyntaxCompleteness::Complete
    );
    let segments = std::iter::once(RawSegmentItem::Segment(RawSegment {
        id,
        token,
        ordinal: SegmentOrdinal(0),
        result: contracts::positional_string(),
    }));
    let mut emitted = Projected::default();
    assert_ne!(emitted, expected);
    S::Projection::from((service, &mut emitted)).field_rows(segments, &file, &mut words, &mut memo);
    assert_eq!(emitted, expected);
    check_boundaries(service);
}

/// Keep the original boundary checks alongside the complete row comparison.
fn check_boundaries<S>(service: &S)
where
    S: RawFormatServicePort,
{
    syntax_files::with_file("'value'\n", &mut |file| {
        let mut words = contracts::projection_words();
        let mut memo = FixedWords::default();

        let mut rows = Projected::default();
        S::Projection::from((service, &mut rows)).field_rows(
            std::iter::once(RawSegmentItem::Missing),
            file,
            &mut words,
            &mut memo,
        );
        assert_eq!(rows.rows.len(), 0);
        assert_eq!(rows.partial, 1);
    });
}

#[test]
fn succeeds() {
    contracts::projection_point::<RawFormatField>(
        "ryo_python::domain::raw_format::service::RawFieldWriter.field_rows",
        "raw_format_field",
        FillExtent::Whole,
        &[(
            "input.py",
            include_str!("../../../tests/fixtures/relations/raw_format_field/input.py"),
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
