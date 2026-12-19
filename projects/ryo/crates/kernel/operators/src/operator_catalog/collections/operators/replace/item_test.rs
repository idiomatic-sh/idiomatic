//! Compare source and replacement words after the actual worker publishes its table.
use crate::cases::Recipe;
use crate::file_resources::interface::FileResourcesServicePort as _;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::operator_catalog::types::OperatorName;
use crate::operator_catalog::types::ReplaceArguments;
use crate::prepare::types::PlanInput;
use crate::run::types::NodeTable;
use crate::test_tables::TestTable;
use crate::test_worker;
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextId};
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};

const ITEM: &str = "crates/ryo/crates/operators/src/domain/replace/service_test.rs";
const EXECUTION: &str =
    "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/replace/test.rs";

fn replaced(text: &str, pattern: &str, replacement: &str) -> Result<Vec<u8>, OperatorFault> {
    replaced_bytes(text.as_bytes(), pattern, replacement)
}

fn replaced_bytes(text: &[u8], pattern: &str, replacement: &str) -> Result<Vec<u8>, OperatorFault> {
    replace_input(text, pattern, replacement, |id| u64::from(u32::from(id)))
}

fn replace_input(
    text: &[u8],
    pattern: &str,
    replacement: &str,
    input_cell: impl FnOnce(TextId) -> u64,
) -> Result<Vec<u8>, OperatorFault> {
    let fixture_words = crate::kernel_fixture::symbols(Off);
    let shape = Shape::from(vec![ShapeColumn {
        name: "original".to_owned().into(),
        kind: CellKind::Symbol,
    }]);
    let mut words = fixture_words.layer(&FrozenDictionary::default());
    let original = fixture_words.reserve(&mut words, text.into());
    let original_word = input_cell(original);
    let source = TestTable::from_rows(&shape, &[&[original_word]]);
    let call = OperatorCall::Replace(ReplaceArguments {
        from: 0.into(),
        text: "original".to_owned().into(),
        pattern: pattern.to_owned().into(),
        replacement: replacement.to_owned().into(),
        output: "result".to_owned().into(),
    });
    let mut work = test_worker::using_dictionary(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[(&call, &[PlanInput::Relation(0.into())])],
        &[shape],
        vec![source],
        Off,
        words,
    )?;
    let NodeTable::Materialized(result) = test_worker::execute(&mut work)? else {
        panic!("expected 1 row")
    };
    assert!(result.names().eq(["original", "result"]));
    let rows = result.rows_as_words();
    let [row] = rows.as_slice() else {
        panic!("expected exactly one row")
    };
    let [unchanged, ordinary] = row.as_slice() else {
        panic!("expected two output words")
    };
    assert_eq!(*unchanged, original_word);
    let ordinary = u32::try_from(*ordinary).unwrap().into();
    let output_symbols = work.context.symbols();
    let bytes = <&[u8]>::from(TextBytes::from(&output_symbols[ordinary])).to_vec();
    assert_eq!(
        fixture_words.find(&*output_symbols, bytes.as_slice().into()),
        ryo_symbols::lookup::types::TextLookup::Found(ordinary)
    );
    Ok(bytes)
}

#[test]
fn domain_replace_service_test_succeeds() {
    for (label, pattern, text, replacement, expected) in [
        ("replacement_dollar_is_literal", "a", "aaé", "$1", "$1$1é"),
        (
            "zero_width_matches_preserve_characters",
            "^|$",
            "é",
            "x",
            "xéx",
        ),
        ("no_matches_preserve_text", "x", "é", "y", "é"),
    ] {
        crate::cases::check(
            ITEM,
            label,
            &expected.as_bytes(),
            &replaced(text, pattern, replacement).unwrap().as_slice(),
        );
    }
}

#[test]
fn replace_succeeds() {
    for (label, text, pattern, replacement, expected) in [
        (
            "all_whitespace_matches",
            "alpha \t beta\n gamma",
            r"\s+",
            "",
            "alphabetagamma",
        ),
        ("unicode_boundaries", "é\u{2003}雪", r"\s+", "-", "é-雪"),
        ("replacement_is_literal", "abc", "(b)", r"$1\x", r"a$1\xc"),
        ("empty_match_progress", "é", "", "-", "-é-"),
        ("unmatched_text_preserved", "alpha", "z", "x", "alpha"),
    ] {
        crate::cases::check(
            EXECUTION,
            label,
            &expected.as_bytes(),
            &replaced(text, pattern, replacement).unwrap().as_slice(),
        );
    }
}

#[test]
fn refuses() {
    let fault = replaced("alpha", "[", "").unwrap_err();
    let refused =
        matches!(fault,OperatorFault::InvalidPattern(detail) if detail.pattern.as_ref()=="[");
    crate::cases::check(EXECUTION, "invalid_pattern_refused", &true, &refused);
}

#[test]
fn binary_spellings_keep_byte_boundaries() {
    assert_eq!(
        replaced_bytes(&[0xff, 0x80], "", "-").unwrap(),
        [b'-', 0xff, b'-', 0x80, b'-']
    );
}

#[test]
fn replacement_distinguishes_a_reserved_empty_spelling_from_a_missing_identity() {
    assert_eq!(replaced_bytes(b"", "^$", "empty").unwrap(), b"empty");
    for cell in [1_u64, u64::from(u32::MAX), u64::MAX] {
        assert_eq!(
            replace_input(b"", "^$", "empty", |_| cell),
            Err(OperatorFault::ShapeMismatch)
        );
    }
}

#[test]
fn operator_contract() {
    crate::cases::check_operator(
        &crate::cases::operator_calls(),
        operator_sample!(Replace, super::factory::new),
        OperatorName::Replace,
        &[0],
        crate::cases::appended(&[("output", CellKind::Symbol)]),
        Recipe::Pattern,
    );
}
