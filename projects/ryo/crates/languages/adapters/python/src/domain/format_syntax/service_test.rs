//! Canonical spelling and row projection of parsed percent fields.

use super::interface::FormatSyntaxServicePort;

use super::types::{FlagSpelling, FormatFlag, FormatFlags};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contracts::Projected;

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
fn expected_projection() -> (
    Projected<ryo_language::FormatParseRow>,
    Projected<ryo_language::FormatFieldRow>,
) {
    use crate::fixtures::contracts::{node, symbol};
    use ryo_language::{ByteSpan, FileId, Offset};
    let occurrence = node(2);
    let span = ByteSpan {
        start: Offset::from(0),
        end: Offset::from(4),
    };
    let file_id = FileId::from(0);
    let mut vocabulary = crate::fixtures::contracts::projection_words();
    let expected_parse = Projected {
        rows: vec![ryo_language::FormatParseRow {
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
        rows: vec![ryo_language::FormatFieldRow {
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
fn check(service: &impl FormatSyntaxServicePort) {
    use crate::fixtures::syntax_files::{SyntaxFixture, literal_id};
    let (expected_parse, expected) = expected_projection();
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

    let outcomes = || {
        std::iter::once(super::types::PercentOutcome {
            id,
            parsed: Some(crate::fixtures::contracts::positional_string()),
        })
    };
    let mut summaries = Projected::default();
    assert_ne!(summaries, expected_parse);
    service.parse_rows(&file, outcomes(), &mut words, &mut memo, &mut summaries);
    assert_eq!(summaries, expected_parse);

    let mut emitted = Projected::default();
    assert_ne!(emitted, expected);
    service.field_rows(&file, outcomes(), &mut words, &mut memo, &mut emitted);
    assert_eq!(emitted, expected);
    check_boundaries(service);
}

/// Keep the original boundary checks alongside the complete row comparison.
fn check_boundaries(service: &impl FormatSyntaxServicePort) {
    crate::fixtures::syntax_files::with_file("'value'\n", &mut |file| {
        let mut words = crate::fixtures::contracts::projection_words();
        let mut memo = crate::domain::model_names::types::FixedWords::default();
        let id = crate::fixtures::syntax_files::literal_id(file);

        let mut rows = Projected::default();
        let outcomes = || std::iter::once(super::types::PercentOutcome { id, parsed: None });
        service.parse_rows(file, outcomes(), &mut words, &mut memo, &mut rows);
        assert_eq!(rows.rows.len(), 1);
        let mut fields = Projected::default();
        service.field_rows(file, outcomes(), &mut words, &mut memo, &mut fields);
        assert_eq!(fields.rows.len(), 0);
        assert_eq!(
            rows.rows[0].id,
            crate::fixtures::contracts::node(u32::from(id))
        );
        assert_eq!(rows.partial, 0);
    });
}

#[test]
fn succeeds() {
    crate::fixtures::contracts::projection_point::<ryo_language::FormatParse>(
        "ryo_python::domain::format_syntax::service::PercentWriter.parse_rows",
        "format_parse",
        ryo_language::FillExtent::Whole,
        &[(
            "input.py",
            include_str!("../../../tests/fixtures/relations/format_parse/input.py"),
        )],
    );
    crate::fixtures::contracts::projection_point::<ryo_language::FormatField>(
        "ryo_python::domain::format_syntax::service::PercentWriter.field_rows",
        "format_field",
        ryo_language::FillExtent::Whole,
        &[(
            "input.py",
            include_str!("../../../tests/fixtures/relations/format_field/input.py"),
        )],
    );
    check(&super::factory::new(
        crate::fixtures::contracts::spelling(),
        crate::domain::node::factory::new(),
        crate::fixtures::contract::QuietKit,
    ));
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
