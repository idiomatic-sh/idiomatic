//! Cases for `WalkedValuesService`: float formatting, integer/radix classification, and comment stripping.

use super::interface::WalkedValuesServicePort;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileViewReadServicePort as _;
use crate::domain::file_view::types::{Decodings, JsonSyntax};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax::fixtures::contract::read;
use ryo_language::{
    ByteSlice, Count, FieldCode, FileId, FrozenDictionary, Offset, Position, TextId, TreeWrite as _,
};
use std::borrow::Cow;

/// Input syntax kind and source text.
type Input = (Kind, &'static str);
/// Extracted number or stripped comment.
type Value = Cow<'static, str>;
/// Value inspection never fails.
type Failure = ();

/// Test cases for `WalkedValuesService`.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("largest_integer_within_range_is_retained"),
        word: Word::Succeeds,
        input: || (Kind::Token(Token::Number), "9223372036854775807"),
        expect: Expect::Value(Cow::Borrowed("9223372036854775807")),
    },
    Case {
        name: CaseName("integer_overflow_keeps_the_empty_numeric_column"),
        word: Word::Succeeds,
        input: || (Kind::Token(Token::Number), "9223372036854775808"),
        expect: Expect::Value(Cow::Borrowed("0")),
    },
    Case {
        name: CaseName("empty_comment_has_an_empty_spelling"),
        word: Word::Succeeds,
        input: || (Kind::Extra(Extra::LineComment), "//"),
        expect: Expect::Value(Cow::Borrowed("")),
    },
    Case {
        name: CaseName("formats_exponent_float_as_decimal"),
        word: Word::Succeeds,
        input: || (Kind::Token(Token::Number), "1e3"),
        expect: Expect::Value(Cow::Borrowed("1000.0")),
    },
    Case {
        name: CaseName("formats_fractional_float_in_shortest_form"),
        word: Word::Succeeds,
        input: || (Kind::Token(Token::Number), "0.5"),
        expect: Expect::Value(Cow::Borrowed("0.5")),
    },
    Case {
        name: CaseName("strips_line_comment_delimiter"),
        word: Word::Succeeds,
        input: || (Kind::Extra(Extra::LineComment), "// hello"),
        expect: Expect::Value(Cow::Borrowed(" hello")),
    },
    Case {
        name: CaseName("strips_block_comment_delimiters"),
        word: Word::Succeeds,
        input: || (Kind::Extra(Extra::BlockComment), "/* mid */"),
        expect: Expect::Value(Cow::Borrowed(" mid ")),
    },
];

/// Builds a single-token tree, extracts its float or comment text, and compares it against expected text.
fn subject((token_kind, raw): Input) -> Value {
    let service = super::factory::new(
        QuietKit,
        crate::domain::file_view::factory::new(
            QuietKit,
            ryo_language::testing::dictionaries::factory::new(QuietKit),
            crate::domain::syntax::factory::new(
                QuietKit,
                ryo_language::CellsService,
                ryo_language::FileTrees::lookup(&ryo_language::testing::trees::factory::new(
                    QuietKit,
                ))
                .clone(),
            ),
        ),
        ryo_language::DecodedService,
    );
    let mut tree =
        ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(QuietKit));
    let end = Offset::from(u32::try_from(raw.len()).unwrap_or(u32::MAX));
    let sink = ryo_language::TreeRead::writer(&mut tree, Count::from(19_usize));
    sink.enter_node(
        ryo_language::KindBits::from(Kind::Node(Node::JsonText)),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
    );
    sink.token(
        ryo_language::KindBits::from(token_kind),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
        end,
    );
    sink.leave_node(end);
    let built = ryo_language::TreeRead::finished(sink).as_ref();

    let decodings = Decodings::default();
    let syntax = JsonSyntax {
        table: built,
        text: ByteSlice::from(raw.as_bytes()),
        file: FileId::from(0_u32),
        decodings: &decodings,
    };
    let mut words = ryo_language::Dictionaries::layer(
        &ryo_language::testing::dictionaries::factory::new(QuietKit),
        &FrozenDictionary::default(),
    );
    let pos = Position::from(1_u32);
    if service.value_kind(&syntax, pos) == Some(ryo_language::ValueKind::Integer) {
        return Cow::Owned(i64::from(service.integer(&syntax, pos)).to_string());
    }
    let sym = match token_kind {
        Kind::Token(Token::Number) => service.float(&syntax, &mut words, pos),
        Kind::Extra(Extra::LineComment | Extra::BlockComment) => {
            service.comment_text(&syntax, &mut words, pos)
        }
        Kind::Node(_) | Kind::Token(_) | Kind::Extra(Extra::Error) => {
            return Cow::Borrowed("unexpected");
        }
    };
    let lookup = &words;
    let bytes = <&[u8]>::from(ryo_language::TextBytes::from(
        &lookup[TextId::from(u32::from(sym))],
    ));
    let text = std::str::from_utf8(bytes).expect("a valid output word");
    Cow::Owned(text.to_owned())
}

