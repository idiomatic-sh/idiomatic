//! Unit tests for the `shapes` domain service.

use super::interface::RustShapes as _;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::model::types::ReadIndexes;
use crate::outbound::syntax::fixtures::script::table_of;
use crate::outbound::syntax::fixtures::trees::tree_of;
use ryo_language::{ByteSlice, FileId, Tree};

/// Scenarios exercising `RustShapesService`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Substitute the token decoder used by the syntax reader.
    Injected,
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

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("shape_keys_consult_the_selected_decoder"),
        word: Word::Succeeds,
        input: || Scenario::Injected,
        expect: Expect::Value("selected"),
    },
    Case {
        name: CaseName("prepares_shape_index_for_clean_tree"),
        word: Word::Succeeds,
        input: || Scenario::CleanTree,
        expect: Expect::Value("prepared"),
    },
];

/// Runs one `shapes` test scenario.
fn subject(scenario: Scenario) -> &'static str {
    match scenario {
        Scenario::Injected => shape_keys_consult_the_selected_decoder(),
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
            let reader = crate::rust_shapes(
                ryo_language::ElementReadsService,
                crate::fixtures::contract::QuietKit,
            );
            let prepared = reader.prepare(&tree, &model, &mut symbols).is_some();
            if prepared { "prepared" } else { "none" }
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

fn shape_keys_consult_the_selected_decoder() -> Value {
    use crate::fixtures::{contract::QuietKit, decode::RewrittenText};
    use std::sync::atomic::{AtomicUsize, Ordering};
    let piece = tree_of("fn f() {}").expect("function fixture");
    let (elements, mut symbols, text) = table_of(&piece);
    let tree = Tree {
        elements: &elements,
        source: ByteSlice::from(text.as_bytes()),
        file: FileId::from(0_u32),
    };
    let count = AtomicUsize::new(0);
    let grammar = crate::fixtures::kinds::GrammarProbe::default();
    let swapped = super::service::RustShapesService::new(
        ryo_language::ElementReadsService,
        RewrittenText(&count),
        ryo_language::SymbolTableService,
        crate::composition::shape_worker(QuietKit),
        grammar.clone(),
        QuietKit,
    );
    assert!(
        swapped
            .prepare(&tree, &ReadIndexes::default(), &mut symbols)
            .is_some()
    );
    assert!(grammar.decoded.load(Ordering::Relaxed) > 0);
    assert!(count.load(Ordering::Relaxed) > 0);
    "selected"
}
