//! What every `syntax` adapter must pass.

use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;

use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Kind, kind_of};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use ryo_language::Count;
use ryo_language::Element;
use ryo_language::ElementForm;
use ryo_language::FileId;
use ryo_language::FileSummary;
use ryo_language::Position;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreeReportsServicePort as _;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::types::FieldRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as _;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;
/// What a row of the contract is given: go text.
type Input = &'static str;
/// Whether the table is a tree: one root, and every element's subtree inside its parent's.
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

/// Whether `tree` is a well-formed tree: non-empty, root self-parented, every element's parent valid,
/// and every node's subtree inside its parent's.
fn well_formed(tree: &impl TreeRead) -> bool {
    let element_count =
        u32::try_from(usize::from(FileSummary::from(tree.as_ref()).elements)).unwrap_or(0);
    let node_count =
        u32::try_from(usize::from(FileSummary::from(tree.as_ref()).nodes)).unwrap_or(0);
    if element_count == 0 {
        return false;
    }
    (0..element_count).all(|idx| {
        let position = Position::from(idx);
        let parent = Element::from((tree.as_ref(), position)).parent;
        let end = u32::from(Element::from((tree.as_ref(), position)).subtree_end);
        if idx == 0 {
            return parent == position && end <= node_count;
        }
        let parent_idx = u32::from(parent);
        if parent_idx >= node_count {
            return false;
        }
        match tree.form_of(position) {
            ElementForm::Node => {
                parent_idx < idx
                    && end <= node_count
                    && end <= u32::from(Element::from((tree.as_ref(), parent)).subtree_end)
            }
            ElementForm::Token => true,
        }
    })
}

/// Runs the contract's rows against one implementation: the fake, or an adapter.
///
/// # Panics
///
/// When the implementation breaks the contract.
pub(crate) fn check(adapter: &impl SyntaxReadServicePort<QuietKit>) {
    cases::run(CASES, Word::Succeeds, |text| {
        let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
        parse(adapter, &mut tree, &mut adapter.scratch(), request(text));
        Ok(well_formed(&tree))
    });
    check_reuse(adapter);
    ryo_replay::report::contract_subject(module_path!(), adapter);
}

/// The file tree the adapter writes for one source.
pub(crate) fn tree_of<S>(adapter: &S, source: &[u8]) -> impl TreeRead + use<S>
where
    S: SyntaxReadServicePort<QuietKit>,
{
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    read(adapter, &mut tree, &mut adapter.scratch(), source);
    tree
}

/// Bind the selected parser to the same buffers as the production walk.
fn read<S>(adapter: &S, tree: &mut impl TreeRead, scratch: &mut S::Scratch, source: &[u8])
where
    S: SyntaxReadServicePort<QuietKit>,
{
    let request = WalkRequest {
        path: SourcePath::from("package.go"),
        file: FileId::from(0_u32),
        source: ByteSlice::from(source),
        fields: FieldRequest::Wanted,
    };
    parse(adapter, tree, scratch, request);
}
fn request(text: &str) -> WalkRequest<'_> {
    WalkRequest {
        path: SourcePath::from("package.go"),
        file: FileId::from(0_u32),
        source: ByteSlice::from(text.as_bytes()),
        fields: FieldRequest::Wanted,
    }
}
fn parse<S>(
    adapter: &S,
    tree: &mut impl TreeRead,
    scratch: &mut S::Scratch,
    request: WalkRequest<'_>,
) where
    S: SyntaxReadServicePort<QuietKit>,
{
    let writer = TreeRead::writer(tree, Count(syntax_types::kinds().count()));
    S::Reader::from((adapter, &mut *writer, scratch))
        .read(&request)
        .expect("recoverable Go errors produce diagnostics");
    let _built = TreeRead::finished(writer).as_ref();
}

/// Read a package, an unreadable file and another package with one worker.
pub(crate) const REUSE: &[&[u8]] = &[b"package p\n", b"\xff", b"package q\n"];

/// The recovered tree and its diagnostics must belong to the current file only.
fn check_reuse(adapter: &impl SyntaxReadServicePort<QuietKit>) {
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let mut scratch = adapter.scratch();
    let package = [
        (Kind::Node(Node::File), 0, 0, 10),
        (Kind::Node(Node::Ident), 0, 8, 9),
        (Kind::Token(Token::Package), 0, 0, 7),
        (Kind::Extra(Extra::Whitespace), 0, 7, 8),
        (Kind::Token(Token::Ident), 1, 8, 9),
        (Kind::Extra(Extra::Whitespace), 0, 9, 10),
    ];
    let malformed = [
        (Kind::Node(Node::File), 0, 0, 1),
        (Kind::Extra(Extra::Error), 0, 0, 1),
    ];
    let clean: &[(u32, u32)] = &[];
    let expected = [
        (package.as_slice(), clean),
        (malformed.as_slice(), &[(0, 1)]),
        (package.as_slice(), clean),
    ];
    assert_eq!(REUSE.len(), expected.len());
    for (source, (elements, diagnostics)) in REUSE.iter().zip(expected) {
        read(adapter, &mut tree, &mut scratch, source);
        assert_eq!(
            tree.diagnostics()
                .map(|error| (u32::from(error.start), u32::from(error.end)))
                .collect::<Vec<_>>(),
            diagnostics
        );
        assert_eq!(
            usize::from(FileSummary::from(tree.as_ref()).elements),
            elements.len()
        );
        for (index, &(kind, parent, start, end)) in elements.iter().enumerate() {
            let at = Position::from(u32::try_from(index).expect("small tree"));
            assert_eq!(kind_of(tree.kind_of(at)), kind);
            assert_eq!(u32::from(tree.parent_of(at)), parent);
            assert_eq!(u32::from(tree.span_of(at).start), start);
            assert_eq!(u32::from(tree.span_of(at).end), end);
        }
    }
}