/// Ordinal checks for an object and a number inside the same array.
#[derive(Debug)]
struct Ordinals {
    object: (Position, i64),
    number: (Position, i64),
}
impl PartialEq<Ordinals> for crate::domain::file_view::types::ModelledFile<'_> {
    fn eq(&self, other: &Ordinals) -> bool {
        let place = |at: Position| {
            self.model
                .places
                .get(usize::try_from(u32::from(at)).expect("small fixture"))
        };
        place(other.object.0) == Some(&ryo_language::Integer::from(other.object.1))
            && place(other.number.0) == Some(&ryo_language::Integer::from(other.number.1))
    }
}

/// Verify the parser's nested container and scalar columns.
fn check(service: &impl WalkedValuesServicePort<QuietKit>) {
    use crate::domain::file_view::types::{JsonScratch, Modelled};
    use crate::domain::syntax::types::Keyness;

    use ryo_language::{Flag, Integer, MappingKind, ValueKind};

    let source = br#"{"a":[7,{},true,"x",1e3/*ok*/]}"#;
    let mut tree =
        ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(QuietKit));
    let sink = ryo_language::TreeRead::writer(&mut tree, Count::from(19_usize));
    let mut scratch = JsonScratch::default();
    let view = crate::domain::file_view::factory::new(
        QuietKit,
        ryo_language::testing::dictionaries::factory::new(QuietKit),
        crate::domain::syntax::factory::new(
            QuietKit,
            ryo_language::CellsService,
            ryo_language::FileTrees::lookup(&ryo_language::testing::trees::factory::new(QuietKit))
                .clone(),
        ),
    );
    let parser = crate::outbound::syntax::adapters::jsonc_parser::factory::new(
        QuietKit,
        view.clone(),
        ryo_language::SourceTextService::owned(QuietKit),
    );

    let request = ryo_language::WalkRequest {
        source: ByteSlice::from(source.as_slice()),
        file: FileId::from(2_u32),
        path: ryo_language::SourcePath::from("a.jsonc"),
        fields: ryo_language::FieldRequest::Wanted,
    };
    read(&parser, &mut *sink, &request, &mut scratch);
    let mut file = crate::fixtures::reading::file_reader(&view, &mut scratch)
        .open(ryo_language::TreeRead::finished(sink).as_ref(), &request);
    let syntax = &file.syntax;
    let ids = |kind| &syntax.table[ryo_language::KindBits::from(kind)];
    let [root] = <[_; 1]>::try_from(ids(Kind::Node(Node::JsonText))).expect("one document");
    let [object, nested] = <[_; 2]>::try_from(ids(Kind::Node(Node::Object))).expect("two objects");
    let [member] = <[_; 1]>::try_from(ids(Kind::Node(Node::Member))).expect("one member");
    let [key, text] = <[_; 2]>::try_from(ids(Kind::Token(Token::String))).expect("key and value");
    let [array] = <[_; 1]>::try_from(ids(Kind::Node(Node::Array))).expect("one array");
    let [integer, float] =
        <[_; 2]>::try_from(ids(Kind::Token(Token::Number))).expect("two numbers");
    let [boolean] = <[_; 1]>::try_from(ids(Kind::Token(Token::True))).expect("one boolean");
    let [comment] = <[_; 1]>::try_from(ids(Kind::Extra(Extra::BlockComment))).expect("one comment");
    assert_eq!(service.keyness(syntax, key), Keyness::Key);
    assert_eq!(service.value_of(syntax, member), Some(array));
    assert_eq!(service.holder(syntax, array), key);
    assert_eq!(service.mapping_id(syntax, object), root);
    assert_eq!(
        service.mapping_kind(syntax, nested),
        MappingKind::SequenceMember
    );
    assert_eq!(
        service.value_kind(syntax, integer),
        Some(ValueKind::Integer)
    );
    assert_eq!(service.integer(syntax, integer), Integer::from(7_i64));
    assert_eq!(service.radix(syntax, integer), Integer::from(10_i64));
    assert_eq!(service.boolean(syntax, boolean), Flag::Raised);
    let mut words = ryo_language::Dictionaries::layer(
        &ryo_language::testing::dictionaries::factory::new(QuietKit),
        &FrozenDictionary::default(),
    );
    assert_eq!(
        service.said(syntax, &mut words, boolean),
        ryo_language::Symbol::NO_SYMBOL
    );
    let expected = |spelling: &str| {
        ryo_language::Symbol::from(u32::from(ryo_language::Dictionaries::intern(
            &ryo_language::testing::dictionaries::factory::new(QuietKit),
            &mut words,
            ryo_language::TextBytes::from(spelling.as_bytes()),
        )))
    };
    let [raw, decoded, name, decimal, inside] = [r#""x""#, "x", "a", "1000.0", "ok"].map(expected);
    assert_eq!(service.spanned(syntax, &mut words, text), raw);
    assert_eq!(service.said(syntax, &mut words, text), decoded);
    assert_eq!(service.decoded_name(syntax, &mut words, key), name);
    assert_eq!(service.float(syntax, &mut words, float), decimal);
    assert_eq!(service.comment_text(syntax, &mut words, comment), inside);
    assert_eq!(file.modelled, Modelled::Waiting);
    assert_eq!(
        service.modelled(&mut file),
        Ordinals {
            object: (nested, 1),
            number: (float, 4)
        }
    );
    let result = service.modelled(&mut file);
    assert_eq!(
        service.mapping_ordinal(&result.syntax, result.model, nested),
        Integer::from(1_i64)
    );
    assert_eq!(service.place(result.model, float), Integer::from(4_i64));
    assert_eq!(file.modelled, Modelled::Done);
}

