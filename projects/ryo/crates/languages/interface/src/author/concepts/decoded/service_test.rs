//! Unit tests for `DecodedService`: decoded tokens, binary64 spellings, and exactness checks.
use super::interface::DecodedServicePort;
use super::types::{DecodedText, FloatBits, FloatBuffer};
use crate::author::concepts::builders::interface::BuildersServicePort as _;
use crate::author::types_test::author_fixture;

use crate::author::concepts::element_reads::types::Elements;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::service_test::completion::fixtures::LeafLog;
use crate::author::types::ByteSlice;
use instrumentation::Off;
use instrumentation::PointName;
use ryo_relations::cells::types::Flag;
use ryo_table::table::types::{NameText, Offset, Position};
use ryo_tree::tree_read::types::{KindBits, PropertyId};

/// Formats a decimal string parsed as binary64 through `DecodedService::binary64_text`.
fn spelled(written: &str) -> String {
    let Ok(value) = written.parse::<f64>() else {
        panic!("test fixture writes a valid binary64 value");
    };
    let mut buffer = FloatBuffer::empty();
    <&str>::from(
        super::factory::new(Off).binary64_text(FloatBits::from(value.to_bits()), &mut buffer),
    )
    .to_owned()
}

/// Parses a decimal or base-prefixed literal into binary64 bits as a parser decodes it.
fn decoded(literal: &str) -> FloatBits {
    let cleaned = literal.replace('_', "");
    let radix = match cleaned.get(..2) {
        Some("0x" | "0X") => 16_u32,
        Some("0o" | "0O") => 8_u32,
        Some("0b" | "0B") => 2_u32,
        _ => 10_u32,
    };
    let value = if radix == 10_u32 {
        match cleaned.parse::<f64>() {
            Ok(parsed) => parsed,
            Err(error) => panic!("test fixture writes a decimal literal: {error}"),
        }
    } else {
        let digits = cleaned.get(2..).unwrap_or_default();
        let Ok(whole) = u128::from_str_radix(digits, radix) else {
            panic!("test fixture writes a prefixed integer");
        };
        match whole.to_string().parse::<f64>() {
            Ok(parsed) => parsed,
            Err(error) => panic!("whole number decimal digits parse as f64: {error}"),
        }
    };
    FloatBits::from(value.to_bits())
}

/// Asserts that every `(written, literal)` pair produces `expected` exactness.
fn assert_all_exactness(rows: &[(&str, &str)], expected: Flag) {
    for &(written, literal) in rows {
        let cleaned = written.replace('_', "");
        let actual = super::factory::new(Off)
            .exact_digits(NameText::from(cleaned.as_str()), decoded(literal));
        assert_eq!(actual, expected, "exactness mismatch for literal {literal}");
    }
}

#[test]
fn a_decoded_token_keeps_the_text_its_library_read_and_a_plain_one_has_none() {
    check(&super::factory::new(Off));
}

fn check(service: &impl DecodedServicePort) {
    let mut buffer = FloatBuffer::empty();
    let bits = FloatBits::from((-0.0_f64).to_bits());
    assert_eq!(
        service.binary64_text(bits, &mut buffer),
        NameText::from("-0.0")
    );
    assert_eq!(
        service.exact_digits(NameText::from("15"), decoded("1.5")),
        Flag::Raised
    );
    let (mut elements, mut symbols) = (Elements::empty(), Symbols::empty());
    let mut builder = author_fixture::writer(Off).table_builder(
        crate::author::concepts::element_reads::types::TableStorage {
            elements: &mut elements,
            symbols: &mut symbols,
        },
        ByteSlice::from(b"\"\\u{41}\"fn".as_slice()),
    );
    author_fixture::writer(Off).enter_node(
        &mut builder,
        KindBits::from(1_u16),
        Offset::from(0_u32),
    );
    author_fixture::writer(Off).decoded_token(
        &mut builder,
        KindBits::from(2_u16),
        Offset::from(0_u32),
        Offset::from(8_u32),
        NameText::from("A"),
    );
    author_fixture::writer(Off).token(
        &mut builder,
        KindBits::from(3_u16),
        Offset::from(8_u32),
        Offset::from(10_u32),
    );
    author_fixture::writer(Off).leave_node(&mut builder, Offset::from(10_u32));

    assert_eq!(
        service.property_at(&elements, Position::from(1_u32), PropertyId::from(0_u16)),
        DecodedText::Text(NameText::from("A")),
    );
    assert_eq!(
        service.decoded_at(&elements, Position::from(1_u32)),
        DecodedText::Text(NameText::from("A")),
        "decoded token preserves its decoded text"
    );
    assert_eq!(
        service.decoded_at(&elements, Position::from(2_u32)),
        DecodedText::Unrecorded,
        "plain token has no decoded text"
    );
    assert_eq!(
        service.decoded_at(&elements, Position::from(0_u32)),
        DecodedText::Unrecorded,
        "node without property has no decoded text"
    );
    if let Some(byte) = elements.0.engine.decoded_text.as_mut().first_mut() {
        *byte = 0xff_u8;
    }
    assert_eq!(
        service.decoded_at(&elements, Position::from(1_u32)),
        DecodedText::NotUtf8,
        "corrupted non-UTF-8 decoded bytes report NotUtf8"
    );
}

