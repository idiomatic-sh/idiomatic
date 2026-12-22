//! Read one syntax node with a token child and verify both representative classes.
use super::interface::StructuralKeysServicePort;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::file_view::types::RustTree;
use crate::domain::model::types::ReadIndexes;
use crate::fixtures::contract::QuietKit;
use crate::lib_test::wiring;
use crate::outbound::syntax::fixtures::script;
use ryo_language::FileId;
use ryo_language::Position;
use ryo_language::author::concepts::keys::{interface::KeysServicePort as _, types::InternedKey};
use ryo_language::author::concepts::shapes::types::ShapeStep;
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

    let (elements, _symbols, text) = script::table_of(&piece);
    let tree = RustTree {
        elements: elements.as_ref(),
        source: ByteSlice::from(text.as_bytes()),
        file: FileId::from(0_u32),
    };

    let mut model = ReadIndexes::default();
    let root = Position::from(0_u32);
    let keys = ryo_language::author::concepts::keys::factory::new(QuietKit);
    assert!(matches!(
        service.build(
            &tree,
            &mut model.shape_words,
            root,
            &mut model.keys,
            &[],
            &mut model.literal
        ),
        ShapeStep::Built
    ));
    assert!(
        matches!(keys.intern_key(&mut model.keys,root),InternedKey::Representative(rep) if rep==root)
    );
    "classed parent"
}
fn subject((): Input) -> Value {
    let kit = QuietKit;
    let service = super::factory::new(
        kit,
        crate::fixtures::contracts::columns(kit),
        wiring::table(kit),
        ryo_language::author::concepts::keys::factory::new(kit),
    );
    check(&service)
}
#[test]
fn succeeds() {
    let name = "ryo_rust::domain::structural_keys::service::StructuralKeysService.build";
    let probe = PointProbe::new(name);
    let kit = probe.worker().at_point(name);
    let service = super::factory::new(
        kit.clone(),
        crate::fixtures::contracts::columns(kit.clone()),
        wiring::table(kit.clone()),
        ryo_language::author::concepts::keys::factory::new(kit),
    );
    let answer = probe
        .verify_once(|| check(&service))
        .expect("one selected production operation");
    assert_eq!(answer, "classed parent");
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
