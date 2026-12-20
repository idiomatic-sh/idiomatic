//! Cases for `FileViewService`: decoded token recording/lookup and source span slicing.
use super::interface::{FileViewReadServicePort as _, FileViewServicePort};
use super::types::{
    ByteBounds, DecodedString, DecodedStringArena, DecodedToken, Decodings, ElementText, JsonFile,
    JsonScratch, JsonSyntax, Modelled, TextSliceBounds,
};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::lib_test::wiring;
use ryo_language::Count;
use ryo_language::FieldCode;
use ryo_language::FileId;
use ryo_language::FileSummary;
use ryo_language::FrozenDictionary;
use ryo_language::Instruments;
use ryo_language::Integer;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::KindBits;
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
use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt::Debug;

/// Source spelling of a JSON value.
type Input = &'static str;
/// Decoded text retrieved back from `FileViewService`.
type Value = Option<Cow<'static, str>>;
/// File view lookups never fail.
type Failure = ();

/// Test cases for `FileViewService`.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("records_and_reads_back_decoded_string_token"),
        word: Word::Succeeds,
        input: || r#""a\nb""#,
        expect: Expect::Value(Some(Cow::Borrowed("a\nb"))),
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
    places: &'a [Integer],
    decodings: &'a Decodings,
}

impl PartialEq<Opened<'_>> for JsonFile<'_> {
    fn eq(&self, other: &Opened<'_>) -> bool {
        self.syntax.file == other.file
            && <&[u8]>::from(self.syntax.text) == other.source
            && usize::from(FileSummary::from(self.syntax.table).elements) == other.count
            && self.modelled == other.modelled
            && self.model.places == other.places
            && self.syntax.decodings == other.decodings
    }
}

/// Check the open view, decoded text and relation cells with independent source bytes.
fn check<W, I>(service: &W, storage: I)
where
    W: FileViewServicePort<Instruments = I>,
    I: Instruments + Debug,
{
    let raw = r#""a\nb""#;
    let decoded_text = "a\nb";
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(storage.clone()));
    let end = Offset::from(u32::try_from(raw.len()).unwrap_or(u32::MAX));
    let sink = TreeRead::writer(&mut tree, Count::from(19_usize));
    sink.enter_node(
        KindBits::from(Kind::Node(Node::JsonText)),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
    );
    sink.token(
        KindBits::from(Kind::Token(Token::String)),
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
        places: HashMap::from([(bounds, range)]),
    };
    let mut state = Decodings::default();
    assert_ne!(state, expected);
    service.record(&mut state, start, end, DecodedString(decoded_text));
    assert_eq!(state, expected);
    assert_eq!(state.places.get(&bounds), Some(&range));
    scratch.parser.decodings = state;
    let request = WalkRequest {
        source: ByteSlice::from(raw.as_bytes()),
        file: FileId::from(2_u32),
        path: SourcePath::from("a.json"),
        fields: FieldRequest::Wanted,
        fills: FillDemand::Unwanted,
    };
    assert_eq!(
        W::Reader::from((service, &mut scratch)).open(TreeRead::finished(sink).as_ref(), &request),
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
    assert_eq!(
        service.decoded(syntax, token),
        DecodedToken::Recorded(DecodedString("a\nb"))
    );
    let mut words = Dictionaries::layer(
        &ryo_provider_fixtures::dictionaries(storage),
        &FrozenDictionary::default(),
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
        ryo_provider_fixtures::dictionaries(QuietKit),
        crate::domain::syntax::factory::new(
            QuietKit,
            ryo_provider_fixtures::cells(QuietKit),
            FileTrees::lookup(&ryo_provider_fixtures::trees(QuietKit)).clone(),
        ),
    );
    let mut scratch = JsonScratch::default();
    let source = raw.as_bytes();
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let sink = TreeRead::writer(&mut tree, Count::from(19_usize));
    let request = WalkRequest {
        source: ByteSlice::from(source),
        file: FileId::from(0_u32),
        path: SourcePath::from("a.json"),
        fields: FieldRequest::Wanted,
        fills: FillDemand::Unwanted,
    };
    crate::outbound::syntax::fixtures::contract::read(
        &crate::outbound::syntax::adapters::jsonc_parser::factory::new(
            QuietKit,
            service.clone(),
            wiring::source(QuietKit),
        ),
        &mut *sink,
        &request,
        &mut scratch,
    );
    let file = crate::fixtures::reading::file_reader(&service, &mut scratch)
        .open(TreeRead::finished(sink).as_ref(), &request);
    match service.decoded(&file.syntax, Position::from(1_u32)) {
        DecodedToken::Recorded(text) => Some(Cow::Owned(text.0.to_owned())),
        DecodedToken::Unrecorded => None,
    }
}

#[test]
fn succeeds() {
    measured_open();
    check(
        &super::factory::new(
            QuietKit,
            ryo_provider_fixtures::dictionaries(QuietKit),
            crate::domain::syntax::factory::new(
                QuietKit,
                ryo_provider_fixtures::cells(QuietKit),
                FileTrees::lookup(&ryo_provider_fixtures::trees(QuietKit)).clone(),
            ),
        ),
        QuietKit,
    );
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Check opening is measured exactly once by the selected view.
fn measured_open() {
    let point = PointProbe::new("ryo_json::domain::file_view::service::FileViewService.open");
    point
        .verify_once(|| {
            check(
                &super::factory::new(
                    point.worker(),
                    ryo_provider_fixtures::dictionaries(point.worker()),
                    crate::domain::syntax::factory::new(
                        point.worker(),
                        ryo_provider_fixtures::cells(point.worker()),
                        FileTrees::lookup(&ryo_provider_fixtures::trees(point.worker())).clone(),
                    ),
                ),
                point.storage(),
            );
        })
        .expect("the selected view opens one file");
}