#[test]
fn a_float_is_spelled_once_as_every_language_writes_it() {
    let spellings = ["1", "1e21", "0.1", "-0", "inf", "NaN"].map(spelled);
    assert_eq!(
        spellings,
        [
            "1.0",
            "1000000000000000000000.0",
            "0.1",
            "-0.0",
            "inf",
            "NaN"
        ],
        "canonical binary64 spellings match"
    );
}

#[test]
fn the_widest_whole_float_fits_without_an_exponent() {
    let text = spelled("1e300");
    assert_eq!(text.len(), 303_usize, "1e300 with .0 suffix is 303 bytes");
    assert!(
        text.trim_end_matches(".0")
            .trim_start_matches('1')
            .trim_matches('0')
            .is_empty(),
        "spelling contains only leading 1 and trailing zeros"
    );
    assert!(text.ends_with(".0"), "whole finite float ends with .0");
}

#[test]
fn decimal_digits_a_binary64_gives_back_are_exact() {
    // Decimal digits a binary64 gives back.
    assert_all_exactness(
        &[
            ("12345", "12345"),
            ("123.456", "123.456"),
            ("12300000000000000000000000", "12300000000000000000000000"),
            (
                "0.00000000000000000000000123",
                "0.00000000000000000000000123",
            ),
            ("9007199254740991", "9007199254740991"),
            ("0", "0"),
            ("0.0", "0.0"),
            ("123.0000000000000000000000", "123.0000000000000000000000"),
            ("9.00", "9.00e2"),
            ("9.100", "9.100E3"),
            ("019.5", "019.5"),
            ("0008", "0008"),
            ("0", "0e5"),
            (".42", ".42"),
            ("42.", "42."),
            ("123.0", "123.0e34"),
            (
                "123_00_000_000_000_000_000_000_000",
                "123_00_000_000_000_000_000_000_000",
            ),
            (
                "123.000_000_000_000_000_000_000_0",
                "123.000_000_000_000_000_000_000_0",
            ),
            ("480.00", "480.00"),
            ("3", "3e-308"),
            ("1000000000000000128", "1000000000000000128"),
        ],
        Flag::Raised,
    );
}

#[test]
fn decimal_digits_a_binary64_rounds_are_not_exact() {
    // Decimal digits a binary64 does not give back.
    assert_all_exactness(
        &[
            ("9007199254740993", "9007199254740993"),
            ("9007199254740.993", "9007199254740.993e3"),
            ("9.007199254740993", "9.007199254740993e15"),
            ("900719.9254740994", "900719.9254740994"),
            (".9007199254740993", ".9007199254740993e16"),
            ("900719925474099.30", "900719925474099.30e1"),
            ("90071992547409930", "90071992547409930e-1"),
            (
                "5123000000000000000000000000001",
                "5123000000000000000000000000001",
            ),
            ("1230000000000000000000000.0", "1230000000000000000000000.0"),
            ("1.0000000000000000000000123", "1.0000000000000000000000123"),
            (
                "17498005798264095394980017816940970922825355447145699491406164851279623993595007385788105416184430592",
                "17498005798264095394980017816940970922825355447145699491406164851279623993595007385788105416184430592",
            ),
            ("2", "2e999"),
            (".1230000000000000000000000", ".1230000000000000000000000"),
            ("1", "1e18446744073709551615"),
            ("96215808661.52751", "96215808661.52751e-84"),
            ("1", "1e-400"),
        ],
        Flag::Lowered,
    );
}

