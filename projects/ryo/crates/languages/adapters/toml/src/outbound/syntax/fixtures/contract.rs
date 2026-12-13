//! What every `syntax` adapter must pass, restated over `FileTree` and `FileTreeWriter`.

use super::super::interface::SyntaxOutboundPort;
use super::super::types::SyntaxSource;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{Decodings, ParserScratch};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kind_of;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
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

/// Parses `text` through `adapter` into a finished `FileTree`.
///
/// # Panics
///
/// Panics if `adapter.walk` returns `Err`.
#[must_use = "returns the finished FileTree produced by the syntax adapter"]
pub(crate) fn tree_of(
    adapter: &impl SyntaxOutboundPort<crate::fixtures::contract::QuietKit>,
    text: &[u8],
) -> FileTree<crate::fixtures::contract::QuietKit> {
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let kind_count = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT);
    let mut writer = ryo_language::writer(&mut tree, kind_count);
    let mut decodings = Decodings::default();
    let mut scratch = ParserScratch::default();
    let walked = adapter.read(
        SyntaxSource(text),
        &mut decodings,
        &mut scratch,
        &mut writer,
    );
    assert_eq!(walked, Ok(()), "syntax adapter walk must succeed");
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
pub(crate) fn check(adapter: &impl SyntaxOutboundPort<crate::fixtures::contract::QuietKit>) {
    run(CASES, Word::Succeeds, |text| {
        Ok(well_formed(&tree_of(adapter, text.as_bytes())))
    });
    ryo_replay::report::contract_subject(module_path!(), adapter);
}

/// Every element of the tree the adapter reads `source` into, in preorder: its kind and the text it spans.
#[must_use = "returns preorder (kind, slice) pairs for the syntax adapter's tree"]
pub(crate) fn elements_of(
    adapter: &impl SyntaxOutboundPort<crate::fixtures::contract::QuietKit>,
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
