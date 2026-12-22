//! What every `syntax` adapter must pass.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::file_view::types::{JsonScratch, ParserScratch};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{Dialect, Kind};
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

/// Match the dialect using the same path rules as the production walk.
pub(crate) fn request(source: &[u8], dialect: Dialect) -> WalkRequest<'_> {
    WalkRequest {
        path: SourcePath::from(match dialect {
            Dialect::Jsonc => "a.jsonc",
            Dialect::Strict => "a.json",
        }),
        file: FileId::from(0_u32),
        source: ByteSlice::from(source),
        fields: FieldRequest::Wanted,
        fills: FillDemand::Unwanted,
    }
}

/// Bind one output writer before reading a file.
pub(crate) fn read<I, S>(
    parser: &S,
    writer: &mut impl TreeRead,
    request: &WalkRequest<'_>,
    scratch: &mut JsonScratch,
) where
    I: Instruments,
    S: SyntaxReadServicePort<I, Scratch = ParserScratch>,
{
    S::Reader::from((parser, writer, &mut scratch.parser))
        .read(request)
        .expect("the fixture parser recovers malformed files");
}

/// What a row of the contract is given: json text.
type Input = &'static str;
/// Whether the table is a tree: one root, and every element's subtree inside its parent's.
type Value = bool;
/// A syntax port refuses nothing: the parser recovers from what it cannot read.
type Failure = ();

/// The contract's rows: a name, one case word, an input and the expected value or error variant.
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
    Case {
        name: CaseName("an_object_with_an_array_gives_a_well_formed_tree"),
        word: Word::Succeeds,
        input: || "{\"a\": [1, true, null, \"s\"], \"b\": {}}\n",
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("a_file_the_library_cannot_read_gives_a_well_formed_tree"),
        word: Word::Succeeds,
        input: || "{\"a\": [1, }",
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("comments_and_trailing_commas_give_a_well_formed_tree"),
        word: Word::Succeeds,
        input: || "// c\n{\"a\": [1,], /* b */}\n",
        expect: Expect::Value(true),
    },
];

/// Whether `table` is a tree: the first element is its own parent, and every other element has a
/// parent among the elements.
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
pub(crate) fn check(adapter: &impl SyntaxReadServicePort<QuietKit, Scratch = ParserScratch>) {
    for dialect in [Dialect::Strict, Dialect::Jsonc] {
        cases::run(CASES, Word::Succeeds, |text| {
            Ok(with_table(QuietKit, adapter, text, dialect, well_formed))
        });
    }
    for (source, token, acceptance, errors) in [
        ("null", Token::Null, SyntaxAcceptance::Accepted, 0_usize),
        ("]", Token::EndArray, SyntaxAcceptance::Rejected, 1_usize),
    ] {
        with_table(QuietKit, adapter, source, Dialect::Strict, |table| {
            assert_eq!(FileSummary::from(table).acceptance, acceptance);
            assert_eq!(usize::from(FileSummary::from(table).errors), errors);
            assert_eq!(usize::from(FileSummary::from(table).elements), 2);
            for (index, kind) in [Kind::Node(Node::JsonText), Kind::Token(token)]
                .into_iter()
                .enumerate()
            {
                let at = Position::from(u32::try_from(index).expect("two elements"));
                assert_eq!(Kind::from(Element::from((table, at)).kind), kind);
                assert_eq!(Element::from((table, at)).parent, Position::from(0_u32));
                let span = Element::from((table, at)).span;
                assert_eq!(u32::from(span.start), 0);
                assert_eq!(usize::try_from(u32::from(span.end)), Ok(source.len()));
            }
        });
    }
    check_reuse(adapter);
    ryo_replay::report::contract_subject(module_path!(), adapter);
}

/// What `look` says of the file tree the adapter walks `text` into.
fn with_table<T, I>(
    kit: I,
    adapter: &impl SyntaxReadServicePort<I, Scratch = ParserScratch>,
    text: &str,
    dialect: Dialect,
    look: impl FnOnce(&FileColumns) -> T,
) -> T
where
    I: Instruments,
{
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(kit));
    let builder = TreeRead::writer(&mut tree, Count::from(64_usize));
    read(
        adapter,
        &mut *builder,
        &request(text.as_bytes(), dialect),
        &mut JsonScratch::default(),
    );
    look(TreeRead::finished(builder).as_ref())
}

/// Every element of the table the adapter walks `source` into, in the order of the tree (each
/// before its children): its kind and the text it spans.
#[must_use = "returns the pre-order sequence of syntax kinds and spanned text"]
pub(crate) fn elements_of<I>(
    kit: I,
    adapter: &impl SyntaxReadServicePort<I, Scratch = ParserScratch>,
    source: &str,
    dialect: Dialect,
) -> Vec<(Kind, String)>
where
    I: Instruments,
{
    with_table(kit, adapter, source, dialect, |table| {
        let mut found = Vec::new();
        let mut pending = vec![Position::from(0_u32)];
        while let Some(at) = pending.pop() {
            let span = Element::from((table, at)).span;
            let start = usize::try_from(u32::from(span.start)).unwrap_or(0);
            let end = usize::try_from(u32::from(span.end)).unwrap_or(0);
            found.push((
                Kind::from(Element::from((table, at)).kind),
                source.get(start..end).unwrap_or_default().to_owned(),
            ));
            pending.extend(Element::from((table, at)).children.iter().rev().copied());
        }
        found
    })
}

/// The same worker can read, recover and read again without retaining earlier strings.
fn check_reuse(adapter: &impl SyntaxReadServicePort<QuietKit, Scratch = ParserScratch>) {
    let mut scratch = JsonScratch::default();
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    for (source, decoded, count) in [
        (
            r#""a\nb""#,
            "a
b",
            1_usize,
        ),
        ("}", "", 0),
        (r#""ok""#, "ok", 1),
    ] {
        let builder = TreeRead::writer(&mut tree, Count::from(19_usize));
        read(
            adapter,
            &mut *builder,
            &request(source.as_bytes(), Dialect::Strict),
            &mut scratch,
        );
        assert_eq!(usize::from(TreeRead::finished(builder).element_count()), 2);
        assert_eq!(scratch.parser.runs.len(), 0);
        let state = &scratch.parser.decodings;
        assert_eq!(state.text.0, decoded);
        assert_eq!(state.places.len(), count);
    }
}

/// Check the numbered contract on a single worker, including abandonment before a root closes.
pub(crate) fn check_projection<S>(adapter: &S)
where
    S: SyntaxReadServicePort<QuietKit, Scratch = ParserScratch>,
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
    let sample = br#"{"\u0061":[1]}"#.as_slice();
    let bad = b"[1,]\xffz".as_slice();
    let edge = br#"{"a":}"#.as_slice();
    for bytes in [sample, bad, edge, b"", sample] {
        let source = ValidatedSource::from(ByteSlice::from(bytes));
        let request = WalkRequest {
            path: SourcePath::from("fixture.json"),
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
                let decoded = &scratch.decodings;
                assert!(decoded.places.is_empty() && decoded.text.0.is_empty());
                prefix = structure;
                reports = errors;
                continue;
            }
            assert_eq!(view.token_state(), TokenState::Materialized);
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
            if bytes == sample || bytes == edge {
                assert_eq!(scratch.decodings.text.0, "a");
            } else {
                assert_eq!(scratch.decodings.text.0, "");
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
            (2, 0, 1, 9),
            (2, 1, 9, 10),
            (3, 0, 10, 11),
            (3, 1, 11, 12),
            (3, 2, 12, 13),
            (1, 2, 13, 14)
        ]
    );
}
