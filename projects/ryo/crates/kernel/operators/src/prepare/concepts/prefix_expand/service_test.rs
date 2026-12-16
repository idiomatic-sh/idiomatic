//! Unit tests for Wave C3d prefix expansion helpers (`Extend`, `GroupCount`, `Union`).
use super::interface::PrefixExpandServicePort;
use crate::compare::types::LiteralWord;
use crate::prepare::concepts::prefix::schema::ChainState;
use crate::prepare::concepts::prefix::schema::TreeProjection;
use crate::prepare::concepts::prefix::schema::{CompiledExpr, PrefixCompiler};
use crate::prepare::concepts::prefix::types::{
    Lowering, MatcherPlan, PrefixAtom, PrefixDedup, PrefixMatcherId, PrefixMaterializeMode,
    PrefixNodeBinding, PrefixOutCol, PrefixPhysicalCol, PrefixReg,
};
use crate::prepare::concepts::{prefix_anchors, prefix_fields, prefix_predicates};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};

mod constants;
mod project;

#[test]
fn register_union_matcher_declines_an_empty_union_without_visiting_branches() {
    let kit = Recorder::default();
    let owner = super::factory::new(
        kit.clone(),
        ryo_symbols::factory::new(kit.clone()),
        prefix_predicates::factory::new(kit.clone()),
        prefix_anchors::factory::new(kit.clone(), prefix_fields::factory::new(kit.clone())),
    );
    let mut compiler = PrefixCompiler::default();
    assert_eq!(
        owner.register_union_matcher(&[], &mut compiler),
        Lowering::Declined
    );
    assert!(compiler.matchers.is_empty());
    assert!(compiler.matcher_index.is_empty());
    let recording = kit.snapshot().expect("registration closes on decline");
    let point = &recording.threads[&std::thread::current().id()].points["ryo_operators::prepare::concepts::prefix_expand::service::register_union_matcher"];
    assert_eq!(point.calls, 1);
    assert_eq!(point.outcomes["Declined"], 1);
    assert!(
        !recording.threads[&std::thread::current().id()]
            .points
            .contains_key(
                "ryo_operators::prepare::concepts::prefix_predicates::service::bind_kinds"
            )
    );
}

#[test]
fn register_distinct_kind_filters() {
    let kit = Off;
    let words = ryo_symbols::factory::new(kit);

    check(&super::factory::new(
        kit,
        words,
        prefix_predicates::factory::new(kit),
        prefix_anchors::factory::new(kit, prefix_fields::factory::new(kit)),
    ));
}

fn check(service: &impl PrefixExpandServicePort) {
    let shape = Shape::from(vec![ShapeColumn {
        name: "id".to_owned().into(),
        kind: CellKind::Node,
    }]);
    let mut compiler = PrefixCompiler::default();
    let unconstrained =
        Option::<ChainState>::from(TreeProjection::Elements(0.into(), &[0.into()], &shape))
            .unwrap();
    assert_eq!(
        service.register_chain_matcher(&unconstrained, &mut compiler),
        Lowering::Declined
    );
    let branches = [10_u64, 20].map(|kind| {
        let mut chain =
            Option::<ChainState>::from(TreeProjection::Elements(0.into(), &[0.into()], &shape))
                .unwrap();
        chain.regs[0].expr = CompiledExpr::Atom(PrefixAtom::KindEq(LiteralWord(kind)));
        chain
    });
    assert_eq!(
        service.register_union_matcher(&branches[..1], &mut compiler),
        Lowering::Declined
    );
    assert!(compiler.matchers.is_empty());
    let chain_binding = Lowering::Compiled(PrefixNodeBinding {
        matcher: PrefixMatcherId(0),
        output: Box::new([PrefixOutCol::Tree(PrefixReg(0), PrefixPhysicalCol::Id)]),
        dedup: PrefixDedup::None,
        mode: PrefixMaterializeMode::Direct,
    });
    assert_eq!(
        service.register_chain_matcher(&branches[0], &mut compiler),
        chain_binding
    );
    let union_binding = Lowering::Compiled(PrefixNodeBinding {
        matcher: PrefixMatcherId(2),
        output: Box::new([]),
        dedup: PrefixDedup::Distinct,
        mode: PrefixMaterializeMode::Direct,
    });
    assert_eq!(
        service.register_union_matcher(&branches, &mut compiler),
        union_binding
    );
    let repeated =
        Option::<PrefixNodeBinding>::from(service.register_union_matcher(&branches, &mut compiler))
            .expect("repeat reuses the registered union");
    assert_eq!(repeated.matcher, PrefixMatcherId(2));
    assert_eq!(repeated.dedup, PrefixDedup::Distinct);
    assert_eq!(compiler.matchers.len(), 3_usize);
    let MatcherPlan::Union(selected) = &compiler.matchers[2].plan else {
        panic!("expected a union after two direct matchers")
    };
    assert_eq!(selected.len(), 2_usize);
    for (branch, id) in selected.iter().zip([0_u32, 1]) {
        assert_eq!(branch.matcher, PrefixMatcherId(id));
        assert_eq!(
            branch.output.as_ref(),
            [PrefixOutCol::Tree(PrefixReg(0), PrefixPhysicalCol::Id)]
        );
        assert_eq!(branch.dedup, PrefixDedup::None);
    }
}
