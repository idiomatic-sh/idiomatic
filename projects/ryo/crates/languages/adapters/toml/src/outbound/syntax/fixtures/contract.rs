//! What every `syntax` adapter must pass, restated over `FileColumns` and the `TreeRead` writer.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::Decodings;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use ryo_language::Count;
use ryo_language::Element;
use ryo_language::FileColumns;
use ryo_language::FileId;
use ryo_language::FileSummary;
use ryo_language::Instruments;
use ryo_language::Position;
use ryo_language::SyntaxAcceptance;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreeReportsServicePort as _;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::author::types::ValidatedSource;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as _;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;
use ryo_language::{
    FieldCode, KindBits, Offset, TokenDemand, TokenState, TokenText, TreeEventsServicePort as _,
};
use strum::EnumCount as _;

/// What a row of the contract is given: TOML text.
type Input = &'static str;
/// Whether the tree is well-formed: one root, and every element's parent precedes it with nested spans.
type Value = bool;
/// Infallible contract check.
type Failure = ();

/// The contract's rows: a name, one case word, an input and the expected value. Every implementation runs them.
pub(crate) const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_key_value_gives_a_well_formed_tree"),
        word: Word::Succeeds,
        input: || "name = \"demo\"\n",
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("an_empty_file_gives_a_well_formed_tree"),
        word: Word::Succeeds,
        input: || "",
        expect: Expect::Value(true),
    },
];

/// Construct a request for an ordinary TOML file.
pub(crate) fn request(source: &[u8]) -> WalkRequest<'_> {
    WalkRequest {
        path: SourcePath::from("a.toml"),
        file: FileId::from(0_u32),
        source: ByteSlice::from(source),
        fields: FieldRequest::Wanted,
        fills: FillDemand::Unwanted,
    }
}

/// Bind this visit's writer and parser buffers before reading the input.
pub(crate) fn read<I, S>(
    parser: &S,
    writer: &mut impl TreeRead,
    request: &WalkRequest<'_>,
    scratch: &mut S::Scratch,
) where
    I: Instruments,
    S: SyntaxReadServicePort<I>,
{
    S::Reader::from((parser, writer, scratch))
        .read(request)
        .expect("recoverable TOML errors produce diagnostics");
}

/// Parses `text` through `adapter` into a finished `FileColumns`.
///
/// # Panics
///
/// Panics if `the syntax reader` returns `Err`.
#[must_use = "returns the finished FileColumns produced by the syntax adapter"]
pub(crate) fn tree_of(
    adapter: &impl SyntaxReadServicePort<QuietKit>,
    text: &[u8],
) -> impl TreeRead {
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let kind_count = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT);
    let writer = TreeRead::writer(&mut tree, kind_count);
    let mut scratch = adapter.scratch();
    read(adapter, writer, &request(text), &mut scratch);
    let _finished = TreeRead::finished(writer).as_ref();
    tree
}

/// Whether `tree` is a pre-order tree: non-empty, root is its own parent, and every other element has an earlier parent.
fn well_formed(tree: &FileColumns) -> bool {
    let count = usize::from(FileSummary::from(tree).elements);
    if count == 0 {
        return false;
    }
    let limit = u32::try_from(count).unwrap_or(u32::MAX);
    (0_u32..limit).all(|raw| {
        let pos = Position::from(raw);
        let parent = Element::from((tree, pos)).parent;
        let span = Element::from((tree, pos)).span;
        if raw == 0 {
            parent == pos
        } else {
            let parent_span = Element::from((tree, parent)).span;
            parent < pos && parent_span.start <= span.start && span.end <= parent_span.end
        }
    })
}

/// Runs the contract's rows against one implementation: the fake, or an adapter.
///
/// # Panics
///
/// When the implementation breaks the contract.
pub(crate) fn check(adapter: &impl SyntaxReadServicePort<QuietKit, Scratch: AsRef<Decodings>>) {
    cases::run(CASES, Word::Succeeds, |text| {
        Ok(well_formed(tree_of(adapter, text.as_bytes()).as_ref()))
    });
    check_reuse(adapter);
    let tree = tree_of(adapter, b"bad");
    assert_eq!(
        FileSummary::from(tree.as_ref()).acceptance,
        SyntaxAcceptance::Rejected
    );
    assert!(usize::from(FileSummary::from(tree.as_ref()).errors) > 0);
    ryo_replay::report::contract_subject(module_path!(), adapter);
}

