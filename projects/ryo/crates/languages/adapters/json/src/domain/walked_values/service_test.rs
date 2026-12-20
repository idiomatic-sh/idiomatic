//! Cases for `WalkedValuesService`: float formatting, integer/radix classification, and comment stripping.
use super::interface::WalkedValuesServicePort;
use super::types::{ElementValueKind, MemberValue};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileViewReadServicePort as _;
use crate::domain::file_view::types::{Decodings, JsonScratch, JsonSyntax, Modelled, ModelledFile};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{Keyness, Kind};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::lib_test::wiring;
use crate::outbound::syntax::fixtures::contract;
use ryo_language::Count;
use ryo_language::FieldCode;
use ryo_language::FileId;
use ryo_language::Flag;
use ryo_language::FrozenDictionary;
use ryo_language::Integer;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::KindBits;
use ryo_language::MappingKind;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::PropertyId;
use ryo_language::Symbol;
use ryo_language::TextBytes;
use ryo_language::TextId;
use ryo_language::TreeEventsServicePort as _;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::ValueKind;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort as Decoded;
use ryo_language::author::concepts::decoded::types::DecodedText;
use ryo_language::author::concepts::decoded::types::FloatBits;
use ryo_language::author::concepts::decoded::types::FloatBuffer;
use ryo_language::author::concepts::element_reads::types::Elements;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};
use ryo_replay::PointProbe;
use std::borrow::Cow;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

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
            ryo_provider_fixtures::dictionaries(QuietKit),
            crate::domain::syntax::factory::new(
                QuietKit,
                ryo_provider_fixtures::cells(QuietKit),
                FileTrees::lookup(&ryo_provider_fixtures::trees(QuietKit)).clone(),
            ),
        ),
        ryo_language::author::concepts::decoded::factory::new(QuietKit),
    );
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let end = Offset::from(u32::try_from(raw.len()).unwrap_or(u32::MAX));
    let sink = TreeRead::writer(&mut tree, Count::from(19_usize));
    sink.enter_node(
        KindBits::from(Kind::Node(Node::JsonText)),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
    );
    sink.token(
        KindBits::from(token_kind),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
        end,
    );
    sink.leave_node(end);
    let built = TreeRead::finished(sink).as_ref();

    let decodings = Decodings::default();
    let syntax = JsonSyntax {
        table: built,
        text: ByteSlice::from(raw.as_bytes()),
        file: FileId::from(0_u32),
        decodings: &decodings,
    };
    let mut words = Dictionaries::layer(
        &ryo_provider_fixtures::dictionaries(QuietKit),
        &FrozenDictionary::default(),
    );
    let pos = Position::from(1_u32);
    if service.value_kind(&syntax, pos) == ElementValueKind::Value(ValueKind::Integer) {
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
    let bytes = <&[u8]>::from(TextBytes::from(&lookup[TextId::from(u32::from(sym))]));
    let text = std::str::from_utf8(bytes).expect("a valid output word");
    Cow::Owned(text.to_owned())
}

/// Ordinal checks for an object and a number inside the same array.
#[derive(Debug)]
struct Ordinals {
    object: (Position, i64),
    number: (Position, i64),
}
impl PartialEq<Ordinals> for ModelledFile<'_> {
    fn eq(&self, other: &Ordinals) -> bool {
        let place = |at: Position| {
            self.model
                .places
                .get(usize::try_from(u32::from(at)).expect("small fixture"))
        };
        place(other.object.0) == Some(&Integer::from(other.object.1))
            && place(other.number.0) == Some(&Integer::from(other.number.1))
    }
}

