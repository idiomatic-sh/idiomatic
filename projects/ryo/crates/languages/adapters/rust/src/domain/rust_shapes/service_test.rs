//! Unit tests for the `shapes` domain service.

use super::interface::RustShapesServicePort;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::model::types::ReadIndexes;
use crate::fixtures::contract::QuietKit;
use crate::inbound::use_cases::walk::fixtures::CountingKit;
use crate::outbound::syntax::fixtures::script::table_of;
use crate::outbound::syntax::fixtures::trees::tree_of;
use ryo_language::{ByteSlice, FileId, Tree};
use ryo_language::{
    Position, PreparedShapes, ProjectInputsServicePort as _, ShapeClass, Shapes as _,
};
use std::sync::atomic::Ordering;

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
            let reader = super::factory::new(
                QuietKit,
                ryo_language::ElementReadsService,
                ryo_language::DecodedService,
                intern,
                ryo_language::factory::new(QuietKit).shapes(),
            );
            let prepared = matches!(
                reader.prepare(&tree, &model, &mut symbols),
                PreparedShapes::Ready(_)
            );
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
    check(&super::factory::new(
        QuietKit,
        ryo_language::ElementReadsService,
        ryo_language::DecodedService,
        intern,
        ryo_language::factory::new(kit.clone()).shapes(),
    ));
    assert_eq!(kit.enters.load(Ordering::Relaxed), 1);
    assert_eq!(kit.leaves.load(Ordering::Relaxed), 1);
    assert_eq!(kit.elements.load(Ordering::Relaxed), 5);
    check(&super::factory::new(
        QuietKit,
        ryo_language::ElementReadsService,
        ryo_language::DecodedService,
        intern,
        ryo_language::factory::new(QuietKit).shapes(),
    ));
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

fn shape_keys_consult_the_selected_decoder() -> Value {
    use crate::fixtures::decode::RewrittenText;
    use std::sync::atomic::AtomicUsize;
    let piece = tree_of("fn f() {}").expect("function fixture");
    let (elements, mut symbols, text) = table_of(&piece);
    let tree = Tree {
        elements: &elements,
        source: ByteSlice::from(text.as_bytes()),
        file: FileId::from(0_u32),
    };
    let count = AtomicUsize::new(0);
    let swapped = super::factory::new(
        QuietKit,
        ryo_language::ElementReadsService,
        RewrittenText(&count),
        intern,
        ryo_language::factory::new(QuietKit).shapes(),
    );
    assert!(matches!(
        swapped.prepare(&tree, &ReadIndexes::default(), &mut symbols),
        PreparedShapes::Ready(_)
    ));
    assert!(count.load(Ordering::Relaxed) > 0);
    "selected"
}

/// Compare the borrowed index by its observable classes in preorder.
#[derive(Debug)]
struct Representatives([ShapeClass; 5]);

impl PartialEq<Representatives> for PreparedShapes<'_> {
    fn eq(&self, other: &Representatives) -> bool {
        let Self::Ready(classes) = self else {
            return false;
        };
        (0_u32..5).zip(other.0).all(|(at, class)| {
            ryo_language::ShapesService.shape_class_at(classes, Position::from(at)) == class
        })
    }
}

fn check(service: &impl RustShapesServicePort) {
    let piece = crate::scripted_tree!(SourceFile { Name { Ident("x") }, Name { Ident("x") } });
    let (elements, mut symbols, text) = table_of(&piece);
    let tree = Tree {
        elements: &elements,
        source: ByteSlice::from(text.as_bytes()),
        file: FileId::from(0_u32),
    };
    let indexes = ReadIndexes::default();
    let twin = ShapeClass::Class(Position::from(3_u32));
    let expected = Representatives([
        ShapeClass::Class(Position::from(0_u32)),
        twin,
        ShapeClass::Unclassed,
        twin,
        ShapeClass::Unclassed,
    ]);
    assert_eq!(service.prepare(&tree, &indexes, &mut symbols), expected);
    let PreparedShapes::Ready(classes) = service.prepare(&tree, &indexes, &mut symbols) else {
        panic!("cached index must stay readable")
    };
    assert_eq!(service.class_at(&classes, Position::from(1_u32)), twin);
}

fn intern(
    symbols: &mut ryo_language::Symbols,
    source: ByteSlice<'_>,
    text: ryo_language::NameText<'_>,
) -> ryo_language::Symbol {
    use ryo_language::SymbolTable as _;
    ryo_language::SymbolTableService.intern_derived(symbols, source, text)
}
