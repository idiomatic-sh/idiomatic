//! What every `syntax` adapter must pass, restated over `FileTree` and `FileTreeWriter`.

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::ParserScratch;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_of;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::walk::interface::{SyntaxOutboundPort, SyntaxReadServicePort as _};
use ryo_language::{Count, FileTree, Position, TreeRead as _};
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
pub(crate) fn request(source: &[u8]) -> ryo_language::WalkRequest<'_> {
    ryo_language::WalkRequest {
        path: ryo_language::SourcePath::from("a.toml"),
        file: ryo_language::FileId::from(0_u32),
        source: ryo_language::ByteSlice::from(source),
        fields: ryo_language::FieldRequest::Wanted,
    }
}

/// Bind this visit's writer and parser buffers before reading the input.
pub(crate) fn read<I, S>(
    parser: &S,
    writer: &mut ryo_language::FileTreeWriter<'_, I>,
    request: &ryo_language::WalkRequest<'_>,
    scratch: &mut ParserScratch,
) where
    I: ryo_language::Instruments,
    S: SyntaxOutboundPort<I, Scratch = ParserScratch>,
{
    S::Reader::from((parser, writer, scratch))
        .read(request)
        .expect("recoverable TOML errors produce diagnostics");
}

/// Parses `text` through `adapter` into a finished `FileTree`.
///
/// # Panics
///
/// Panics if `the syntax reader` returns `Err`.
#[must_use = "returns the finished FileTree produced by the syntax adapter"]
pub(crate) fn tree_of(
    adapter: &impl SyntaxOutboundPort<crate::fixtures::contract::QuietKit, Scratch = ParserScratch>,
    text: &[u8],
) -> FileTree<crate::fixtures::contract::QuietKit> {
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let kind_count = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT);
    let mut writer = ryo_language::writer(&mut tree, kind_count);
    read(
        adapter,
        &mut writer,
        &request(text),
        &mut ParserScratch::default(),
    );
    let _finished = ryo_language::finished(&mut writer);
    tree
}

/// Whether `tree` is a pre-order tree: non-empty, root is its own parent, and every other element has an earlier parent.
fn well_formed(tree: &FileTree<crate::fixtures::contract::QuietKit>) -> bool {
    let count = usize::from(tree.element_count());
    if count == 0 {
        return false;
    }
    let limit = u32::try_from(count).unwrap_or(u32::MAX);
    (0_u32..limit).all(|raw| {
        let pos = Position::from(raw);
        let parent = tree.parent_of(pos);
        let span = tree.span_of(pos);
        if raw == 0 {
            parent == pos
        } else {
            let parent_span = tree.span_of(parent);
            parent < pos && parent_span.start <= span.start && span.end <= parent_span.end
        }
    })
}

/// Runs the contract's rows against one implementation: the fake, or an adapter.
///
/// # Panics
///
/// When the implementation breaks the contract.
pub(crate) fn check(
    adapter: &impl SyntaxOutboundPort<crate::fixtures::contract::QuietKit, Scratch = ParserScratch>,
) {
    run(CASES, Word::Succeeds, |text| {
        Ok(well_formed(&tree_of(adapter, text.as_bytes())))
    });
    check_reuse(adapter);
    let tree = tree_of(adapter, b"bad");
    assert_eq!(
        ryo_language::TreeText::acceptance_of(&tree),
        ryo_language::SyntaxAcceptance::Rejected
    );
    assert!(usize::from(ryo_language::TreeText::syntax_error_count(&tree)) > 0);
    ryo_replay::report::contract_subject(module_path!(), adapter);
}

/// Every element of the tree the adapter reads `source` into, in preorder: its kind and the text it spans.
#[must_use = "returns preorder (kind, slice) pairs for the syntax adapter's tree"]
pub(crate) fn elements_of(
    adapter: &impl SyntaxOutboundPort<crate::fixtures::contract::QuietKit, Scratch = ParserScratch>,
    source: &str,
) -> Vec<(Kind, String)> {
    let tree = tree_of(adapter, source.as_bytes());
    let mut out = Vec::new();
    if usize::from(tree.element_count()) == 0 {
        return out;
    }
    let mut stack = vec![Position::from(0_u32)];
    while let Some(pos) = stack.pop() {
        let span = tree.span_of(pos);
        let start = usize::try_from(u32::from(span.start)).unwrap_or(0);
        let end = usize::try_from(u32::from(span.end)).unwrap_or(0);
        out.push((
            kind_of(tree.kind_of(pos)),
            source.get(start..end).unwrap_or_default().to_owned(),
        ));
        for &child in tree.children_of(pos).iter().rev() {
            stack.push(child);
        }
    }
    out
}

/// A malformed file between two assignments must not inherit decoded values or diagnostics.
fn check_reuse(
    adapter: &impl SyntaxOutboundPort<crate::fixtures::contract::QuietKit, Scratch = ParserScratch>,
) {
    use crate::fixtures::contract::QuietKit;
    use ryo_language::{SyntaxAcceptance, TreeText as _};
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
    let mut scratch = ParserScratch::default();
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
        let mut writer = ryo_language::writer(
            &mut tree,
            Count::from(Node::COUNT + Token::COUNT + Extra::COUNT),
        );
        read(adapter, &mut writer, &request(source), &mut scratch);
        let table = ryo_language::finished(&mut writer);
        assert_eq!(table.acceptance_of(), acceptance);
        assert_eq!(usize::from(table.syntax_error_count()), errors);
        assert_eq!(usize::from(table.element_count()), expected.len());
        for (index, &(kind, parent, start, end)) in expected.iter().enumerate() {
            let at = Position::from(u32::try_from(index).expect("small tree"));
            assert_eq!(kind_of(table.kind_of(at)), kind);
            assert_eq!(u32::from(table.parent_of(at)), parent);
            assert_eq!(u32::from(table.span_of(at).start), start);
            assert_eq!(u32::from(table.span_of(at).end), end);
        }
        assert_eq!(scratch.decodings.text.0, decoded);
        assert_eq!(
            scratch.decodings.places.len(),
            usize::from(!decoded.is_empty())
        );
    }
}