/// Every element of the tree the adapter reads `source` into, in preorder: its kind and the text it spans.
#[must_use = "returns preorder (kind, slice) pairs for the syntax adapter's tree"]
pub(crate) fn elements_of(
    adapter: &impl SyntaxReadServicePort<QuietKit>,
    source: &str,
) -> Vec<(Kind, String)> {
    let tree = tree_of(adapter, source.as_bytes());
    let mut out = Vec::new();
    if usize::from(FileSummary::from(tree.as_ref()).elements) == 0 {
        return out;
    }
    let mut stack = vec![Position::from(0_u32)];
    while let Some(pos) = stack.pop() {
        let span = Element::from((tree.as_ref(), pos)).span;
        let start = usize::try_from(u32::from(span.start)).unwrap_or(0);
        let end = usize::try_from(u32::from(span.end)).unwrap_or(0);
        out.push((
            syntax_types::kind_of(Element::from((tree.as_ref(), pos)).kind),
            source.get(start..end).unwrap_or_default().to_owned(),
        ));
        for &child in Element::from((tree.as_ref(), pos)).children.iter().rev() {
            stack.push(child);
        }
    }
    out
}

/// A malformed file between two assignments must not inherit decoded values or diagnostics.
fn check_reuse(adapter: &impl SyntaxReadServicePort<QuietKit, Scratch: AsRef<Decodings>>) {
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let mut scratch = adapter.scratch();
    let assignment = [
        (Kind::Node(Node::Toml), 0, 0, 5),
        (Kind::Node(Node::Keyval), 0, 0, 5),
        (Kind::Node(Node::Key), 1, 0, 1),
        (Kind::Token(Token::UnquotedKey), 2, 0, 1),
        (Kind::Token(Token::KeyvalSep), 1, 1, 2),
        (Kind::Token(Token::BasicString), 1, 2, 5),
    ];
    let mut integer = assignment;
    integer[0].3 = 3;
    integer[1].3 = 3;
    integer[5] = (Kind::Token(Token::Integer), 1, 2, 3);
    let malformed = [
        (Kind::Node(Node::Toml), 0, 0, 1),
        (Kind::Extra(Extra::Error), 0, 0, 1),
    ];
    for (source, expected, acceptance, errors, decoded) in [
        (
            br#"a="x""#.as_slice(),
            assignment.as_slice(),
            SyntaxAcceptance::Accepted,
            0_usize,
            "x",
        ),
        (
            b"\xff",
            malformed.as_slice(),
            SyntaxAcceptance::Rejected,
            1,
            "",
        ),
        (
            b"a=1",
            integer.as_slice(),
            SyntaxAcceptance::Accepted,
            0,
            "1",
        ),
        (
            br#"b="y""#,
            assignment.as_slice(),
            SyntaxAcceptance::Accepted,
            0,
            "y",
        ),
    ] {
        let writer = TreeRead::writer(
            &mut tree,
            Count::from(Node::COUNT + Token::COUNT + Extra::COUNT),
        );
        read(adapter, writer, &request(source), &mut scratch);
        let table = TreeRead::finished(writer).as_ref();
        assert_eq!(FileSummary::from(table).acceptance, acceptance);
        assert_eq!(usize::from(FileSummary::from(table).errors), errors);
        assert_eq!(
            usize::from(FileSummary::from(table).elements),
            expected.len()
        );
        for (index, &(kind, parent, start, end)) in expected.iter().enumerate() {
            let at = Position::from(u32::try_from(index).expect("small tree"));
            assert_eq!(syntax_types::kind_of(Element::from((table, at)).kind), kind);
            assert_eq!(u32::from(Element::from((table, at)).parent), parent);
            assert_eq!(u32::from(Element::from((table, at)).span.start), start);
            assert_eq!(u32::from(Element::from((table, at)).span.end), end);
        }
        let decodings = scratch.as_ref();
        assert_eq!(decodings.text.0, decoded);
        assert_eq!(decodings.places.len(), usize::from(!decoded.is_empty()));
    }
}

