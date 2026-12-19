//! Comments and repeated spaces separate visible tokens only once.
use super::interface::NavigationServicePort;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use crate::lib_test::wiring;
use crate::outbound::syntax::fixtures::script;
use ryo_language::FileId;
use ryo_language::Position;
use ryo_language::author::concepts::element_reads::types::Tree;
use ryo_language::author::concepts::names::interface::NamesServicePort as _;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as _;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::types::ByteSlice;
use ryo_replay::PointProbe;
type Input = ();
type Value = &'static str;
type Failure = ();
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("navigation_on_scripted_tree"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value("pub crate"),
}];
fn check(service: &impl NavigationServicePort) -> Value {
    let piece = crate::scripted_tree!(Visibility{ PubKw("pub"),Whitespace("   "),Comment("/*gap*/"),Ident("crate") });

    let (elements, mut symbols, source) = script::table_of(&piece);
    let tree = Tree {
        elements: &elements,
        source: ByteSlice::from(source.as_bytes()),
        file: FileId::from(0_u32),
    };

    let from = service.stage_collapsed(&tree, &mut symbols, Position::from(0_u32));
    let written = wiring::roles(
        QuietKit,
        ryo_language::author::concepts::keys::factory::new(QuietKit),
    )
    .names
    .end_name(&mut symbols, tree.source, from);
    let SymbolText::Text(text) = wiring::table(QuietKit).text_of(&symbols, tree.source, written)
    else {
        return "missing";
    };
    if <&str>::from(text) == "pub crate" {
        "pub crate"
    } else {
        "incorrect spacing"
    }
}
fn subject((): Input) -> Value {
    let kit = QuietKit;
    let service = crate::fixtures::contracts::navigation(kit);
    check(&service)
}
#[test]
fn succeeds() {
    let name = "ryo_rust::domain::navigation::service::NavigationService.stage_collapsed";
    let probe = PointProbe::new(name);
    let kit = probe.worker().at_point(name);
    let service = crate::fixtures::contracts::navigation(kit);
    let answer = probe
        .verify_once(|| check(&service))
        .expect("one selected production operation");
    assert_eq!(answer, "pub crate");
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
