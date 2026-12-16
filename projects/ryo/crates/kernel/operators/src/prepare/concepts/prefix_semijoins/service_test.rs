use super::interface::PrefixSemijoinsServicePort;
use crate::compare::types::LiteralWord;
use crate::prepare::concepts::prefix::schema::{CompiledExpr, RegState};
use crate::prepare::concepts::prefix::types::FieldCondition;
use crate::prepare::concepts::prefix::types::PrefixAtom;
use crate::prepare::concepts::prefix_fields;
use crate::prepare::concepts::prefix_patterns;
use crate::prepare::concepts::prefix_predicates;
use crate::prepare::concepts::prefix_probes;
use instrumentation::Off;
use ryo_tree::tree_read::types::Presence;

mod antijoin;
mod probed;
mod unification;

#[test]
fn refresh_unfiltered_text_tracks_finite_kind_constraint() {
    let words = ryo_symbols::factory::new(Off);
    check(&super::factory::new(
        Off,
        prefix_patterns::factory::new(
            Off,
            words,
            prefix_predicates::factory::new(Off),
            prefix_fields::factory::new(Off),
        ),
        prefix_probes::factory::new(Off),
    ));
}

fn check(service: &impl PrefixSemijoinsServicePort) {
    let unfiltered = |unfiltered_text_source| RegState {
        expr: CompiledExpr::True,
        field: FieldCondition::default(),
        must_have_parent: Presence::Absent,
        reads_base_text: Presence::Present,
        unfiltered_text_source,
    };
    let mut reg = unfiltered(Presence::Absent);
    let expected = unfiltered(Presence::Present);
    assert_ne!(reg, expected);
    service.refresh_unfiltered_text(&mut reg);
    assert_eq!(reg, expected);

    reg.expr = CompiledExpr::Atom(PrefixAtom::KindEq(LiteralWord(7)));
    let filtered = RegState {
        expr: CompiledExpr::Atom(PrefixAtom::KindEq(LiteralWord(7))),
        ..unfiltered(Presence::Absent)
    };
    assert_ne!(reg, filtered);
    service.refresh_unfiltered_text(&mut reg);
    assert_eq!(reg, filtered);
}
