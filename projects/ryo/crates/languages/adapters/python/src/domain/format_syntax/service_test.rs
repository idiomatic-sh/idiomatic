//! Canonical spelling and row projection of parsed percent fields.
use super::interface::{FormatSyntaxProjectionServicePort as _, FormatSyntaxServicePort};
use super::types::{FlagSpelling, FormatFlag, FormatFlags, PercentOutcome};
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
use ryo_language::FormatField;
use ryo_language::FormatFieldRow;
use ryo_language::FormatParse;
use ryo_language::FormatParseRow;
use ryo_language::Offset;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::connection::types::FillExtent;

/// Flags in their original source order.
type Input = &'static [FormatFlag];
/// Canonical flag spelling.
type Value = &'static str;
/// All parsed flags have a spelling.
type Failure = ();

/// Canonical spelling depends on the set of flags, independent of their order.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("reverse_order_has_the_same_spelling"),
        word: Word::Succeeds,
        input: || &[FormatFlag::Sign, FormatFlag::Left],
        expect: Expect::Value("+-"),
    },
    Case {
        name: CaseName("empty_flags_have_empty_spelling"),
        word: Word::Succeeds,
        input: || &[],
        expect: Expect::Value(""),
    },
    Case {
        name: CaseName("repeated_flags_have_one_spelling"),
        word: Word::Succeeds,
        input: || &[FormatFlag::Left, FormatFlag::Sign, FormatFlag::Left],
        expect: Expect::Value("+-"),
    },
];

/// Convert each flag sequence using the production canonicalizer.
fn subject(input: Input) -> Value {
    let flags: FormatFlags = input.iter().copied().collect();
    FlagSpelling::from(flags).0
}

/// A module and expression statement precede the string, then its token follows.
fn expected_projection() -> (Projected<FormatParseRow>, Projected<FormatFieldRow>) {
    let occurrence = contracts::node(2);
    let span = ByteSpan {
        start: Offset::from(0),
        end: Offset::from(4),
    };
    let file_id = FileId::from(0);
    let mut vocabulary = contracts::projection_words();
    let expected_parse = Projected {
        rows: vec![FormatParseRow {
            id: occurrence,
            dialect: symbol(&mut vocabulary, "percent-string"),
            representation: symbol(&mut vocabulary, "decoded-string"),
            outcome: symbol(&mut vocabulary, "parsed"),
            error_category: symbol(&mut vocabulary, "none"),
            error_character: symbol(&mut vocabulary, ""),
            error_index: ryo_language::Integer::from(0),
            positional_consumption: ryo_language::Integer::from(1),
            mapping_present: ryo_language::Flag::Lowered,
            dynamic_width: ryo_language::Flag::Lowered,
            dynamic_precision: ryo_language::Flag::Lowered,
            file: file_id,
            span,
        }],
        partial: 0,
    };
    let expected = Projected {
        rows: vec![FormatFieldRow {
            id: occurrence,
            ordinal: ryo_language::Integer::from(0),
            argument_kind: symbol(&mut vocabulary, "positional"),
            mapping_key: symbol(&mut vocabulary, ""),
            conversion: symbol(&mut vocabulary, "s"),
            width_mode: symbol(&mut vocabulary, "none"),
            precision_mode: symbol(&mut vocabulary, "none"),
            file: file_id,
            span,
        }],
        partial: 0,
    };
    (expected_parse, expected)
}

/// Check the worker projection on a single string expression.
fn check<S>(service: &S)
where
    S: FormatSyntaxServicePort,
{
    let (expected_parse, expected) = expected_projection();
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

    let mut words = contracts::projection_words();
    let mut memo = FixedWords::default();

    let outcomes = || {
        std::iter::once(PercentOutcome {
            id,
            parsed: Some(contracts::positional_string()),
        })
    };
    let mut summaries = Projected::default();
    assert_ne!(summaries, expected_parse);
    S::Projection::from((service, &mut summaries)).parse_rows(
        &file,
        outcomes(),
        &mut words,
        &mut memo,
    );
    assert_eq!(summaries, expected_parse);

    let mut emitted = Projected::default();
    assert_ne!(emitted, expected);
    S::Projection::from((service, &mut emitted)).field_rows(
        &file,
        outcomes(),
        &mut words,
        &mut memo,
    );
    assert_eq!(emitted, expected);
    check_boundaries(service);
}

/// Keep the original boundary checks alongside the complete row comparison.
fn check_boundaries<S>(service: &S)
where
    S: FormatSyntaxServicePort,
{
    syntax_files::with_file("'value'\n", &mut |file| {
        let mut words = contracts::projection_words();
        let mut memo = FixedWords::default();
        let id = syntax_files::literal_id(file);

        let mut rows = Projected::default();
        let outcomes = || std::iter::once(PercentOutcome { id, parsed: None });
        S::Projection::from((service, &mut rows)).parse_rows(
            file,
            outcomes(),
            &mut words,
            &mut memo,
        );
        assert_eq!(rows.rows.len(), 1);
        let mut fields = Projected::default();
        S::Projection::from((service, &mut fields)).field_rows(
            file,
            outcomes(),
            &mut words,
            &mut memo,
        );
        assert_eq!(fields.rows.len(), 0);
        assert_eq!(rows.rows[0].id, contracts::node(u32::from(id)));
        assert_eq!(rows.partial, 0);
    });
}

#[test]
fn succeeds() {
    contracts::projection_point::<FormatParse>(
        "ryo_python::domain::format_syntax::service::PercentWriter.parse_rows",
        "format_parse",
        FillExtent::Whole,
        &[(
            "input.py",
            include_str!("../../../tests/fixtures/relations/format_parse/input.py"),
        )],
    );
    contracts::projection_point::<FormatField>(
        "ryo_python::domain::format_syntax::service::PercentWriter.field_rows",
        "format_field",
        FillExtent::Whole,
        &[(
            "input.py",
            include_str!("../../../tests/fixtures/relations/format_field/input.py"),
        )],
    );
    check(&super::factory::new(
        contracts::spelling(),
        contracts::nodes(),
        QuietKit,
    ));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
