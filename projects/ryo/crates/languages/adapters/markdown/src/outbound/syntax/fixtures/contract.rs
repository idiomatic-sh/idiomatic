//! What every `syntax` adapter must pass.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{
    DefinitionRecord, ParserScratch, PendingCarry, TextSlice, TokenSpan,
};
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
use ryo_language::SyntaxAcceptance::Accepted;
use ryo_language::SyntaxAcceptance::Rejected;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreeReportsServicePort as _;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::author::types::ValidatedSource;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as _;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort as SyntaxOutboundPort;
use ryo_language::{
    FieldCode, KindBits, Offset, TokenDemand, TokenState, TokenText, TreeEventsServicePort as _,
};

/// Select the same file identity and field projection for every parser contract case.
fn request(source: &[u8]) -> WalkRequest<'_> {
    WalkRequest {
        path: SourcePath::from("fixture.md"),
        source: source.into(),
        file: FileId::from(0_u32),
        fields: FieldRequest::Wanted,
        fills: FillDemand::Unwanted,
    }
}

/// Bind a reader to one fixture and lend it the worker's buffers.
pub(crate) fn read<I, S>(
    adapter: &S,
    source: &[u8],
    builder: &mut impl TreeRead,
    scratch: &mut ParserScratch,
) where
    I: Instruments,
    S: SyntaxOutboundPort<I, Scratch = ParserScratch>,
{
    let request = request(source);
    S::Reader::from((adapter, builder, scratch))
        .read(&request)
        .expect("recoverable Markdown");
}

