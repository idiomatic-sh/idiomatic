//! What every `syntax` adapter must pass.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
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
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::FieldRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as _;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;

/// What a row of the contract is given: html text.
type Input = &'static str;
/// Root kind and byte bounds, plus the character token of each nonempty sample.
type Value = (Kind, u32, u32, Option<(Kind, u32, u32)>);
/// Error type returned by `BoundSyntaxServicePort::read`.
type Failure = WalkError;

/// The contract's rows: a name, one case word, an input and the expected value or error variant. Every implementation runs them.
pub(crate) const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_line_gives_a_well_formed_tree"),
        word: Word::Succeeds,
        input: || "a\n",
        expect: Expect::Value((
            Kind::Node(Node::SourceFile),
            0,
            2,
            Some((Kind::Token(Token::Characters), 0, 2)),
        )),
    },
    Case {
        name: CaseName("an_empty_file_gives_a_well_formed_tree"),
        word: Word::Succeeds,
        input: || "",
        expect: Expect::Value((Kind::Node(Node::SourceFile), 0, 0, None)),
    },
    Case {
        name: CaseName("non_ascii_text_uses_byte_offsets"),
        word: Word::Succeeds,
        input: || "café",
        expect: Expect::Value((
            Kind::Node(Node::SourceFile),
            0,
            5,
            Some((Kind::Token(Token::Characters), 0, 5)),
        )),
    },
];

/// Whether `tree` is a well-formed tree: the first element is its own parent, and every other element has a valid parent.
fn well_formed(tree: &FileColumns) -> bool {
    let count = u32::try_from(usize::from(FileSummary::from(tree).elements)).unwrap_or(u32::MAX);
    count > 0
        && (0_u32..count).map(Position::from).all(|at| {
            let parent = Element::from((tree, at)).parent;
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
pub(crate) fn check(adapter: &impl SyntaxReadServicePort<QuietKit, Scratch = ()>) {
    cases::run(CASES, Word::Succeeds, |text| {
        with_tree(adapter, QuietKit, text, |tree| {
            assert!(well_formed(tree));
            let root = Position::from(0_u32);
            let element = |at| {
                let span = Element::from((tree, at)).span;
                (
                    syntax_types::kind_of(Element::from((tree, at)).kind),
                    u32::from(span.start),
                    u32::from(span.end),
                )
            };
            let (root_kind, start, end) = element(root);
            let mut tokens = Element::from((tree, root))
                .children
                .iter()
                .copied()
                .map(element)
                .filter(|(kind, _, _)| !matches!(kind, Kind::Node(_)));
            let token = tokens.next();
            assert_eq!(tokens.next(), None);
            (root_kind, start, end, token)
        })
    });
    let mut storage = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    for (source, end) in [("café", 5_u32), ("", 0), ("a", 1)] {
        let builder = TreeRead::writer(&mut storage, Count::from(64_usize));
        read(adapter, builder, &request("page.html", source.as_bytes())).expect("fixture parses");
        let tree = TreeRead::finished(builder).as_ref();
        assert!(well_formed(tree));
        assert_eq!(
            u32::from(Element::from((tree, Position::from(0_u32))).span.end),
            end
        );
    }
    ryo_replay::report::contract_subject(module_path!(), adapter);
}

/// Use the same request data as the worker.
pub(crate) fn request<'a>(path: &'a str, source: &'a [u8]) -> WalkRequest<'a> {
    WalkRequest {
        path: SourcePath::from(path),
        file: FileId::from(0_u32),
        source: ByteSlice::from(source),
        fields: FieldRequest::Wanted,
    }
}

/// Bind the parser to this visit before reading the request.
pub(crate) fn read<I, S>(
    adapter: &S,
    writer: &mut impl TreeRead,
    request: &WalkRequest<'_>,
) -> Result<(), WalkError>
where
    I: Instruments,
    S: SyntaxReadServicePort<I, Scratch = ()>,
{
    S::Reader::from((adapter, writer, &mut ())).read(request)
}

/// Walks `text` with `adapter` into a fresh `FileColumns` and passes the finished tree to `look`.
fn with_tree<T, I>(
    adapter: &impl SyntaxReadServicePort<I, Scratch = ()>,
    kit: I,
    text: &str,
    look: impl FnOnce(&FileColumns) -> T,
) -> Result<T, WalkError>
where
    I: Instruments,
{
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(kit));
    let builder = TreeRead::writer(&mut tree, Count::from(64_usize));
    read(adapter, builder, &request("a.html", text.as_bytes()))?;
    Ok(look(TreeRead::finished(builder).as_ref()))
}

/// Every element of the tree the adapter walks `source` into, in preorder: its kind and spanned source text.
///
/// # Errors
///
/// Propagates any `WalkError` returned by `adapter`.
pub(crate) fn elements_of<I>(
    adapter: &impl SyntaxReadServicePort<I, Scratch = ()>,
    kit: I,
    source: &str,
) -> Result<Vec<(Kind, String)>, WalkError>
where
    I: Instruments,
{
    with_tree(adapter, kit, source, |tree| {
        let mut found = Vec::new();
        let mut pending = vec![Position::from(0_u32)];
        while let Some(at) = pending.pop() {
            let span = Element::from((tree, at)).span;
            let start = usize::try_from(u32::from(span.start)).unwrap_or(0_usize);
            let end = usize::try_from(u32::from(span.end)).unwrap_or(0_usize);
            found.push((
                syntax_types::kind_of(Element::from((tree, at)).kind),
                source.get(start..end).unwrap_or_default().to_owned(),
            ));
            pending.extend(Element::from((tree, at)).children.iter().rev().copied());
        }
        found
    })
}
