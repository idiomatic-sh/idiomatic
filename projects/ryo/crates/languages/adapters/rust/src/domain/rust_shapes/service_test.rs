//! Unit tests for the `shapes` domain service.

use super::interface::RustShapes as _;
use super::service::RustShapesService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::model::types::ReadIndexes;
use crate::outbound::syntax::fixtures::script::table_of;
use crate::outbound::syntax::fixtures::trees::tree_of;
use ryo_language::{ByteSlice, FileId, Tree};

/// Scenarios exercising `RustShapesService`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Prepares shape classes for a clean syntax tree.
    CleanTree,
}

/// Case table for `shapes`.
/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = &'static str;
/// Case failure type.
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("prepares_shape_index_for_clean_tree"),
    word: Word::Succeeds,
    input: || Scenario::CleanTree,
    expect: Expect::Value("prepared"),
}];

/// Runs one `shapes` test scenario.
fn subject(scenario: Scenario) -> &'static str {
    match scenario {
        Scenario::CleanTree => {
            let piece =
                tree_of("fn f() {}").unwrap_or_else(|| panic!("scripted tree missing for fn f()"));
            let (elements, mut symbols, text) = table_of(&piece);
            let tree = Tree {
                elements: &elements,
                source: ByteSlice::from(text.as_bytes()),
                file: FileId::from(0_u32),
            };
            let model = ReadIndexes::default();
            let reader = RustShapesService::new(crate::fixtures::contract::QuietKit);
            let prepared = reader.prepare(&tree, &model, &mut symbols).is_some();
            if prepared { "prepared" } else { "none" }
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