#[test]
fn succeeds() {
    measured_places();
    uses_the_selected_decoder();
    check(&super::factory::new(
        QuietKit,
        crate::domain::file_view::factory::new(
            QuietKit,
            ryo_language::testing::dictionaries::factory::new(QuietKit),
            crate::domain::syntax::factory::new(
                QuietKit,
                ryo_language::CellsService,
                ryo_language::FileTrees::lookup(&ryo_language::testing::trees::factory::new(
                    QuietKit,
                ))
                .clone(),
            ),
        ),
        ryo_language::DecodedService,
    ));
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// A second decoder records each request for a canonical floating-point spelling.
#[derive(Clone, Default)]
struct ObservedDecoder(std::sync::Arc<std::sync::atomic::AtomicUsize>);

impl ryo_language::Decoded for ObservedDecoder {
    fn binary64_text<'b>(
        &self,
        bits: ryo_language::FloatBits,
        buffer: &'b mut ryo_language::FloatBuffer,
    ) -> ryo_language::NameText<'b> {
        let _prior = self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        ryo_language::DecodedService.binary64_text(bits, buffer)
    }
    fn decoded_at<'e>(
        &self,
        elements: &'e ryo_language::Elements,
        at: Position,
    ) -> ryo_language::DecodedText<'e> {
        ryo_language::DecodedService.decoded_at(elements, at)
    }
    fn exact_digits(
        &self,
        written: ryo_language::NameText<'_>,
        bits: ryo_language::FloatBits,
    ) -> ryo_language::Flag {
        ryo_language::DecodedService.exact_digits(written, bits)
    }
    fn property_at<'e>(
        &self,
        elements: &'e ryo_language::Elements,
        at: Position,
        property: ryo_language::PropertyId,
    ) -> ryo_language::DecodedText<'e> {
        ryo_language::DecodedService.property_at(elements, at, property)
    }
}

