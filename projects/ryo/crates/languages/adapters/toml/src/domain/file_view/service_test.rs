//! Unit cases for `FileViewService`.

use super::interface::{FileViewReadServicePort as _, FileViewServicePort};
use super::types::{DecodedArena, TextSlice, TomlScratch};
use super::types::{DecodedSlice, Decodings, TomlSyntax, WrittenSlice};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{field_bits, kind_bits};
use crate::domain::syntax::types::{Field, Kind};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use ryo_language::ByteSpan;
use ryo_language::{
    ByteSlice, Count, FileId, FrozenDictionary, NameText, Offset, Position, TreeWrite as _,
};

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
        ryo_language::testing::dictionaries::factory::new(QuietKit),
        ryo_language::CellsService,
    );
    match scenario {
        Scenario::RecordAndDecode => {
            let mut file_tree = ryo_language::FileTrees::empty(
                &ryo_language::testing::trees::factory::new(QuietKit),
            );
            let writer = ryo_language::TreeRead::writer(&mut file_tree, Count::from(32_usize));
            writer.enter_node(
                kind_bits(Kind::Node(Node::Toml)),
                field_bits(Field::None),
                Offset::from(0_u32),
            );
            writer.token(
                kind_bits(Kind::Token(Token::BasicString)),
                field_bits(Field::None),
                Offset::from(0_u32),
                Offset::from(6_u32),
            );
            writer.leave_node(Offset::from(6_u32));
            let table = ryo_language::TreeRead::finished(writer).as_ref();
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
            service.decoded(&syntax, pos) == Some(DecodedSlice("a\nb"))
                && service.written(&syntax, pos) == WrittenSlice("\"a\\nb\"")
                && service.kind(&syntax, pos) == Kind::Token(Token::BasicString)
        }
        Scenario::WordInterning => {
            let mut words = ryo_language::Dictionaries::layer(
                &ryo_language::testing::dictionaries::factory::new(QuietKit),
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
fn check<I>(service: &impl FileViewServicePort<Instruments = I>, storage: I)
where
    I: ryo_language::Instruments + std::fmt::Debug,
{
    let raw = r#""a\nb""#;
    let decoded_text = "a\nb";
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(
        storage.clone(),
    ));
    let end = Offset::from(u32::try_from(raw.len()).unwrap_or(u32::MAX));
    let sink = ryo_language::TreeRead::writer(&mut tree, Count::from(32_usize));
    sink.enter_node(
        kind_bits(Kind::Node(Node::Toml)),
        field_bits(Field::None),
        Offset::from(0_u32),
    );
    sink.token(
        kind_bits(Kind::Token(Token::BasicString)),
        field_bits(Field::None),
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
        places: std::collections::HashMap::from([(bounds, range)]),
    };
    let mut state = Decodings::default();
    assert_ne!(state, expected);
    service.record(&mut state, start, end, DecodedSlice(decoded_text));
    assert_eq!(state, expected);
    assert_eq!(state.places.get(&bounds), Some(&range));
    scratch.parser.decodings = state;
    let request = ryo_language::WalkRequest {
        source: ByteSlice::from(raw.as_bytes()),
        file: FileId::from(2_u32),
        path: ryo_language::SourcePath::from("a.toml"),
        fields: ryo_language::FieldRequest::Wanted,
    };
    assert_eq!(
        crate::fixtures::reading::file_reader(service, &mut scratch)
            .open(ryo_language::TreeRead::finished(sink).as_ref(), &request)
            .syntax
            .file,
        FileId::from(2_u32)
    );
    let syntax = &TomlSyntax {
        table: tree.as_ref(),
        text: request.source,
        file: request.file,
        decodings: &scratch.parser.decodings,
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
    assert_eq!(service.decoded(syntax, token), Some(DecodedSlice("a\nb")));
    let mut words = ryo_language::Dictionaries::layer(
        &ryo_language::testing::dictionaries::factory::new(storage),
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
            ryo_language::testing::dictionaries::factory::new(QuietKit),
            ryo_language::CellsService,
        ),
        QuietKit,
    );
    let point =
        ryo_replay::PointProbe::new("ryo_toml::domain::file_view::service::FileViewService.open");
    point
        .verify_once(|| {
            check(
                &super::factory::new(
                    point.worker(),
                    ryo_language::testing::dictionaries::factory::new(point.worker()),
                    ryo_language::CellsService,
                ),
                point.storage(),
            );
        })
        .expect("the selected view opens one file");
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
