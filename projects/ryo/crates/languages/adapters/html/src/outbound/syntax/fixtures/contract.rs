//! What every `syntax` adapter must pass.

use super::super::interface::SyntaxOutboundPort;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::syntax::service::kind_of;
use crate::domain::syntax::types::Kind;
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::{Count, FileTree, Position, SourcePath, TreeRead as _, WalkError};

/// What a row of the contract is given: html text.
type Input = &'static str;
/// Whether the table is a tree: one root, and every element's subtree inside its parent's.
type Value = bool;
/// Error type returned by `SyntaxOutboundPort::walk`.
type Failure = WalkError;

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

/// Whether `tree` is a well-formed tree: the first element is its own parent, and every other element has a valid parent.
fn well_formed(tree: &FileTree<crate::fixtures::contract::QuietKit>) -> bool {
    let count = u32::try_from(usize::from(tree.element_count())).unwrap_or(u32::MAX);
    (0_u32..count).map(Position::from).all(|at| {
        let parent = tree.parent_of(at);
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
pub(crate) fn check(adapter: &impl SyntaxOutboundPort) {
    run(CASES, Word::Succeeds, |text| {
        with_tree(adapter, text, well_formed)
    });
    ryo_replay::report::contract_subject(module_path!(), adapter);
}

/// Walks `text` with `adapter` into a fresh `FileTree` and passes the finished tree to `look`.
pub(crate) fn with_tree<T>(
    adapter: &impl SyntaxOutboundPort,
    text: &str,
    look: impl FnOnce(&FileTree<crate::fixtures::contract::QuietKit>) -> T,
) -> Result<T, WalkError> {
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let mut builder = ryo_language::writer(&mut tree, Count::from(64_usize));
    adapter.read(
        SyntaxSource(text.as_bytes()),
        SourcePath::from("a.html"),
        &mut builder,
    )?;
    Ok(look(ryo_language::finished(&mut builder)))
}

/// Every element of the tree the adapter walks `source` into, in preorder: its kind and spanned source text.
///
/// # Errors
///
/// Propagates any `WalkError` returned by `adapter`.
pub(crate) fn elements_of(
    adapter: &impl SyntaxOutboundPort,
    source: &str,
) -> Result<Vec<(Kind, String)>, WalkError> {
    with_tree(adapter, source, |tree| {
        let mut found = Vec::new();
        let mut pending = vec![Position::from(0_u32)];
        while let Some(at) = pending.pop() {
            let span = tree.span_of(at);
            let start = usize::try_from(u32::from(span.start)).unwrap_or(0_usize);
            let end = usize::try_from(u32::from(span.end)).unwrap_or(0_usize);
            found.push((
                kind_of(tree.kind_of(at)),
                source.get(start..end).unwrap_or_default().to_owned(),
            ));
            pending.extend(tree.children_of(at).iter().rev().copied());
        }
        found
    })
}
