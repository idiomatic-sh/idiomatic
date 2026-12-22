//! Unit tests for `FileViewService`.
use super::interface::{FileViewReadServicePort as _, FileViewServicePort};
use super::types::{
    DecodedToken, Decodings, ParserScratch, Syntax, TextBuffer, TextIndex, TextRange, WorkerScratch,
};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::buffers::interface::BuffersServicePort as _;
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Field, Kind};
use crate::fixtures::contract::QuietKit;
use ryo_language::ByteSpan;
use ryo_language::Comment;
use ryo_language::Count;
use ryo_language::FieldCode;
use ryo_language::FileId;
use ryo_language::FrozenDictionary;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::NameText;
use ryo_language::NodeId;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::TextBytes;
use ryo_language::TextId;
use ryo_language::TreeEventsServicePort as _;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};
use ryo_language::walk::concepts::walk_provider::interface::WalkScratchServicePort as WalkScratch;
use ryo_replay::PointProbe;
use std::borrow::Cow;
use std::collections::HashMap;

/// Byte offsets within a comment, including an unreadable range.
type Input = (u32, u32);
type Value = Cow<'static, str>;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("whole_comment"),
        word: Word::Succeeds,
        input: || (0, 8),
        expect: Expect::Value(Cow::Borrowed("/* hi */")),
    },
    Case {
        name: CaseName("inside_comment"),
        word: Word::Succeeds,
        input: || (2, 6),
        expect: Expect::Value(Cow::Borrowed(" hi ")),
    },
    Case {
        name: CaseName("past_end"),
        word: Word::Succeeds,
        input: || (6, 9),
        expect: Expect::Value(Cow::Borrowed("")),
    },
];

/// The written comment decodes to the four bytes between its delimiters.
fn expected_comment(span: ByteSpan) -> Decodings {
    Decodings {
        places: HashMap::from([(
            span,
            TextRange {
                start: TextIndex(0),
                end: TextIndex(4),
            },
        )]),
        text: TextBuffer(" hi ".to_owned()),
    }
}

/// Check the same decoded span and tree positions against a handwritten stylesheet.
fn check<V>(view: &V)
where
    V: FileViewServicePort<Instruments = QuietKit>,
{
    let text = b"/* hi */";
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let mut scratch = WorkerScratch::default();
    let sink = TreeRead::writer(&mut tree, Count::from(64_usize));
    let none = FieldCode::from(Field::None);
    sink.enter_node(
        syntax_types::kind_bits(Kind::Node(Node::Stylesheet)),
        none,
        Offset::from(0_u32),
    );
    sink.token(
        syntax_types::kind_bits(Kind::Extra(Extra::Comment)),
        none,
        Offset::from(0_u32),
        Offset::from(8_u32),
    );
    sink.leave_node(Offset::from(8_u32));
    let span = ByteSpan {
        start: Offset::from(0_u32),
        end: Offset::from(8_u32),
    };
    let expected = expected_comment(span);
    let mut decoded = Decodings::default();
    assert_ne!(decoded, expected);
    view.record(
        &mut decoded,
        Offset::from(0_u32),
        Offset::from(8_u32),
        NameText::from(" hi "),
    );
    assert_eq!(decoded, expected);
    scratch.parser = ParserScratch {
        decodings: decoded,
        adapter: (),
    };
    let request = WalkRequest {
        path: SourcePath::from("style.css"),
        fields: FieldRequest::Wanted,
        fills: FillDemand::Unwanted,
        source: ByteSlice::from(text.as_slice()),
        file: FileId::from(0_u32),
    };
    let file = V::Reader::from((view, &mut scratch.view)).open(
        TreeRead::finished(sink).as_ref(),
        &scratch.parser.decodings,
        &request,
    );
    let syntax = file.syntax;
    assert_eq!(syntax.file, FileId::from(0_u32));
    assert_eq!(<&[u8]>::from(syntax.text), text);
    assert_eq!(file.line_starts.as_slice(), []);
    let root = Position::from(0_u32);
    let child = Position::from(1_u32);
    assert_eq!(view.node_cell(&syntax, child), NodeId::from(701_u64));
    assert_eq!(
        view.between(&syntax, span.start, span.end),
        NameText::from("/* hi */")
    );
    assert_eq!(view.kind(&syntax, root), Kind::Node(Node::Stylesheet));
    assert_eq!(view.children(&syntax, root), &[child]);
    assert_eq!(view.parent(&syntax, child), root);
    assert_eq!(view.written(&syntax, child), NameText::from("/* hi */"));
    assert_eq!(
        view.decoded(&syntax, child),
        DecodedToken::Recorded(NameText::from(" hi "))
    );
    assert_eq!(view.span_at(&syntax, child), span);
    check_reopen_after_reset(view, scratch, span, request);
}

