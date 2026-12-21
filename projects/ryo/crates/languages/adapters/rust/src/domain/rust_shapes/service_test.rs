//! Unit tests for the `shapes` domain service.
use super::interface::RustShapesServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::file_view::types::RustTree;
use crate::domain::model::types::{ReadIndexes, RustShapeClass};
use crate::domain::rust_columns::interface::RustColumnsServicePort;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts;
use crate::fixtures::decode::{Change, Selected};
use crate::inbound::use_cases::walk::fixtures::CountingKit;
use crate::outbound::syntax::fixtures::{script, trees};
use ryo_language::FileId;
use ryo_language::Instruments;
use ryo_language::Position;
use ryo_language::author::concepts::keys::types::KeyBatch;
use ryo_language::author::types::ByteSlice;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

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
            let piece = trees::tree_of("fn f() {}")
                .unwrap_or_else(|| panic!("scripted tree missing for fn f()"));
            let (elements, _symbols, text) = script::table_of(&piece);
            let tree = RustTree {
                elements: elements.as_ref(),
                source: ByteSlice::from(text.as_bytes()),
                file: FileId::from(0_u32),
            };
            let reader = shapes(QuietKit, contracts::columns(QuietKit));
            let prepared = reader.prepare(&tree, &mut ReadIndexes::default()) == KeyBatch::Complete;
            if prepared { "prepared" } else { "none" }
        }
    }
}

#[test]
fn succeeds() {
    let kit = CountingKit {
        point: Some("language.shapes.index".into()),
        ..CountingKit::default()
    };
    check(&shapes(kit.clone(), contracts::columns(QuietKit)));
    assert_eq!(kit.enters.load(Ordering::Relaxed), 1);
    assert_eq!(kit.leaves.load(Ordering::Relaxed), 1);
    assert_eq!(kit.elements.load(Ordering::Relaxed), 5);
    check(&shapes(QuietKit, contracts::columns(QuietKit)));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

fn shape_keys_consult_the_selected_decoder() -> Value {
    let piece = crate::scripted_tree!(Literal{String("\"hello\"")});
    let (elements, _symbols, text) = script::table_of(&piece);
    let tree = RustTree {
        elements: elements.as_ref(),
        source: ByteSlice::from(text.as_bytes()),
        file: FileId::from(0_u32),
    };
    let count = Arc::new(AtomicUsize::new(0));
    let swapped = shapes(
        QuietKit,
        Selected(
            contracts::columns(QuietKit),
            Change::Text(Arc::clone(&count)),
        ),
    );
    assert_eq!(
        swapped.prepare(&tree, &mut ReadIndexes::default()),
        KeyBatch::Complete
    );
    assert!(count.load(Ordering::Relaxed) > 0);
    "selected"
}

fn check(service: &impl RustShapesServicePort) {
    let piece = crate::scripted_tree!(SourceFile { Name { Ident("x") }, Name { Ident("x") } });
    let (elements, _symbols, text) = script::table_of(&piece);
    let tree = RustTree {
        elements: elements.as_ref(),
        source: ByteSlice::from(text.as_bytes()),
        file: FileId::from(0_u32),
    };
    let mut indexes = ReadIndexes::default();
    let twin = RustShapeClass::Representative(Position::from(2_u32));
    for _ in 0_u32..2 {
        assert_eq!(service.prepare(&tree, &mut indexes), KeyBatch::Complete);
        let actual = [0_u32, 1, 2, 3, 4].map(|at| service.class_at(&indexes, Position::from(at)));
        assert_eq!(
            actual,
            [
                RustShapeClass::Representative(Position::from(0_u32)),
                twin,
                twin,
                RustShapeClass::Unclassified,
                RustShapeClass::Unclassified,
            ]
        );
    }
}

fn shapes(
    kit: impl Instruments,
    reads: impl RustColumnsServicePort + Send + Sync,
) -> impl RustShapesServicePort {
    let keys = ryo_language::author::concepts::keys::factory::new(kit.clone());
    let rules = crate::domain::structural_keys::factory::new(
        kit.clone(),
        reads,
        crate::lib_test::wiring::table(kit.clone()),
        keys.clone(),
    );
    super::factory::new(kit, keys, rules)
}
