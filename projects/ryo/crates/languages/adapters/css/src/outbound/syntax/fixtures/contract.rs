//! What every `syntax` adapter must pass.

use super::super::interface::SyntaxOutboundPort;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::file_view::types::CssScratch;
use crate::domain::syntax::service::kind_of;
use crate::domain::syntax::types::Kind;
use crate::outbound::syntax::types::SyntaxSource;
use ryo_language::{Count, FileTree, Position, SourcePath, TreeRead as _, finished, writer};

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
fn well_formed(table: &FileTree<crate::fixtures::contract::QuietKit>) -> bool {
    let count = u32::try_from(usize::from(table.element_count())).unwrap_or(u32::MAX);
    (0_u32..count).map(Position::from).all(|at| {
        let parent = table.parent_of(at);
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
pub(crate) fn check(adapter: &impl SyntaxOutboundPort<crate::fixtures::contract::QuietKit>) {
    run(CASES, Word::Succeeds, |text| {
        Ok(with_table(
            crate::fixtures::contract::QuietKit,
            adapter,
            text,
            well_formed,
        ))
    });
    ryo_replay::report::contract_subject(module_path!(), adapter);
}

/// What `look` says of the file tree the adapter walks `text` into.
fn with_table<T, I>(
    kit: I,
    adapter: &impl SyntaxOutboundPort<I>,
    text: &str,
    look: impl FnOnce(&FileTree<I>) -> T,
) -> T
where
    I: ryo_language::Instruments,
{
    let mut table = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(kit));
    let mut scratch = CssScratch::default();
    let mut builder = writer(&mut table, Count::from(64_usize));
    adapter.read(
        SyntaxSource(text.as_bytes()),
        SourcePath::from("a.css"),
        &mut scratch,
        &mut builder,
    );
    look(finished(&mut builder))
}

/// Every element of the tree the adapter walks `source` into, in preorder: its kind and the text it spans.
#[must_use = "discarding the collected elements drops test assertions"]
pub(crate) fn elements_of<I>(
    kit: I,
    adapter: &impl SyntaxOutboundPort<I>,
    source: &str,
) -> Vec<(Kind, String)>
where
    I: ryo_language::Instruments,
{
    with_table(kit, adapter, source, |table| {
        let mut found = Vec::new();
        let mut pending = vec![Position::from(0_u32)];
        while let Some(at) = pending.pop() {
            let span = table.span_of(at);
            let start = usize::try_from(u32::from(span.start)).unwrap_or(0);
            let end = usize::try_from(u32::from(span.end)).unwrap_or(0);
            found.push((
                kind_of(table.kind_of(at)),
                source.get(start..end).unwrap_or_default().to_owned(),
            ));
            pending.extend(table.children_of(at).iter().rev().copied());
        }
        found
    })
}
