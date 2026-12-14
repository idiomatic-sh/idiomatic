//! What every `syntax` adapter must pass.

use super::super::interface::SyntaxOutboundPort;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::syntax::service::kinds;
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::{ElementForm, FileTree, Position, TreeRead as _, count_from_le_bytes, finished};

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
fn well_formed(tree: &FileTree<crate::fixtures::contract::QuietKit>) -> bool {
    let element_count = u32::try_from(usize::from(tree.element_count())).unwrap_or(0);
    let node_count = u32::try_from(usize::from(tree.node_count())).unwrap_or(0);
    if element_count == 0 {
        return false;
    }
    (0..element_count).all(|idx| {
        let position = Position::from(idx);
        let parent = tree.parent_of(position);
        let end = u32::from(tree.subtree_end_of(position));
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
                    && end <= u32::from(tree.subtree_end_of(parent))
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
pub(crate) fn check(adapter: &impl SyntaxOutboundPort) {
    run(CASES, Word::Succeeds, |text| {
        Ok(well_formed(&tree_of(adapter, text)))
    });
    ryo_replay::report::contract_subject(module_path!(), adapter);
}

/// The file tree the adapter reads `text` into.
fn tree_of(
    adapter: &impl SyntaxOutboundPort,
    text: &str,
) -> FileTree<crate::fixtures::contract::QuietKit> {
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let mut scratch = Default::default();
    let mut writer = ryo_language::writer(
        &mut tree,
        count_from_le_bytes(kinds().count().to_le_bytes()),
    );
    adapter.read(SyntaxSource(text.as_bytes()), &mut scratch, &mut writer);
    let _built = finished(&mut writer);
    tree
}
