//! Unit proofs for `prefix_joins::service` register unification and probed semijoin checks.
#![cfg(test)]

use crate::prepare::concepts::prefix::schema::{ChainLink, ChainState, CompiledExpr, RegState};
use crate::prepare::concepts::prefix::types::{
    PrefixDedup, PrefixMaterializeMode, PrefixOutCol, PrefixPhysicalCol, PrefixReg,
};
use crate::prepare::concepts::prefix_fields::service::field_always;
use crate::prepare::concepts::prefix_patterns::service::is_connected;
use ryo_tree::Presence;

#[test]
fn connectivity_requires_link_between_all_registers() {
    let reg = || RegState {
        expr: CompiledExpr::True,
        field: field_always(),
        must_have_parent: Presence::Absent,
        reads_base_text: Presence::Absent,
        unfiltered_text_source: Presence::Absent,
    };
    let mut chain = ChainState {
        elements_rel: Some(0.into()),
        edges_rel: Some(1.into()),
        regs: vec![reg(), reg()],
        links: Vec::new(),
        guards: Vec::new(),
        checks: Vec::new(),
        child_counts: Vec::new(),
        upstream_text_kinds: Vec::new(),
        upstream_text_fields: Vec::new(),
        rhs_text_kinds: Vec::new(),
        rhs_text_fields: Vec::new(),
        upstream_all_spans: Presence::Absent,
        rhs_all_spans: Presence::Absent,
        output_cols: Box::new([PrefixOutCol::Tree(PrefixReg(0), PrefixPhysicalCol::Id)]),
        dedup: PrefixDedup::None,
        mode: PrefixMaterializeMode::Direct,
    };
    assert_eq!(is_connected(&chain), Presence::Absent);
    chain.links.push(ChainLink::ParentChild {
        parent: PrefixReg(0),
        child: PrefixReg(1),
    });
    assert_eq!(is_connected(&chain), Presence::Present);
}
