use super::service::refresh_unfiltered_text;
use crate::compare::types::LiteralWord;
use crate::prepare::concepts::prefix::schema::{CompiledExpr, RegState};
use crate::prepare::concepts::prefix::types::PrefixAtom;
use crate::prepare::concepts::prefix_fields::service::field_always;
use ryo_tree::Presence;

#[test]
fn refresh_unfiltered_text_tracks_finite_kind_constraint() {
    let mut reg = RegState {
        expr: CompiledExpr::True,
        field: field_always(),
        must_have_parent: Presence::Absent,
        reads_base_text: Presence::Present,
        unfiltered_text_source: Presence::Absent,
    };
    refresh_unfiltered_text(&mut reg);
    assert_eq!(reg.unfiltered_text_source, Presence::Present);

    reg.expr = CompiledExpr::Atom(PrefixAtom::KindEq(LiteralWord(7)));
    refresh_unfiltered_text(&mut reg);
    assert_eq!(reg.unfiltered_text_source, Presence::Absent);
}
