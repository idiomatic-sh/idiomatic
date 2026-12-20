//! Numeric row projection and normalization through the selected worker.
use super::interface::NumericLiteralsServicePort;
use super::types::{NumberFacts, ParsedNumber};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::model::types::TextBuffer;
use crate::domain::model_names::types::FixedWords;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts;
use crate::fixtures::{self as syntax_files, SyntaxFixture};
use ruff_python_ast::PySourceType;
use ruff_python_parser::ParseOptions;
use ryo_language::ByteSpan;
use ryo_language::FileId;
use ryo_language::Flag;
use ryo_language::FrozenDictionary;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::NameText;
use ryo_language::NumericLiteralRow;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::PropertyId;
use ryo_language::Symbol;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort as Decoded;
use ryo_language::author::concepts::decoded::types::DecodedText;
use ryo_language::author::concepts::decoded::types::FloatBits;
use ryo_language::author::concepts::decoded::types::FloatBuffer;
use ryo_language::author::concepts::element_reads::types::Elements;
use ryo_replay::PointProbe;

type Input = &'static str;
type Value = String;
type Failure = ();

/// Decimal and wide-radix integer normalization.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("normalizes_decimal_literal"),
        word: Word::Succeeds,
        input: || "1_000",
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("normalizes_wide_hex_literal"),
        word: Word::Succeeds,
        input: || "0x1_0000_0000_0000_0000_0000",
        expect: Expect::Value(String::new()),
    },
];

/// Read the normalized payload through the production syntax projection.
fn subject(source: Input) -> Value {
    let service = super::factory::new(
        contracts::spelling(),
        contracts::nodes(),
        ryo_language::author::concepts::decoded::factory::new(QuietKit),
        QuietKit,
    );
    let mut out = TextBuffer::default();
    syntax_files::with_file(source, &mut |file| {
        assert!(matches!(
            service.number(file, Position::from(2), &mut out),
            ParsedNumber::Number(_)
        ));
    });
    let expected = if source == "1_000" {
        "1000"
    } else {
        "1208925819614629174706176"
    };
    if out.0 != expected {
        return format!("expected {expected}, got {}", out.0);
    }
    String::new()
}

/// One integer followed by a complex constant that has no numeric row.
fn check(service: &impl NumericLiteralsServicePort) {
    let source = "0x10\n1j\n";
    let parsed =
        ruff_python_parser::parse_unchecked(source, ParseOptions::from(PySourceType::Python));
    let syntax = SyntaxFixture::new(
        source,
        parsed.syntax(),
        FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit)),
    );
    let file = syntax.file();
    let mut buffer = TextBuffer::default();
    let integer = ParsedNumber::Number(NumberFacts {
        kind: NameText::from("integer"),
        exact: Flag::Raised,
    });
    assert_eq!(
        service.number(&file, Position::from(2), &mut buffer),
        integer
    );
    assert_eq!(buffer.0, "16");
    assert_eq!(
        service.number(&file, Position::from(4), &mut buffer),
        ParsedNumber::NotScalarNumber
    );
    let mut memo = FixedWords::default();
    let mut words = Dictionaries::layer(
        &ryo_provider_fixtures::dictionaries(QuietKit),
        &FrozenDictionary::default(),
    );
    let expected = vec![NumericLiteralRow {
        id: contracts::node(2),
        kind: Symbol::from(0),
        value: Symbol::from(1),
        exact_digits: Flag::Raised,
        file: FileId::from(0),
        span: ByteSpan {
            start: Offset::from(0),
            end: Offset::from(4),
        },
    }];
    assert_eq!(
        service
            .numeric_literal_rows(&file, &mut memo, &mut buffer, &mut words)
            .collect::<Vec<_>>(),
        expected
    );
}

#[test]
fn succeeds() {
    check(&super::factory::new(
        contracts::spelling(),
        contracts::nodes(),
        ryo_language::author::concepts::decoded::factory::new(QuietKit),
        QuietKit,
    ));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
    stopping_after_one_number_leaves_the_next_payload_unformatted();
    selected_decoder_controls_both_numeric_fields();
}

/// Ensure skipped complex literals consume no additional measurement and the next row remains lazy.
fn stopping_after_one_number_leaves_the_next_payload_unformatted() {
    let point = PointProbe::new(
        "ryo_python::domain::numeric_literals::service::NumericLiteralWriter.numeric_literal_rows",
    );
    let service = super::factory::new(
        contracts::spelling(),
        contracts::nodes(),
        ryo_language::author::concepts::decoded::factory::new(point.worker()),
        point.worker(),
    );
    syntax_files::with_file("1j\n0x10\n1.5\n", &mut |file| {
        let mut memo = FixedWords::default();
        let mut buffer = TextBuffer::default();
        let mut words = Dictionaries::layer(
            &ryo_provider_fixtures::dictionaries(QuietKit),
            &FrozenDictionary::default(),
        );
        let row = point
            .verify_once(|| {
                service
                    .numeric_literal_rows(file, &mut memo, &mut buffer, &mut words)
                    .next()
            })
            .expect("one worker pull")
            .expect("integer");
        assert_eq!(row.id, contracts::node(4));
        assert_eq!(buffer.0, "16");
    });
}

/// Give the same binary value a distinct spelling and precision policy.
struct AlternativeDecoder;

impl Decoded for AlternativeDecoder {
    fn binary64_text<'b>(&self, bits: FloatBits, _buffer: &'b mut FloatBuffer) -> NameText<'b> {
        assert_eq!(u64::from(bits), 1.5_f64.to_bits());
        NameText::from("1.500")
    }

    fn exact_digits(&self, written: NameText<'_>, bits: FloatBits) -> Flag {
        assert_eq!(<&str>::from(written), "1.50");
        assert_eq!(u64::from(bits), 1.5_f64.to_bits());
        Flag::Lowered
    }

    fn decoded_at<'e>(&self, _elements: &'e Elements, _at: Position) -> DecodedText<'e> {
        DecodedText::Unrecorded
    }

    fn property_at<'e>(
        &self,
        _elements: &'e Elements,
        _at: Position,
        _property: PropertyId,
    ) -> DecodedText<'e> {
        DecodedText::Unrecorded
    }
}

/// Changing only the decoder must change both rendering and significant digit checks.
fn selected_decoder_controls_both_numeric_fields() {
    let service = super::factory::new(
        contracts::spelling(),
        contracts::nodes(),
        AlternativeDecoder,
        QuietKit,
    );
    syntax_files::with_file("01.5_0e0\n", &mut |file| {
        let mut buffer = TextBuffer::default();
        let ParsedNumber::Number(facts) = service.number(file, Position::from(2), &mut buffer)
        else {
            panic!("float");
        };
        assert_eq!(buffer.0, "1.500");
        assert_eq!(facts.exact, Flag::Lowered);
    });
}