/// Opening subsequent files after a scratch reset reflects the new file identity and cleared decodings.
fn check_reopen_after_reset<V>(
    view: &V,
    scratch: WorkerScratch,
    span: ByteSpan,
    request: WalkRequest<'_>,
) where
    V: FileViewServicePort<Instruments = QuietKit>,
{
    let root = Position::from(0_u32);
    let none = FieldCode::from(Field::None);
    let mut next = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let writer = TreeRead::writer(&mut next, Count::from(64_usize));
    writer.enter_node(
        syntax_types::kind_bits(Kind::Node(Node::Stylesheet)),
        none,
        span.start,
    );
    writer.leave_node(span.end);
    let another = WalkRequest {
        file: FileId::from(27_u32),
        ..request
    };
    let table = TreeRead::finished(writer).as_ref();
    let mut buffers = crate::domain::buffers::factory::new(QuietKit, scratch);
    WalkScratch::reset_after_file(&mut buffers);

    let first_state = buffers.state();
    assert_eq!(
        V::Reader::from((view, &mut first_state.view))
            .open(table, &first_state.parser.decodings, &another)
            .syntax
            .file,
        FileId::from(27_u32)
    );
    let third = WalkRequest {
        file: FileId::from(41_u32),
        ..another
    };
    let second_state = buffers.state();
    let reopened = V::Reader::from((view, &mut second_state.view)).open(
        table,
        &second_state.parser.decodings,
        &third,
    );
    assert_eq!(reopened.syntax.file, FileId::from(41_u32));
    assert!(std::ptr::eq(reopened.syntax.table, table));
    assert_eq!(reopened.syntax.decodings, &Decodings::default());
    assert_eq!(
        view.decoded(&reopened.syntax, root),
        DecodedToken::Unrecorded
    );
    let mut words = Dictionaries::layer(
        &ryo_provider_fixtures::dictionaries(QuietKit),
        &FrozenDictionary::default(),
    );
    assert_eq!(
        view.word(&mut words, NameText::from("hello")),
        ryo_language::Symbol::from(0_u32)
    );
    let frozen = &words;
    let bytes: &[u8] = TextBytes::from(&frozen[TextId::from(0_u32)]).into();
    assert_eq!(bytes, b"hello");
}

/// Read the requested byte range from the comment.
fn subject(view: &impl FileViewServicePort<Instruments = QuietKit>, (start, end): Input) -> Value {
    let tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let syntax = Syntax {
        table: tree.as_ref(),
        text: ByteSlice::from(b"/* hi */".as_slice()),
        file: FileId::from(0_u32),
        decodings: &Decodings::default(),
    };
    Cow::Owned(
        <&str>::from(view.between(&syntax, Offset::from(start), Offset::from(end))).to_owned(),
    )
}

#[test]
fn succeeds() {
    measured_completion();
    let view =
        crate::fixtures::contracts::view(QuietKit, ryo_provider_fixtures::dictionaries(QuietKit));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(&view, input)));
    let answer = crate::fixtures::reading::reading::<Comment>("/* hi */");
    crate::domain::relations::collections::relations::fixtures::contract::check::<Comment>(&answer);
    check(&super::factory::new(
        QuietKit,
        ryo_provider_fixtures::dictionaries(QuietKit),
        701_u64,
        |expected, file, at| {
            assert_eq!(file, FileId::from(0_u32));
            assert_eq!(at, Position::from(1_u32));
            NodeId::from(*expected)
        },
    ));
}

/// The worker measures completion once per file.
fn measured_completion() {
    let point = PointProbe::new("css.walk.finished");
    let reader = crate::fixtures::reading::new(point.worker(), point.storage());
    let summary = point
        .verify_once(|| reader.read_at::<Comment>("site.css", b"/* hi */"))
        .expect("one file completion");
    assert_eq!(summary.row_count, 1);
}