/// Verify the parser's nested container and scalar columns.
fn check(service: &impl WalkedValuesServicePort<QuietKit>) {
    let source = br#"{"a":[7,{},true,"x",1e3/*ok*/]}"#;
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let sink = TreeRead::writer(&mut tree, Count::from(19_usize));
    let mut scratch = JsonScratch::default();
    let view = crate::domain::file_view::factory::new(
        QuietKit,
        ryo_provider_fixtures::dictionaries(QuietKit),
        crate::domain::syntax::factory::new(
            QuietKit,
            ryo_provider_fixtures::cells(QuietKit),
            FileTrees::lookup(&ryo_provider_fixtures::trees(QuietKit)).clone(),
        ),
    );
    let parser = crate::outbound::syntax::adapters::jsonc_parser::factory::new(
        QuietKit,
        view.clone(),
        wiring::source(QuietKit),
    );

    let request = WalkRequest {
        source: ByteSlice::from(source.as_slice()),
        file: FileId::from(2_u32),
        path: SourcePath::from("a.jsonc"),
        fields: FieldRequest::Wanted,
        fills: FillDemand::Unwanted,
    };
    contract::read(&parser, &mut *sink, &request, &mut scratch);
    let mut file = crate::fixtures::reading::file_reader(&view, &mut scratch)
        .open(TreeRead::finished(sink).as_ref(), &request);
    let syntax = &file.syntax;
    let ids = |kind| &syntax.table[KindBits::from(kind)];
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
    assert_eq!(
        service.value_of(syntax, member),
        MemberValue::Present(array)
    );
    assert_eq!(service.holder(syntax, array), key);
    assert_eq!(service.mapping_id(syntax, object), root);
    assert_eq!(
        service.mapping_kind(syntax, nested),
        MappingKind::SequenceMember
    );
    assert_eq!(
        service.value_kind(syntax, integer),
        ElementValueKind::Value(ValueKind::Integer)
    );
    assert_eq!(service.integer(syntax, integer), Integer::from(7_i64));
    assert_eq!(service.radix(syntax, integer), Integer::from(10_i64));
    assert_eq!(service.boolean(syntax, boolean), Flag::Raised);
    let mut words = Dictionaries::layer(
        &ryo_provider_fixtures::dictionaries(QuietKit),
        &FrozenDictionary::default(),
    );
    assert_eq!(service.said(syntax, &mut words, boolean), Symbol::NO_SYMBOL);
    let expected = |spelling: &str| {
        Symbol::from(u32::from(Dictionaries::intern(
            &ryo_provider_fixtures::dictionaries(QuietKit),
            &mut words,
            TextBytes::from(spelling.as_bytes()),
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
            ryo_provider_fixtures::dictionaries(QuietKit),
            crate::domain::syntax::factory::new(
                QuietKit,
                ryo_provider_fixtures::cells(QuietKit),
                FileTrees::lookup(&ryo_provider_fixtures::trees(QuietKit)).clone(),
            ),
        ),
        ryo_language::author::concepts::decoded::factory::new(QuietKit),
    ));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// A second decoder records each request for a canonical floating-point spelling.
#[derive(Clone)]
struct ObservedDecoder<D> {
    /// Number of renderings requested from this decoder.
    calls: Arc<AtomicUsize>,
    /// Worker-selected implementation under observation.
    decoder: D,
}

impl<D: Decoded> Decoded for ObservedDecoder<D> {
    fn binary64_text<'b>(&self, bits: FloatBits, buffer: &'b mut FloatBuffer) -> NameText<'b> {
        let _prior = self.calls.fetch_add(1, Ordering::Relaxed);
        self.decoder.binary64_text(bits, buffer)
    }
    fn decoded_at<'e>(&self, elements: &'e Elements, at: Position) -> DecodedText<'e> {
        self.decoder.decoded_at(elements, at)
    }
    fn exact_digits(&self, written: NameText<'_>, bits: FloatBits) -> Flag {
        self.decoder.exact_digits(written, bits)
    }
    fn property_at<'e>(
        &self,
        elements: &'e Elements,
        at: Position,
        property: PropertyId,
    ) -> DecodedText<'e> {
        self.decoder.property_at(elements, at, property)
    }
}

/// Run the same checker through an observed decoder.
fn uses_the_selected_decoder() {
    let decoder = ObservedDecoder {
        calls: Arc::default(),
        decoder: ryo_language::author::concepts::decoded::factory::new(QuietKit),
    };
    check(&super::factory::new(
        QuietKit,
        crate::domain::file_view::factory::new(
            QuietKit,
            ryo_provider_fixtures::dictionaries(QuietKit),
            crate::domain::syntax::factory::new(
                QuietKit,
                ryo_provider_fixtures::cells(QuietKit),
                FileTrees::lookup(&ryo_provider_fixtures::trees(QuietKit)).clone(),
            ),
        ),
        decoder.clone(),
    ));
    assert_eq!(decoder.calls.load(Ordering::Relaxed), 1);
}

/// Only ordinal lookup runs on these inputs. The worker also owns the decoder.
fn measured_places() {
    let point = PointProbe::new("ryo_json::domain::walked_values::service::FileViews.places");
    let view = crate::domain::file_view::factory::new(
        point.storage(),
        ryo_provider_fixtures::dictionaries(point.storage()),
        crate::domain::syntax::factory::new(
            point.storage(),
            ryo_provider_fixtures::cells(point.storage()),
            FileTrees::lookup(&ryo_provider_fixtures::trees(point.storage())).clone(),
        ),
    );
    let service = super::factory::new(
        point.worker(),
        view.clone(),
        ryo_language::author::concepts::decoded::factory::new(point.worker()),
    );
    let parser = crate::outbound::syntax::adapters::jsonc_parser::factory::new(
        point.storage(),
        view.clone(),
        wiring::source(point.storage()),
    );
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(point.storage()));
    let mut scratch = JsonScratch::default();
    for (source, ordinal) in [
        (b"[1,2]".as_slice(), 1_i64),
        (b"[true,3,4]".as_slice(), 2_i64),
    ] {
        let sink = TreeRead::writer(&mut tree, Count::from(19_usize));

        let request = WalkRequest {
            source: ByteSlice::from(source),
            file: FileId::from(1_u32),
            path: SourcePath::from("array.json"),
            fields: FieldRequest::Wanted,
            fills: FillDemand::Unwanted,
        };
        contract::read(&parser, &mut *sink, &request, &mut scratch);
        let mut file = crate::fixtures::reading::file_reader(&view, &mut scratch)
            .open(TreeRead::finished(sink).as_ref(), &request);
        let number = *file.syntax.table[KindBits::from(Kind::Token(Token::Number))]
            .last()
            .expect("last number");
        assert_eq!(file.modelled, Modelled::Waiting);
        point
            .verify_once(|| {
                let first = service.modelled(&mut file);
                assert_eq!(service.place(first.model, number), Integer::from(ordinal));
                let second = service.modelled(&mut file);
                assert_eq!(service.place(second.model, number), Integer::from(ordinal));
            })
            .expect("one ordinal pass per file on the selected worker");
    }
}