/// What a row of the contract is given: Markdown text.
type Input = &'static str;
/// Whether the tree is well-formed: one root, and every element's parent is in range.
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
        && (0..count).map(Position::from).all(|at| {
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
pub(crate) fn check(adapter: &impl SyntaxOutboundPort<QuietKit, Scratch = ParserScratch>) {
    cases::run(CASES, Word::Succeeds, |text| {
        Ok(with_table(adapter, text, well_formed))
    });
    reuse(adapter);
    valid_prefix(adapter);
    ryo_replay::report::contract_subject(module_path!(), adapter);
}

/// What `look` says of the file tree the adapter walks `text` into.
fn with_table<T>(
    adapter: &impl SyntaxOutboundPort<QuietKit, Scratch = ParserScratch>,
    text: &str,
    look: impl FnOnce(&FileColumns) -> T,
) -> T {
    let mut table = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let builder = TreeRead::writer(&mut table, Count::from(64_usize));
    read(
        adapter,
        text.as_bytes(),
        &mut *builder,
        &mut ParserScratch::default(),
    );
    look(TreeRead::finished(builder).as_ref())
}

/// Every element of the tree the adapter walks `source` into, in preorder: its kind and the
/// text it spans.
#[must_use = "discarding the returned value drops computed elements"]
pub(crate) fn elements_of(
    adapter: &impl SyntaxOutboundPort<QuietKit, Scratch = ParserScratch>,
    source: &str,
) -> Vec<(Kind, String)> {
    with_table(adapter, source, |table| {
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

/// The same writer storage handles a malformed file between two valid documents.
fn reuse(adapter: &impl SyntaxOutboundPort<QuietKit, Scratch = ParserScratch>) {
    let mut table = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let mut scratch = ParserScratch::default();
    for (bytes, acceptance, leaf, errors) in [
        ("café".as_bytes(), Accepted, Kind::Node(Node::Text), 0_usize),
        (&b"\xff"[..], Rejected, Kind::Extra(Extra::Error), 1),
        (&b"x"[..], Accepted, Kind::Node(Node::Text), 0),
    ] {
        scratch.decodings.text.0.push_str("prior file");
        scratch.walk.definition_labels.0.push_str("prior label");
        scratch.walk.definitions.push(DefinitionRecord {
            start: 0_u32.into(),
            end: 1_u32.into(),
            label: TextSlice {
                start: 0_usize.into(),
                end: 1_usize.into(),
            },
        });
        scratch.walk.pending_state = PendingCarry::Carrying;
        let _old = scratch.decodings.places.insert(
            TokenSpan {
                start: 0_u32.into(),
                end: 5_u32.into(),
            },
            TextSlice {
                start: 0_usize.into(),
                end: 5_usize.into(),
            },
        );
        let builder = TreeRead::writer(&mut table, Count::from(64_usize));
        read(adapter, bytes, &mut *builder, &mut scratch);
        let tree = TreeRead::finished(builder).as_ref();
        assert_eq!(FileSummary::from(tree).acceptance, acceptance);
        assert_eq!(usize::from(FileSummary::from(tree).errors), errors);
        let last = if errors == 0 { 2_u32 } else { 1 };
        assert_eq!(
            usize::from(FileSummary::from(tree).elements),
            usize::try_from(last + 1).expect("small tree")
        );
        let first_child = if errors == 0 {
            Kind::Node(Node::Paragraph)
        } else {
            Kind::Extra(Extra::Error)
        };
        assert_eq!(
            syntax_types::kind_of(Element::from((tree, Position::from(1_u32))).kind),
            first_child
        );
        for n in 0..=last {
            let at = Position::from(n);
            assert_eq!(
                u32::from(Element::from((tree, at)).parent),
                n.saturating_sub(1)
            );
            let span = Element::from((tree, at)).span;
            assert_eq!(
                (u32::from(span.start), u32::from(span.end)),
                (0, u32::try_from(bytes.len()).expect("small fixture"))
            );
        }
        assert_eq!(
            syntax_types::kind_of(Element::from((tree, Position::from(0_u32))).kind),
            Kind::Node(Node::Root)
        );
        assert_eq!(
            syntax_types::kind_of(Element::from((tree, Position::from(last))).kind),
            leaf
        );
        assert_eq!(scratch.decodings.text.0, "");
        assert_eq!(scratch.decodings.places.len(), 0);
        assert_eq!(scratch.walk.definition_labels.0, "");
        assert_eq!(scratch.walk.definitions.len(), 0);
        assert_eq!(scratch.walk.pending_state, PendingCarry::Empty);
        assert_eq!(scratch.walk.numbered_open.len(), 0);
        assert_eq!(scratch.walk.sections.len(), 0);
        assert_eq!(scratch.walk.open.len(), 0);
    }
}

/// A bad byte must not erase the complete text before it.
fn valid_prefix(adapter: &impl SyntaxOutboundPort<QuietKit, Scratch = ParserScratch>) {
    let mut storage = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let builder = TreeRead::writer(&mut storage, Count::from(64_usize));
    read(
        adapter,
        b"ab\xffcd",
        &mut *builder,
        &mut ParserScratch::default(),
    );
    let tree = TreeRead::finished(builder).as_ref();
    assert_eq!(usize::from(FileSummary::from(tree).elements), 4);
    assert_eq!(usize::from(FileSummary::from(tree).errors), 1);
    assert_eq!(FileSummary::from(tree).acceptance, Rejected);
    for (n, start, end, parent, kind) in [
        (1_u32, 0, 2, 0, Kind::Node(Node::Paragraph)),
        (2_u32, 0, 2, 1, Kind::Node(Node::Text)),
        (3_u32, 2, 5, 0, Kind::Extra(Extra::Error)),
    ] {
        let at = Position::from(n);
        assert_eq!(syntax_types::kind_of(Element::from((tree, at)).kind), kind);
        assert_eq!(u32::from(Element::from((tree, at)).parent), parent);
        let span = Element::from((tree, at)).span;
        assert_eq!((u32::from(span.start), u32::from(span.end)), (start, end));
    }
}

/// Check the numbered contract on a single worker, including abandonment before a root closes.
pub(crate) fn check_projection<S>(adapter: &S)
where
    S: SyntaxOutboundPort<QuietKit, Scratch = ParserScratch>,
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
    let sample = b"a *b*".as_slice();
    let bad = b"`x`\xffz".as_slice();
    let edge = b"[ref]: /target \"Title\"\n\n[link][ref]\n".as_slice();
    for bytes in [sample, bad, edge, b"", sample] {
        let source = ValidatedSource::from(ByteSlice::from(bytes));
        let request = WalkRequest {
            path: SourcePath::from("fixture.markdown"),
            source: ByteSlice::from(&source),
            file: FileId::from(1_u32),
            fields: FieldRequest::Wanted,
            fills: FillDemand::Unwanted,
        };
        let (mut prefix, mut reports) = (Vec::new(), Vec::new());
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
                let decoded = &scratch.decodings;
                assert!(decoded.places.is_empty() && decoded.text.0.is_empty());
                prefix = structure;
                reports = errors;
                continue;
            }
            assert_eq!(view.token_state(), TokenState::Materialized);
            assert_eq!(
                scratch.decodings.text.0,
                if bytes == bad {
                    "x"
                } else if bytes == edge {
                    "ref/target"
                } else {
                    ""
                }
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
        [(1, 0, 0, 2), (2, 0, 2, 3), (2, 1, 3, 4), (2, 2, 4, 5)]
    );
}