#[test]
fn prefixed_digits_a_binary64_holds_are_exact() {
    // Integers in another base that a binary64 gives back.
    assert_all_exactness(
        &[
            (
                "0b11111111111111111111111111111111111111111111111111111",
                "0b11111111111111111111111111111111111111111111111111111",
            ),
            (
                "0b111_111_111_111_1111_11111_111_11111_1111111111_11111111_111_111",
                "0b111_111_111_111_1111_11111_111_11111_1111111111_11111111_111_111",
            ),
            ("0o377777777777777777", "0o377777777777777777"),
            ("0o3_77_777_777_777_777_777", "0o3_77_777_777_777_777_777"),
            ("0x1FFFFFFFFFFFFF", "0x1FFFFFFFFFFFFF"),
            ("0x1fffffffffffff", "0x1fffffffffffff"),
            ("0x1FFF_FFFF_FFF_FFF", "0x1FFF_FFFF_FFF_FFF"),
            ("0x1_FFF_FFFF_FFF_FFF", "0x1_FFF_FFFF_FFF_FFF"),
            ("0x0", "0x0"),
            ("0x20000000000000", "0x20000000000000"),
        ],
        Flag::Raised,
    );
}

#[test]
fn prefixed_digits_a_binary64_rounds_are_not_exact() {
    // Integers in another base that a binary64 rounds.
    assert_all_exactness(
        &[
            (
                "0b100000000000000000000000000000000000000000000000000001",
                "0b100000000000000000000000000000000000000000000000000001",
            ),
            ("0o400000000000000001", "0o400000000000000001"),
            ("0x20000000000001", "0x20000000000001"),
            (
                "0b1_0000000000000000000000000000000000000000000000000000_1",
                "0b1_0000000000000000000000000000000000000000000000000000_1",
            ),
            (
                "0b10000000000_0000000000000000000000000000_000000000000001",
                "0b10000000000_0000000000000000000000000000_000000000000001",
            ),
            ("0o4_00000000000000_001", "0o4_00000000000000_001"),
            ("0o4_0000000000000000_1", "0o4_0000000000000000_1"),
            ("0x2_0000000000001", "0x2_0000000000001"),
            ("0x200000_0000000_1", "0x200000_0000000_1"),
            (
                "0b100_000_000_000_000_000_000_000_000_000_000_000_000_000_000_000_000_001",
                "0b100_000_000_000_000_000_000_000_000_000_000_000_000_000_000_000_000_001",
            ),
        ],
        Flag::Lowered,
    );
}

#[test]
fn unnormalized_syntax_spellings_are_rejected_while_normalized_ones_match() {
    let cases = [
        ("0X10", "0x10", Flag::Lowered),
        ("0O77", "0o77", Flag::Lowered),
        ("0B101", "0b101", Flag::Lowered),
        ("1_000", "1000", Flag::Lowered),
        ("1e2", "1e2", Flag::Lowered),
        ("0x10", "0X10", Flag::Raised),
        ("0o77", "0O77", Flag::Raised),
        ("0b101", "0B101", Flag::Raised),
        ("1000", "1_000", Flag::Raised),
        ("1", "1e2", Flag::Raised),
    ];
    for (written, literal, expected) in cases {
        let actual =
            super::factory::new(Off).exact_digits(NameText::from(written), decoded(literal));
        assert_eq!(
            actual, expected,
            "exact_digits({written:?}, {literal:?}) mismatch"
        );
    }
}

#[test]
fn normalized_decimal_significands_cannot_contain_two_points() {
    assert_all_exactness(
        &[
            ("..", "0"),
            ("0.0.", "0"),
            ("1..2", "1.2"),
            ("1.2.3", "1.23"),
        ],
        Flag::Lowered,
    );
}

#[test]
fn removing_leading_zeros_preserves_zero_in_each_radix() {
    // The providers strip leading zeros after splitting off the exponent and radix prefix.
    let normalized = ["", ".", "0x", "0b", "0o"];
    for written in normalized {
        assert_eq!(
            super::factory::new(Off).exact_digits(NameText::from(written), decoded("0")),
            Flag::Raised
        );
        assert_eq!(
            super::factory::new(Off).exact_digits(NameText::from(written), decoded("1")),
            Flag::Lowered
        );
    }
}

#[test]
fn binary64_writer_preserves_negative_zero_and_reuses_the_worker_and_buffer() {
    let kit = LeafLog::default();
    let writer = super::factory::new(kit.clone());
    let mut buffer = FloatBuffer::empty();
    for (value, expected) in [
        (123.125_f64, "123.125"),
        (-0.0_f64, "-0.0"),
        (0.0_f64, "0.0"),
    ] {
        let text = writer.binary64_text(FloatBits::from(value.to_bits()), &mut buffer);
        assert_eq!(<&str>::from(text), expected);
    }
    let point = PointName::from(
        "ryo_language::author::concepts::decoded::service::Binary64Writer.binary64_text",
    );
    assert_eq!(
        *kit.0
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
        [point; 3],
        "one leaf per formatted value"
    );
}
