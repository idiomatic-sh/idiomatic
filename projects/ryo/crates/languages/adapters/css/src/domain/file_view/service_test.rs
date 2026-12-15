//! Unit tests for `FileViewService`.

use super::interface::FileViewReadServicePort as _;
use super::types::{CssScratch, Decodings, TextBuffer, TextIndex, TextRange};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{Field, Kind, kind_bits};
use crate::fixtures::contract::QuietKit;
use ryo_language::{
    ByteSlice, Count, FieldRequest, FileId, FrozenDictionary, NameText, Offset, Position,
    SourcePath, TextId, TreeWrite as _, WalkRequest,
};

/// Byte offsets within a comment, including an unreadable range.
type Input = (u32, u32);
type Value = std::borrow::Cow<'static, str>;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("whole_comment"),
        word: Word::Succeeds,
        input: || (0, 8),
        expect: Expect::Value(std::borrow::Cow::Borrowed("/* hi */")),
    },
    Case {
        name: CaseName("inside_comment"),
        word: Word::Succeeds,
        input: || (2, 6),
        expect: Expect::Value(std::borrow::Cow::Borrowed(" hi ")),
    },
    Case {
        name: CaseName("past_end"),
        word: Word::Succeeds,
        input: || (6, 9),
        expect: Expect::Value(std::borrow::Cow::Borrowed("")),
    },
];

/// The written comment decodes to the four bytes between its delimiters.
fn expected_comment(span: ryo_language::ByteSpan) -> Decodings {
    Decodings {
        places: std::collections::HashMap::from([(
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
    V: super::interface::FileViewServicePort<Instruments = QuietKit>,
{
    let text = b"/* hi */";
    let mut tree =
        ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(QuietKit));
    let mut scratch = CssScratch::default();
    let sink = ryo_language::TreeRead::writer(&mut tree, Count::from(64_usize));
    let none = ryo_language::FieldCode::from(Field::None);
    sink.enter_node(
        kind_bits(Kind::Node(Node::Stylesheet)),
        none,
        Offset::from(0_u32),
    );
    sink.token(
        kind_bits(Kind::Extra(Extra::Comment)),
        none,
        Offset::from(0_u32),
        Offset::from(8_u32),
    );
    sink.leave_node(Offset::from(8_u32));
    let span = ryo_language::ByteSpan {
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
    scratch.parser.decodings = decoded;
    let request = WalkRequest {
        path: SourcePath::from("style.css"),
        fields: FieldRequest::Wanted,
        source: ByteSlice::from(text.as_slice()),
        file: FileId::from(0_u32),
    };
    let file = V::Reader::from((view, &mut scratch))
        .open(ryo_language::TreeRead::finished(sink).as_ref(), &request);
    let syntax = file.syntax;
    assert_eq!(syntax.file, FileId::from(0_u32));
    assert_eq!(<&[u8]>::from(syntax.text), text);
    assert_eq!(file.line_starts.as_slice(), []);
    let root = Position::from(0_u32);
    let child = Position::from(1_u32);
    assert_eq!(
        view.node_cell(&syntax, child),
        ryo_language::NodeId::from(701_u64)
    );
    assert_eq!(
        view.between(&syntax, span.start, span.end),
        NameText::from("/* hi */")
    );
    assert_eq!(view.kind(&syntax, root), Kind::Node(Node::Stylesheet));
    assert_eq!(view.children(&syntax, root), &[child]);
    assert_eq!(view.parent(&syntax, child), root);
    assert_eq!(view.written(&syntax, child), NameText::from("/* hi */"));
    assert_eq!(view.decoded(&syntax, child), Some(NameText::from(" hi ")));
    assert_eq!(view.span_at(&syntax, child), span);
    // Opening the next file must take its identity from that request.
    let mut next =
        ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(QuietKit));
    let writer = ryo_language::TreeRead::writer(&mut next, Count::from(64_usize));
    writer.enter_node(kind_bits(Kind::Node(Node::Stylesheet)), none, span.start);
    writer.leave_node(span.end);
    let another = WalkRequest {
        file: FileId::from(27_u32),
        ..request
    };
    let table = ryo_language::TreeRead::finished(writer).as_ref();
    ryo_language::walk::interface::WalkScratch::reset_after_file(&mut scratch);
    assert_eq!(
        V::Reader::from((view, &mut scratch))
            .open(table, &another)
            .syntax
            .file,
        FileId::from(27_u32)
    );
    let third = WalkRequest {
        file: FileId::from(41_u32),
        ..another
    };
    let reopened = V::Reader::from((view, &mut scratch)).open(table, &third);
    assert_eq!(reopened.syntax.file, FileId::from(41_u32));
    assert!(std::ptr::eq(reopened.syntax.table, table));
    assert_eq!(reopened.syntax.decodings, &Decodings::default());
    assert_eq!(view.decoded(&reopened.syntax, root), None);
    let mut words = ryo_language::Dictionaries::layer(
        &ryo_language::testing::dictionaries::factory::new(QuietKit),
        &FrozenDictionary::default(),
    );
    assert_eq!(
        view.word(&mut words, NameText::from("hello")),
        ryo_language::Symbol::from(0_u32)
    );
    let frozen = &words;
    let bytes: &[u8] = ryo_language::TextBytes::from(&frozen[TextId::from(0_u32)]).into();
    assert_eq!(bytes, b"hello");
}

/// Read the requested byte range from the comment.
fn subject(
    view: &impl super::interface::FileViewServicePort<Instruments = QuietKit>,
    (start, end): Input,
) -> Value {
    let tree =
        ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(QuietKit));
    let syntax = super::types::Syntax {
        table: tree.as_ref(),
        text: ByteSlice::from(b"/* hi */".as_slice()),
        file: FileId::from(0_u32),
        decodings: &Decodings::default(),
    };
    std::borrow::Cow::Owned(
        <&str>::from(view.between(&syntax, Offset::from(start), Offset::from(end))).to_owned(),
    )
}

#[test]
fn succeeds() {
    measured_completion();
    let view = crate::fixtures::contracts::view(
        QuietKit,
        ryo_language::testing::dictionaries::factory::new(QuietKit),
    );
    run(CASES, Word::Succeeds, |input| Ok(subject(&view, input)));
    let answer = crate::fixtures::reading::reading::<ryo_language::Comment>("/* hi */");
    crate::domain::relations::collections::relations::fixtures::contract::check::<
        ryo_language::Comment,
    >(&answer);
    check(&super::factory::new(
        QuietKit,
        ryo_language::testing::dictionaries::factory::new(QuietKit),
        701_u64,
        |expected, file, at| {
            assert_eq!(file, FileId::from(0_u32));
            assert_eq!(at, Position::from(1_u32));
            ryo_language::NodeId::from(*expected)
        },
    ));
}

/// The worker measures completion once per file.
fn measured_completion() {
    let point = ryo_replay::PointProbe::new("css.walk.finished");
    let reader = crate::fixtures::reading::new(point.worker(), point.storage());
    let summary = point
        .verify_once(|| reader.read_at::<ryo_language::Comment>("site.css", b"/* hi */"))
        .expect("one file completion");
    assert_eq!(summary.row_count, 1);
}