/// Check the numbered contract on a single worker, including abandonment before a root closes.
pub(crate) fn check_projection<S>(adapter: &S)
where
    S: SyntaxReadServicePort<QuietKit, Scratch: AsRef<Decodings>>,
{
    let mut scratch = adapter.scratch();
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let kinds = Count::from(256_usize);
    let abandoned = tree.projected_writer(kinds, TokenDemand::WithTokens, Count::from(1_usize));
    abandoned.defer_tokens();
    abandoned.enter_node(
        KindBits::from(0_u16),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
    );
    abandoned.diagnose(Offset::from(0_u32), Offset::from(1_u32), "abandoned".into());
    let sample = b"a=[1,2]".as_slice();
    let bad = b"x=1\xffz".as_slice();
    for (bytes, expected) in [
        (sample, "12"),
        (bad, "1"),
        (b"key  \t = 42\n", "42"),
        (b"", ""),
        (sample, "12"),
    ] {
        let source = ValidatedSource::from(ByteSlice::from(bytes));
        let request = WalkRequest {
            path: SourcePath::from("fixture.toml"),
            source: ByteSlice::from(&source),
            file: FileId::from(1_u32),
            fields: FieldRequest::Wanted,
            fills: FillDemand::Unwanted,
        };
        let mut prefix = Vec::new();
        let mut reports = Vec::new();
        for demand in [TokenDemand::NodesOnly, TokenDemand::WithTokens] {
            let writer = tree.projected_writer(kinds, demand, Count::from(bytes.len()));
            S::Reader::from((adapter, &mut *writer, &mut scratch))
                .read(&request)
                .expect("recover syntax");
            assert_eq!(writer.token_demand(), demand);
            let view = writer.finished();
            let summary = FileSummary::from(view.as_ref());
            let nodes = u32::try_from(usize::from(summary.nodes)).expect("small tree");
            let elements = u32::try_from(usize::from(summary.elements)).expect("small tree");
            let structure = (0..nodes)
                .map(Position::from)
                .map(|id| {
                    (
                        view.kind_of(id),
                        view.parent_of(id),
                        view.span_of(id),
                        view.field_of(id),
                        view.implied_of(id),
                    )
                })
                .collect::<Vec<_>>();
            let errors = view
                .diagnostics()
                .map(|error| {
                    (
                        error.start,
                        error.end,
                        <&str>::from(error.message).to_owned(),
                    )
                })
                .collect::<Vec<_>>();
            assert!(errors.iter().all(|(_, _, text)| text != "abandoned"));
            let malformed_tail = bytes.len().checked_sub(2).is_some_and(|start| {
                errors.iter().any(|(from, to, _)| {
                    usize::try_from(u32::from(*from)) == Ok(start)
                        && usize::try_from(u32::from(*to)) == Ok(bytes.len())
                })
            });
            assert_eq!(malformed_tail, bytes == bad);
            if demand == TokenDemand::NodesOnly {
                assert_eq!(view.token_state(), TokenState::Deferred);
                assert_eq!(elements, nodes);
                let decoded = scratch.as_ref();
                assert!(decoded.places.is_empty() && decoded.text.0.is_empty());
                prefix = structure;
                reports = errors;
                continue;
            }
            assert_eq!(view.token_state(), TokenState::Materialized);
            assert_eq!(scratch.as_ref().text.0, expected);
            assert_eq!(structure, prefix);
            assert_eq!(errors, reports);
            for parent in (0..nodes).map(Position::from) {
                for (index, &child) in view.children_of(parent).iter().enumerate() {
                    assert_eq!(view.parent_of(child), parent);
                    assert_eq!(
                        usize::try_from(u32::from(view.ordinal_of(child))),
                        Ok(index)
                    );
                }
            }
            if bytes == sample {
                check_slots(view, nodes, elements);
            }
        }
    }
}

/// Pin parser order and mixed child slots independently of the writer.
fn check_slots(view: &impl TreeRead, nodes: u32, elements: u32) {
    let written = (nodes..elements)
        .map(Position::from)
        .filter(|&id| view.decoded_of(id) == TokenText::AsWritten)
        .map(|id| {
            let span = view.span_of(id);
            (
                u32::from(view.parent_of(id)),
                u32::from(view.ordinal_of(id)),
                u32::from(span.start),
                u32::from(span.end),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        written,
        [
            (2, 0, 0, 1),
            (1, 1, 1, 2),
            (3, 0, 2, 3),
            (3, 1, 3, 4),
            (3, 2, 4, 5),
            (3, 3, 5, 6),
            (3, 4, 6, 7)
        ]
    );
}
