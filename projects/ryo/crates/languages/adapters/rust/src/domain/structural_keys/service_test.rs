//! Read one syntax node with a token child and verify both representative classes.
use super::interface::StructuralKeysServicePort;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use crate::lib_test::wiring;
use crate::outbound::syntax::fixtures::script;
use ryo_language::FileId;
use ryo_language::Position;
use ryo_language::author::concepts::element_reads::types::Tree;
use ryo_language::author::concepts::shape_classes::interface::ShapeClassesServicePort as _;
use ryo_language::author::concepts::shapes::interface::ShapesServicePort as _;
use ryo_language::author::concepts::shapes::types::{
    PreparedShapes, ShapeClass, ShapeExtent, ShapeIndex,
};
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as _;
use ryo_language::author::types::ByteSlice;
use ryo_replay::PointProbe;
type Input = ();
type Value = &'static str;
type Failure = ();
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("structural_keys_on_scripted_tree"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value("classed parent"),
}];
fn check(service: &impl StructuralKeysServicePort) -> Value {
    let piece = crate::scripted_tree!(Name{Ident("x")});

    let (elements, mut symbols, text) = script::table_of(&piece);
    let tree = Tree {
        elements: &elements,
        source: ByteSlice::from(text.as_bytes()),
        file: FileId::from(0_u32),
    };

    let roles = wiring::roles(
        QuietKit,
        ryo_language::author::concepts::keys::factory::new(QuietKit),
    );
    let index = ShapeIndex::default();
    let mut session = ryo_language::author::concepts::shape_classes::factory::new(
        QuietKit,
        roles.index,
        roles.elements,
        |at, key| service.build(&tree, &mut symbols, at, key),
    );
    let PreparedShapes::Ready(classes) =
        session.prepare_shapes(&index, tree.elements, ShapeExtent::OwnTree)
    else {
        return "incomplete";
    };
    assert_eq!(
        roles.shapes.shape_class_at(&classes, Position::from(1_u32)),
        ShapeClass::Unclassed
    );
    let root = Position::from(0_u32);
    if roles.shapes.shape_class_at(&classes, root) == ShapeClass::Class(root) {
        "classed parent"
    } else {
        "no class"
    }
}
fn subject((): Input) -> Value {
    let kit = QuietKit;
    let service = {
        let roles = wiring::roles(kit, ryo_language::author::concepts::keys::factory::new(kit));
        let table = roles.symbols;
        super::factory::new(
            kit,
            roles.elements,
            roles.decoded,
            move |symbols, source, text| table.intern_derived(symbols, source, text),
            roles.shapes,
        )
    };
    check(&service)
}
#[test]
fn succeeds() {
    let name = "ryo_rust::domain::structural_keys::service::StructuralKeysService.build";
    let probe = PointProbe::new(name);
    let kit = probe.worker().at_point(name);
    let service = {
        let roles = wiring::roles(
            kit.clone(),
            ryo_language::author::concepts::keys::factory::new(kit.clone()),
        );
        let table = roles.symbols;
        super::factory::new(
            kit,
            roles.elements,
            roles.decoded,
            move |symbols, source, text| table.intern_derived(symbols, source, text),
            roles.shapes,
        )
    };
    let answer = probe
        .verify_once(|| check(&service))
        .expect("one selected production operation");
    assert_eq!(answer, "classed parent");
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
