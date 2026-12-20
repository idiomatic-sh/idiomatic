//! Unit cases for `FileViewService`.
use super::interface::{FileViewReadServicePort as _, FileViewServicePort};
use super::types::{
    DecodedArena, DecodedSlice, DecodedToken, Decodings, TextSlice, TomlScratch, TomlSyntax,
    WrittenSlice,
};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Field, Kind};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use ryo_language::ByteSpan;
use ryo_language::Count;
use ryo_language::FieldCode;
use ryo_language::FileId;
use ryo_language::FrozenDictionary;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::TreeEventsServicePort as _;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};
use ryo_replay::PointProbe;
use std::collections::HashMap;
use std::fmt::Debug;

/// Scenarios exercising `FileViewService`.
#[derive(Clone, Copy, Debug)]
enum Scenario {
    /// Decoded token text recorded at a span is returned by `decoded`.
    RecordAndDecode,
    /// Interning the same string twice returns the same symbol.
    WordInterning,
}

/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = bool;
/// Infallible unit test.
type Failure = ();

/// Table of `file_view` service cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("record_and_decode_round_trips_token_text"),
        word: Word::Succeeds,
        input: || Scenario::RecordAndDecode,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("word_interns_equal_strings_to_same_symbol"),
        word: Word::Succeeds,
        input: || Scenario::WordInterning,
        expect: Expect::Value(true),
    },
];

/// Runs one `file_view` scenario.
fn subject(scenario: Input) -> Value {
    let service = super::factory::new(
        QuietKit,
        ryo_provider_fixtures::dictionaries(QuietKit),
        ryo_provider_fixtures::cells(QuietKit),
    );
    match scenario {
        Scenario::RecordAndDecode => {
            let mut file_tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
            let writer = TreeRead::writer(&mut file_tree, Count::from(32_usize));
            writer.enter_node(
                syntax_types::kind_bits(Kind::Node(Node::Toml)),
                FieldCode::from(Field::None),
                Offset::from(0_u32),
            );
            writer.token(
                syntax_types::kind_bits(Kind::Token(Token::BasicString)),
                FieldCode::from(Field::None),
                Offset::from(0_u32),
                Offset::from(6_u32),
            );
            writer.leave_node(Offset::from(6_u32));
            let table = TreeRead::finished(writer).as_ref();
            let mut decodings = Decodings::default();
            service.record(
                &mut decodings,
                Offset::from(0_u32),
                Offset::from(6_u32),
                DecodedSlice("a\nb"),
            );
            let syntax = TomlSyntax {
                table,
                text: ByteSlice::from(b"\"a\\nb\"".as_slice()),
                file: FileId::from(0_u32),
                decodings: &decodings,
            };
            let pos = Position::from(1_u32);
            service.decoded(&syntax, pos) == DecodedToken::Recorded(DecodedSlice("a\nb"))
                && service.written(&syntax, pos) == WrittenSlice("\"a\\nb\"")
                && service.kind(&syntax, pos) == Kind::Token(Token::BasicString)
        }
        Scenario::WordInterning => {
            let mut words = Dictionaries::layer(
                &ryo_provider_fixtures::dictionaries(QuietKit),
                &FrozenDictionary::default(),
            );
            let first = service.word(&mut words, NameText::from("package"));
            let second = service.word(&mut words, NameText::from("package"));
            let other = service.word(&mut words, NameText::from("version"));
            first == second && first != other
        }
    }
}

/// Check the open view, decoded text and relation cells with independent source bytes.
fn check<I, V>(service: &V, storage: I)
where
    V: FileViewServicePort<Instruments = I>,
    I: Instruments + Debug,
{
    let raw = r#""a\nb""#;
    let decoded_text = "a\nb";
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(storage.clone()));
    let end = Offset::from(u32::try_from(raw.len()).unwrap_or(u32::MAX));
    let sink = TreeRead::writer(&mut tree, Count::from(32_usize));
    sink.enter_node(
        syntax_types::kind_bits(Kind::Node(Node::Toml)),
        FieldCode::from(Field::None),
        Offset::from(0_u32),
    );
    sink.token(
        syntax_types::kind_bits(Kind::Token(Token::BasicString)),
        FieldCode::from(Field::None),
        Offset::from(0_u32),
        end,
    );
    sink.leave_node(end);
    let mut scratch = TomlScratch::default();
    let start = Offset::from(0_u32);
    let bounds = ByteSpan { start, end };
    let range = TextSlice {
        start: Count::from(0_usize),
        end: Count::from(3_usize),
    };
    let expected = Decodings {
        text: DecodedArena("a\nb".to_owned()),
        places: HashMap::from([(bounds, range)]),
    };
    let mut state = Decodings::default();
    assert_ne!(state, expected);
    service.record(&mut state, start, end, DecodedSlice(decoded_text));
    assert_eq!(state, expected);
    assert_eq!(state.places.get(&bounds), Some(&range));
    let request = WalkRequest {
        source: ByteSlice::from(raw.as_bytes()),
        file: FileId::from(2_u32),
        path: SourcePath::from("a.toml"),
        fields: FieldRequest::Wanted,
        fills: FillDemand::Unwanted,
    };
    assert_eq!(
        V::Reader::from((service, &mut scratch))
            .open(TreeRead::finished(sink).as_ref(), &state, &request)
            .syntax
            .file,
        FileId::from(2_u32)
    );
    let syntax = &TomlSyntax {
        table: tree.as_ref(),
        text: request.source,
        file: request.file,
        decodings: &state,
    };
    let root = Position::from(0_u32);
    let token = Position::from(1_u32);
    assert_eq!(
        service.key_text(syntax, token),
        crate::domain::key_slots::types::KeyText("a\nb")
    );
    assert_eq!(service.kind(syntax, token), Kind::Token(Token::BasicString));
    assert_eq!(service.children(syntax, root), &[token]);
    assert_eq!(service.parent(syntax, token), root);
    assert_eq!(service.written(syntax, token), WrittenSlice(raw));
    assert_eq!(service.between(syntax, end, start), WrittenSlice(""));
    assert_eq!(service.span_at(syntax, token), ByteSpan { start, end });
    assert_eq!(
        service.node_cell(syntax, token),
        ryo_language::NodeId::from(0x2_0000_0001_u64)
    );
    assert_eq!(
        service.decoded(syntax, token),
        DecodedToken::Recorded(DecodedSlice("a\nb"))
    );
    let mut words = Dictionaries::layer(
        &ryo_provider_fixtures::dictionaries(storage),
        &FrozenDictionary::default(),
    );
    assert_eq!(
        service.word(&mut words, NameText::from(decoded_text)),
        ryo_language::Symbol::from(0_u32)
    );
    let lookup = &words;
    assert_eq!(
        <&[u8]>::from(ryo_language::TextBytes::from(
            &lookup[ryo_language::TextId::from(0_u32)]
        )),
        b"a\nb"
    );
}

#[test]
fn succeeds() {
    check(
        &super::factory::new(
            QuietKit,
            ryo_provider_fixtures::dictionaries(QuietKit),
            ryo_provider_fixtures::cells(QuietKit),
        ),
        QuietKit,
    );
    let point = PointProbe::new("ryo_toml::domain::file_view::service::FileViewService.open");
    point
        .verify_once(|| {
            check(
                &super::factory::new(
                    point.worker(),
                    ryo_provider_fixtures::dictionaries(point.worker()),
                    ryo_provider_fixtures::cells(point.worker()),
                ),
                point.storage(),
            );
        })
        .expect("the selected view opens one file");
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