/// Run the same checker through an observed decoder.
fn uses_the_selected_decoder() {
    let decoder = ObservedDecoder::default();
    check(&super::factory::new(
        QuietKit,
        crate::domain::file_view::factory::new(
            QuietKit,
            ryo_language::testing::dictionaries::factory::new(QuietKit),
            crate::domain::syntax::factory::new(
                QuietKit,
                ryo_language::CellsService,
                ryo_language::FileTrees::lookup(&ryo_language::testing::trees::factory::new(
                    QuietKit,
                ))
                .clone(),
            ),
        ),
        decoder.clone(),
    ));
    assert_eq!(decoder.0.load(std::sync::atomic::Ordering::Relaxed), 1);
}

/// The only collaborator using the worker clock is the ordinal service.
fn measured_places() {
    use crate::domain::file_view::types::{JsonScratch, Modelled};

    let point =
        ryo_replay::PointProbe::new("ryo_json::domain::walked_values::service::FileViews.places");
    let view = crate::domain::file_view::factory::new(
        point.storage(),
        ryo_language::testing::dictionaries::factory::new(point.storage()),
        crate::domain::syntax::factory::new(
            point.storage(),
            ryo_language::CellsService,
            ryo_language::FileTrees::lookup(&ryo_language::testing::trees::factory::new(
                point.storage(),
            ))
            .clone(),
        ),
    );
    let service = super::factory::new(point.worker(), view.clone(), ryo_language::DecodedService);
    let parser = crate::outbound::syntax::adapters::jsonc_parser::factory::new(
        point.storage(),
        view.clone(),
        ryo_language::SourceTextService::owned(point.storage()),
    );
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(
        point.storage(),
    ));
    let mut scratch = JsonScratch::default();
    for (source, ordinal) in [
        (b"[1,2]".as_slice(), 1_i64),
        (b"[true,3,4]".as_slice(), 2_i64),
    ] {
        let sink = ryo_language::TreeRead::writer(&mut tree, Count::from(19_usize));

        let request = ryo_language::WalkRequest {
            source: ByteSlice::from(source),
            file: FileId::from(1_u32),
            path: ryo_language::SourcePath::from("array.json"),
            fields: ryo_language::FieldRequest::Wanted,
        };
        read(&parser, &mut *sink, &request, &mut scratch);
        let mut file = crate::fixtures::reading::file_reader(&view, &mut scratch)
            .open(ryo_language::TreeRead::finished(sink).as_ref(), &request);
        let number = *file.syntax.table[ryo_language::KindBits::from(Kind::Token(Token::Number))]
            .last()
            .expect("last number");
        assert_eq!(file.modelled, Modelled::Waiting);
        point
            .verify_once(|| {
                let first = service.modelled(&mut file);
                assert_eq!(
                    service.place(first.model, number),
                    ryo_language::Integer::from(ordinal)
                );
                let second = service.modelled(&mut file);
                assert_eq!(
                    service.place(second.model, number),
                    ryo_language::Integer::from(ordinal)
                );
            })
            .expect("one ordinal pass per file on the selected worker");
    }
}
