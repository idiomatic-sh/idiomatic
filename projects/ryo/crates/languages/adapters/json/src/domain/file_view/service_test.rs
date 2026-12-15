//! Cases for `FileViewService`: decoded token recording/lookup and source span slicing.

use super::interface::{FileViewReadServicePort as _, FileViewServicePort as _};
use super::types::{
    ByteBounds, DecodedString, DecodedStringArena, Decodings, ElementText, JsonFile, JsonScratch,
    JsonSyntax, Modelled, TextSliceBounds,
};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use ryo_language::{ByteSlice, Count, FieldCode, FileId, Offset, Position, TreeWrite as _};

/// Source spelling of a JSON value.
type Input = &'static str;
/// Decoded text retrieved back from `FileViewService`.
type Value = Option<std::borrow::Cow<'static, str>>;
/// File view lookups never fail.
type Failure = ();

/// Test cases for `FileViewService`.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("records_and_reads_back_decoded_string_token"),
        word: Word::Succeeds,
        input: || r#""a\nb""#,
        expect: Expect::Value(Some(std::borrow::Cow::Borrowed("a\nb"))),
    },
    Case {
        name: CaseName("a_number_has_no_decoded_string"),
        word: Word::Succeeds,
        input: || "42",
        expect: Expect::Value(None),
    },
];

/// Expected file data immediately after committing a single token.
#[derive(Debug)]
struct Opened<'a> {
    source: &'a [u8],
    file: FileId,
    count: usize,
    modelled: Modelled,
    places: &'a [ryo_language::Integer],
    decodings: &'a Decodings,
}

impl PartialEq<Opened<'_>> for JsonFile<'_> {
    fn eq(&self, other: &Opened<'_>) -> bool {
        self.syntax.file == other.file
            && <&[u8]>::from(self.syntax.text) == other.source
            && usize::from(ryo_language::FileSummary::from(self.syntax.table).elements)
                == other.count
            && self.modelled == other.modelled
            && self.model.places == other.places
            && self.syntax.decodings == other.decodings
    }
}

/// Check the open view, decoded text and relation cells with independent source bytes.
fn check<W, I>(service: &W, storage: I)
where
    W: super::interface::FileViewServicePort<Instruments = I>,
    I: ryo_language::Instruments + std::fmt::Debug,
{
    let raw = r#""a\nb""#;
    let decoded_text = "a\nb";
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(
        storage.clone(),
    ));
    let end = Offset::from(u32::try_from(raw.len()).unwrap_or(u32::MAX));
    let sink = ryo_language::TreeRead::writer(&mut tree, Count::from(19_usize));
    sink.enter_node(
        ryo_language::KindBits::from(Kind::Node(Node::JsonText)),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
    );
    sink.token(
        ryo_language::KindBits::from(Kind::Token(Token::String)),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
        end,
    );
    sink.leave_node(end);
    let mut scratch = JsonScratch::default();
    let start = Offset::from(0_u32);
    let bounds = ByteBounds { start, end };
    let range = TextSliceBounds {
        from: Count::from(0_usize),
        to: Count::from(3_usize),
    };
    let expected = Decodings {
        text: DecodedStringArena("a\nb".to_owned()),
        places: std::collections::HashMap::from([(bounds, range)]),
    };
    let mut state = Decodings::default();
    assert_ne!(state, expected);
    service.record(&mut state, start, end, DecodedString(decoded_text));
    assert_eq!(state, expected);
    assert_eq!(state.places.get(&bounds), Some(&range));
    scratch.parser.decodings = state;
    let request = ryo_language::WalkRequest {
        source: ByteSlice::from(raw.as_bytes()),
        file: FileId::from(2_u32),
        path: ryo_language::SourcePath::from("a.json"),
        fields: ryo_language::FieldRequest::Wanted,
    };
    assert_eq!(
        W::Reader::from((service, &mut scratch))
            .open(ryo_language::TreeRead::finished(sink).as_ref(), &request),
        Opened {
            source: raw.as_bytes(),
            file: FileId::from(2_u32),
            count: 2,
            modelled: Modelled::Waiting,
            places: &[],
            decodings: &expected,
        }
    );
    let syntax = &JsonSyntax {
        table: tree.as_ref(),
        text: request.source,
        file: request.file,
        decodings: &scratch.parser.decodings,
    };
    let root = Position::from(0_u32);
    let token = Position::from(1_u32);
    assert_eq!(service.kind(syntax, token), Kind::Token(Token::String));
    assert_eq!(service.children(syntax, root), &[token]);
    assert_eq!(service.parent(syntax, token), root);
    assert_eq!(service.written(syntax, token), ElementText(raw));
    assert_eq!(service.between(syntax, end, start), ElementText(""));
    assert_eq!(
        service.span_at(syntax, token),
        ryo_language::ByteSpan { start, end }
    );
    assert_eq!(
        service.node_cell(syntax, token),
        ryo_language::NodeId::from(0x2_0000_0001_u64)
    );
    assert_eq!(service.decoded(syntax, token), Some(DecodedString("a\nb")));
    let mut words = ryo_language::Dictionaries::layer(
        &ryo_language::testing::dictionaries::factory::new(storage),
        &ryo_language::FrozenDictionary::default(),
    );
    assert_eq!(
        service.word(&mut words, ElementText(decoded_text)),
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

/// Exercise the same decoding path on each spelling.
fn subject(raw: Input) -> Value {
    let service = super::factory::new(
        QuietKit,
        ryo_language::testing::dictionaries::factory::new(QuietKit),
        crate::domain::syntax::factory::new(
            QuietKit,
            ryo_language::CellsService,
            ryo_language::FileTrees::lookup(&ryo_language::testing::trees::factory::new(QuietKit))
                .clone(),
        ),
    );
    let mut scratch = JsonScratch::default();
    let source = raw.as_bytes();
    let mut tree =
        ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(QuietKit));
    let sink = ryo_language::TreeRead::writer(&mut tree, Count::from(19_usize));
    let request = ryo_language::WalkRequest {
        source: ByteSlice::from(source),
        file: FileId::from(0_u32),
        path: ryo_language::SourcePath::from("a.json"),
        fields: ryo_language::FieldRequest::Wanted,
    };
    crate::outbound::syntax::fixtures::contract::read(
        &crate::outbound::syntax::adapters::jsonc_parser::factory::new(
            QuietKit,
            service.clone(),
            ryo_language::SourceTextService::owned(QuietKit),
        ),
        &mut *sink,
        &request,
        &mut scratch,
    );
    let file = crate::fixtures::reading::file_reader(&service, &mut scratch)
        .open(ryo_language::TreeRead::finished(sink).as_ref(), &request);
    service
        .decoded(&file.syntax, Position::from(1_u32))
        .map(|text| std::borrow::Cow::Owned(text.0.to_owned()))
}

#[test]
fn succeeds() {
    measured_open();
    check(
        &super::factory::new(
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
        QuietKit,
    );
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Check opening is measured exactly once by the selected view.
fn measured_open() {
    let point =
        ryo_replay::PointProbe::new("ryo_json::domain::file_view::service::FileViewService.open");
    point
        .verify_once(|| {
            check(
                &super::factory::new(
                    point.worker(),
                    ryo_language::testing::dictionaries::factory::new(point.worker()),
                    crate::domain::syntax::factory::new(
                        point.worker(),
                        ryo_language::CellsService,
                        ryo_language::FileTrees::lookup(
                            &ryo_language::testing::trees::factory::new(point.worker()),
                        )
                        .clone(),
                    ),
                ),
                point.storage(),
            );
        })
        .expect("the selected view opens one file");
}
