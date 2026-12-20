//! What every `syntax` adapter must pass.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{Decodings, TextIndex, TextRange};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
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

/// What a row of the contract is given: CSS text.
type Input = &'static str;
/// Whether the tree is well-formed: one root, and every element's parent lies within the tree.
type Value = bool;
/// A syntax port refuses nothing: the parser recovers from what it cannot read.
type Failure = ();

/// The contract's rows: a name, one case word, an input and the expected value or error variant. Every implementation runs them.
pub(crate) const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_line_gives_a_well_formed_tree"),
        word: Word::Succeeds,
        input: || "a\n",
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("an_empty_file_gives_a_well_formed_tree"),
        word: Word::Succeeds,
        input: || "",
        expect: Expect::Value(true),
    },
];

/// Whether `table` is a tree: the first element is its own parent, and every other element has a parent among the elements.
fn well_formed(table: &FileColumns) -> bool {
    let count = u32::try_from(usize::from(FileSummary::from(table).elements)).unwrap_or(u32::MAX);
    count > 0
        && (0_u32..count).map(Position::from).all(|at| {
            let parent = Element::from((table, at)).parent;
            if at == Position::from(0_u32) {
                parent == at
            } else {
                parent != at && u32::from(parent) < count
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
        Ok(with_table(QuietKit, adapter, text, well_formed))
    });
    check_reuse(adapter);
    ryo_replay::report::contract_subject(module_path!(), adapter);
}

/// What `look` says of the file tree the adapter walks `text` into.
fn with_table<T, I>(
    kit: I,
    adapter: &impl SyntaxReadServicePort<I>,
    text: &str,
    look: impl FnOnce(&FileColumns) -> T,
) -> T
where
    I: Instruments,
{
    let mut table = FileTrees::empty(&ryo_provider_fixtures::trees(kit));
    let mut scratch = adapter.scratch();
    let builder = TreeRead::writer(&mut table, Count::from(64_usize));
    read(
        adapter,
        &mut *builder,
        &request(text.as_bytes(), SourcePath::from("a.css")),
        &mut scratch,
    );
    look(TreeRead::finished(builder).as_ref())
}

/// Every element of the tree the adapter walks `source` into, in preorder: its kind and the text it spans.
#[must_use = "discarding the collected elements drops test assertions"]
pub(crate) fn elements_of<I>(
    kit: I,
    adapter: &impl SyntaxReadServicePort<I>,
    source: &str,
) -> Vec<(Kind, String)>
where
    I: Instruments,
{
    with_table(kit, adapter, source, |table| {
        let mut found = Vec::new();
        let mut pending = vec![Position::from(0_u32)];
        while let Some(at) = pending.pop() {
            let span = Element::from((table, at)).span;
            let start = usize::try_from(u32::from(span.start)).unwrap_or(0);
            let end = usize::try_from(u32::from(span.end)).unwrap_or(0);
            found.push((
                syntax_types::kind_of(Element::from((table, at)).kind),
                source.get(start..end).unwrap_or_default().to_owned(),
            ));
            pending.extend(Element::from((table, at)).children.iter().rev().copied());
        }
        found
    })
}

/// Construct a CSS walk request for parser checks.
pub(crate) fn request<'a>(source: &'a [u8], path: SourcePath<'a>) -> WalkRequest<'a> {
    WalkRequest {
        path,
        file: FileId::from(0_u32),
        source: ByteSlice::from(source),
        fields: FieldRequest::Wanted,
        fills: FillDemand::Unwanted,
    }
}

/// Bind the writer and scratch for a single file.
pub(crate) fn read<I, S>(
    parser: &S,
    builder: &mut impl TreeRead,
    request: &WalkRequest<'_>,
    scratch: &mut S::Scratch,
) where
    I: Instruments,
    S: SyntaxReadServicePort<I>,
{
    S::Reader::from((parser, builder, scratch))
        .read(request)
        .expect("CSS recovers malformed input");
}

/// A malformed file clears previous comments and cannot taint the next file.
fn check_reuse(adapter: &impl SyntaxReadServicePort<QuietKit, Scratch: AsRef<Decodings>>) {
    let mut scratch = adapter.scratch();
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    for (source, extra, decoded, acceptance, errors) in [
        (
            b"/*first*/".as_slice(),
            Extra::Comment,
            "first",
            SyntaxAcceptance::Accepted,
            0_usize,
        ),
        (b"\xff", Extra::Error, "", SyntaxAcceptance::Rejected, 1),
        (
            b"/*ok*/",
            Extra::Comment,
            "ok",
            SyntaxAcceptance::Accepted,
            0,
        ),
    ] {
        let builder = TreeRead::writer(&mut tree, Count::from(64_usize));
        read(
            adapter,
            &mut *builder,
            &request(source, SourcePath::from("a.css")),
            &mut scratch,
        );
        let table = TreeRead::finished(builder).as_ref();
        assert_eq!(FileSummary::from(table).acceptance, acceptance);
        assert_eq!(usize::from(FileSummary::from(table).errors), errors);
        assert_eq!(usize::from(FileSummary::from(table).elements), 2);
        for (index, kind) in [
            (0_u32, Kind::Node(Node::Stylesheet)),
            (1_u32, Kind::Extra(extra)),
        ] {
            let at = Position::from(index);
            assert_eq!(syntax_types::kind_of(Element::from((table, at)).kind), kind);
            assert_eq!(Element::from((table, at)).parent, Position::from(0_u32));
            let span = Element::from((table, at)).span;
            assert_eq!(u32::from(span.start), 0);
            assert_eq!(usize::try_from(u32::from(span.end)), Ok(source.len()));
        }
        let span = Element::from((table, Position::from(1_u32))).span;
        let expected = (!decoded.is_empty()).then_some(TextRange {
            start: TextIndex(0),
            end: TextIndex(decoded.len()),
        });
        let decodings = scratch.as_ref();
        assert_eq!(decodings.places.get(&span).copied(), expected);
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
    let sample = b"a{x:f(y)}".as_slice();
    let bad = b"/*ok*/\xffz".as_slice();
    let edge =
        b"\xef\xbb\xbfa { width: calc(1px ]); bad; }\n@media screen { b { color: red; } }\xffz"
            .as_slice();
    for bytes in [sample, bad, edge, b"", sample] {
        let source = ValidatedSource::from(ByteSlice::from(bytes));
        let request = WalkRequest {
            path: SourcePath::from("fixture.css"),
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
            assert_eq!(malformed_tail, bytes == bad || bytes == edge);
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
            assert_eq!(
                scratch.as_ref().text.0,
                if bytes == bad { "ok" } else { "" }
            );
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
            (1, 0, 0, 1),
            (1, 1, 1, 2),
            (2, 0, 2, 3),
            (2, 1, 3, 4),
            (3, 0, 4, 6),
            (3, 1, 6, 7),
            (3, 2, 7, 8),
            (1, 3, 8, 9)
        ]
    );
}
