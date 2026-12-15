//! Unit proofs for `prepare::concepts::prefix_probes::service` existential and sibling probes.
#![cfg(test)]

use super::service::chain_to_existential_check;
use crate::compare::types::{Comparator, LiteralWord};
use crate::prepare::concepts::prefix::schema::{ChainLink, ChainState, CompiledExpr, RegState};
use crate::prepare::concepts::prefix::types::{
    CheckPolarity, PatternGuard, PrefixAtom, PrefixDedup, PrefixMaterializeMode, PrefixOutCol,
    PrefixPhysicalCol, PrefixReg, ProbeStep,
};
use crate::prepare::concepts::prefix_fields::service::field_always;
use ryo_tree::tree_read::types::Presence;

#[test]
fn converts_linear_and_sibling_chains_into_existential_checks() {
    let reg = |expr: CompiledExpr, must_have_parent: Presence| RegState {
        expr,
        field: field_always(),
        must_have_parent,
        reads_base_text: Presence::Absent,
        unfiltered_text_source: Presence::Absent,
    };
    let sibling_chain = ChainState {
        elements_rel: Some(0.into()),
        edges_rel: Some(1.into()),
        regs: vec![
            reg(CompiledExpr::True, Presence::Absent),
            reg(
                CompiledExpr::Atom(PrefixAtom::KindEq(LiteralWord(10))),
                Presence::Present,
            ),
            reg(
                CompiledExpr::Atom(PrefixAtom::KindEq(LiteralWord(20))),
                Presence::Present,
            ),
        ],
        links: vec![
            ChainLink::ParentChild {
                parent: PrefixReg(0),
                child: PrefixReg(1),
            },
            ChainLink::ParentChild {
                parent: PrefixReg(0),
                child: PrefixReg(2),
            },
        ],
        guards: vec![PatternGuard::OrdinalCmp(
            PrefixReg(2),
            PrefixReg(1),
            Comparator::Greater,
        )],
        checks: Vec::new(),
        child_counts: Vec::new(),
        upstream_text_kinds: Vec::new(),
        upstream_text_fields: Vec::new(),
        rhs_text_kinds: Vec::new(),
        rhs_text_fields: Vec::new(),
        upstream_all_spans: Presence::Absent,
        rhs_all_spans: Presence::Absent,
        output_cols: Box::new([PrefixOutCol::Tree(PrefixReg(1), PrefixPhysicalCol::Id)]),
        dedup: PrefixDedup::None,
        mode: PrefixMaterializeMode::Direct,
    };
    let check = chain_to_existential_check(
        &sibling_chain,
        PrefixReg(1),
        PrefixReg(0),
        CheckPolarity::NotExists,
    )
    .expect("sibling probe");
    assert_eq!(check.polarity, CheckPolarity::NotExists);
    assert_eq!(check.steps.len(), 1_usize);
    assert!(matches!(
        check.steps[0],
        ProbeStep::ToSibling {
            ordinal_cmp: Some(Comparator::Greater),
            ..
        }
    ));
}

#[test]
fn bind_sibling_requires_a_single_strict_ordinal_comparison_on_one_parent() {
    use super::{interface::PrefixProbesServicePort as _, schema::SiblingSide};
    use crate::compare::types::Scalar;
    use crate::prepare::concepts::prefix::schema::PrefixColMap;
    use crate::prepare::concepts::prefix_patterns::service::edges_source_chain;
    use ryo_table::table::{
        schema::Shape,
        types::{CellKind, ShapeColumn},
    };
    let kit = instrumentation::recording::Recorder::default();
    let owner = crate::PrepareService::new(
        crate::test_worker::kernels(ryo_symbols::factory::new(instrumentation::Off), kit.clone()),
        ryo_symbols::factory::new(kit.clone()),
        kit.clone(),
    );
    let shape = Shape::from(vec![ShapeColumn {
        name: "ordinal".to_owned().into(),
        kind: CellKind::Number,
    }]);
    let chain = edges_source_chain(0.into(), &[2.into()], &shape).unwrap();
    let side = |slot: usize| SiblingSide {
        chain: &chain,
        parent: PrefixReg(0),
        columns: PrefixColMap::Side {
            source: slot.into(),
            cols: &chain.output_cols,
        },
    };
    let ordinal = |slot: usize| Box::new(Scalar::Column(slot.into(), 0.into(), CellKind::Number));
    let strict = Scalar::Compare(Comparator::Greater, ordinal(1), ordinal(0));
    let inclusive = Scalar::Compare(Comparator::GreaterOrEqual, ordinal(1), ordinal(0));
    assert!(
        owner
            .bind_sibling(side(0), side(1), &[&inclusive])
            .is_none()
    );
    assert!(
        owner
            .bind_sibling(side(0), side(1), &[&strict, &strict])
            .is_none()
    );
    assert!(
        owner
            .bind_sibling(
                side(0),
                SiblingSide {
                    parent: PrefixReg(1),
                    ..side(1)
                },
                &[&strict]
            )
            .is_none()
    );
    let check = owner.bind_sibling(side(0), side(1), &[&strict]).unwrap();
    assert_eq!(check.host, PrefixReg(1));
    assert!(matches!(
        check.steps.as_ref(),
        [ProbeStep::ToSibling {
            ordinal_cmp: Some(Comparator::Greater),
            ..
        }]
    ));
    let snapshot = kit.snapshot().unwrap();
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::prepare::concepts::prefix_probes::service::bind_sibling"];
    assert_eq!(point.calls, 4);
    assert_eq!(point.outcomes["Declined"], 3);
    assert_eq!(point.outcomes["Bound"], 1);
}
