//! Unit tests for the `shapes` domain service.
use super::interface::RustShapesServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::model::types::ReadIndexes;
use crate::domain::structural_keys::interface::StructuralKeysServicePort as _;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::decode::RewrittenText;
use crate::inbound::use_cases::walk::fixtures::CountingKit;
use crate::outbound::syntax::fixtures::{script, trees};
use ryo_language::FileId;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::Position;
use ryo_language::Symbol;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort;
use ryo_language::author::concepts::element_reads::types::Tree;
use ryo_language::author::concepts::shape_classes::interface::ShapeClassesServicePort as _;
use ryo_language::author::concepts::shapes::interface::ShapesServicePort;
use ryo_language::author::concepts::shapes::types::PreparedShapes;
use ryo_language::author::concepts::shapes::types::ShapeClass;
use ryo_language::author::concepts::shapes::types::ShapeExtent;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as _;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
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
            let (elements, mut symbols, text) = script::table_of(&piece);
            let tree = Tree {
                elements: &elements,
                source: ByteSlice::from(text.as_bytes()),
                file: FileId::from(0_u32),
            };
            let model = ReadIndexes::default();
            let reader = shapes(
                QuietKit,
                ryo_language::author::concepts::element_reads::factory::new(QuietKit),
                crate::lib_test::wiring::roles(
                    QuietKit,
                    ryo_language::author::concepts::keys::factory::new(QuietKit),
                )
                .decoded,
                intern,
                crate::lib_test::wiring::roles(
                    QuietKit,
                    ryo_language::author::concepts::keys::factory::new(QuietKit),
                )
                .shapes,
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
    check(&shapes(
        kit.clone(),
        ryo_language::author::concepts::element_reads::factory::new(QuietKit),
        crate::lib_test::wiring::roles(
            QuietKit,
            ryo_language::author::concepts::keys::factory::new(QuietKit),
        )
        .decoded,
        intern,
        crate::lib_test::wiring::roles(
            kit.clone(),
            ryo_language::author::concepts::keys::factory::new(kit.clone()),
        )
        .shapes,
    ));
    assert_eq!(kit.enters.load(Ordering::Relaxed), 1);
    assert_eq!(kit.leaves.load(Ordering::Relaxed), 1);
    assert_eq!(kit.elements.load(Ordering::Relaxed), 5);
    check(&shapes(
        QuietKit,
        ryo_language::author::concepts::element_reads::factory::new(QuietKit),
        crate::lib_test::wiring::roles(
            QuietKit,
            ryo_language::author::concepts::keys::factory::new(QuietKit),
        )
        .decoded,
        intern,
        crate::lib_test::wiring::roles(
            QuietKit,
            ryo_language::author::concepts::keys::factory::new(QuietKit),
        )
        .shapes,
    ));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

fn shape_keys_consult_the_selected_decoder() -> Value {
    let piece = trees::tree_of("fn f() {}").expect("function fixture");
    let (elements, mut symbols, text) = script::table_of(&piece);
    let tree = Tree {
        elements: &elements,
        source: ByteSlice::from(text.as_bytes()),
        file: FileId::from(0_u32),
    };
    let count = AtomicUsize::new(0);
    let swapped = shapes(
        QuietKit,
        ryo_language::author::concepts::element_reads::factory::new(QuietKit),
        RewrittenText {
            count: &count,
            decoder: crate::lib_test::wiring::roles(
                QuietKit,
                ryo_language::author::concepts::keys::factory::new(QuietKit),
            )
            .decoded,
        },
        intern,
        crate::lib_test::wiring::roles(
            QuietKit,
            ryo_language::author::concepts::keys::factory::new(QuietKit),
        )
        .shapes,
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
            crate::lib_test::wiring::roles(
                QuietKit,
                ryo_language::author::concepts::keys::factory::new(QuietKit),
            )
            .shapes
            .shape_class_at(classes, Position::from(at))
                == class
        })
    }
}

fn check(service: &impl RustShapesServicePort) {
    let piece = crate::scripted_tree!(SourceFile { Name { Ident("x") }, Name { Ident("x") } });
    let (elements, mut symbols, text) = script::table_of(&piece);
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

fn intern(symbols: &mut Symbols, source: ByteSlice<'_>, text: NameText<'_>) -> Symbol {
    crate::lib_test::wiring::table(QuietKit).intern_derived(symbols, source, text)
}

fn shapes(
    kit: impl Instruments,
    reads: impl ElementReadsServicePort + Clone + Send + Sync,
    decoded: impl DecodedServicePort + Send + Sync,
    spell: impl Fn(&mut Symbols, ByteSlice<'_>, NameText<'_>) -> Symbol + Send + Sync,
    index: impl ShapesServicePort + Clone + Send + Sync,
) -> impl RustShapesServicePort {
    let rules = crate::domain::structural_keys::factory::new(
        kit.clone(),
        reads.clone(),
        decoded,
        spell,
        index.clone(),
    );
    let keys = crate::lib_test::wiring::roles(
        kit.clone(),
        ryo_language::author::concepts::keys::factory::new(kit.clone()),
    )
    .index;
    super::factory::new(kit.clone(), index, move |tree, indexes, symbols| {
        let mut session = ryo_language::author::concepts::shape_classes::factory::new(
            kit.clone(),
            keys.clone(),
            reads.clone(),
            |at, key| rules.build(tree, symbols, at, key),
        );
        session.prepare_shapes(&indexes.shapes, tree.elements, ShapeExtent::OwnTree)
    })
}
