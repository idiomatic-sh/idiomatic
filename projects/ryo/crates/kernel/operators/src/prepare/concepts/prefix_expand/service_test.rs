//! Unit tests for Wave C3d prefix expansion helpers (`Extend`, `GroupCount`, `Union`).
use super::interface::PrefixExpandServicePort;
use crate::compare::types::{LiteralText, LiteralWord, PlanConstant, PlanNumber};
use crate::operands::types::ExtendedValue;
use crate::operator_catalog::types::ExtendArguments;
use crate::prepare::concepts::prefix::schema::{CompiledExpr, PrefixCompiler};
use crate::prepare::concepts::prefix::types::{
    Lowering, MatcherPlan, PrefixAtom, PrefixDedup, PrefixMatcherId, PrefixMaterializeMode,
    PrefixNodeBinding, PrefixOutCol, PrefixPhysicalCol, PrefixReg, PrefixTextId,
};
use crate::prepare::concepts::{prefix_anchors, prefix_fields, prefix_predicates};
use crate::steps::types::StepNumber;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, CellWord, ColumnName, ShapeColumn};

#[test]
fn extend_values_handle_number_flag_text_and_reject_absent() {
    let words = ryo_symbols::factory::new(Off);
    check_constants(&super::factory::new(
        Off,
        words,
        prefix_predicates::factory::new(Off),
        prefix_anchors::factory::new(Off, prefix_fields::factory::new(Off)),
    ));
}

fn check_constants(binder: &impl PrefixExpandServicePort) {
    let dictionary = InternServicePort::layer(
        &ryo_symbols::factory::new(Off),
        &FrozenDictionary::default(),
    );
    let mut compiler = PrefixCompiler::default();
    let args = ExtendArguments {
        from: StepNumber::from(0_usize),
        values: vec![
            ExtendedValue {
                name: ColumnName::from("n".to_owned()),
                value: PlanConstant::Number(PlanNumber::Whole(7_i64.into())),
            },
            ExtendedValue {
                name: ColumnName::from("f".to_owned()),
                value: PlanConstant::Text(LiteralText::from("true".to_owned())),
            },
            ExtendedValue {
                name: ColumnName::from("s".to_owned()),
                value: PlanConstant::Text(LiteralText::from("hello".to_owned())),
            },
        ],
    };
    assert_eq!(
        binder.compile_extend_values(&args, &dictionary, &mut compiler),
        Lowering::Compiled(vec![
            PrefixOutCol::Const(CellKind::Number, CellWord::from(7_u64)),
            PrefixOutCol::Const(CellKind::Flag, CellWord::from(1_u64)),
            PrefixOutCol::ConstText(PrefixTextId(0)),
        ])
    );
    assert_eq!(
        Option::<Vec<PrefixOutCol>>::from(binder.compile_extend_values(
            &args,
            &dictionary,
            &mut compiler
        ))
        .expect("repeated constants")[2],
        PrefixOutCol::ConstText(PrefixTextId(0))
    );

    let invalid = ExtendArguments {
        from: StepNumber::from(0_usize),
        values: vec![ExtendedValue {
            name: ColumnName::from("bad".to_owned()),
            value: PlanConstant::Absent,
        }],
    };
    assert_eq!(
        binder.compile_extend_values(&invalid, &dictionary, &mut compiler),
        Lowering::Declined
    );
}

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
        prefix_fields::service::tree_source_chain(0.into(), &[0.into()], &shape).unwrap();
    assert_eq!(
        service.register_chain_matcher(&unconstrained, &mut compiler),
        Lowering::Declined
    );
    let branches = [10_u64, 20].map(|kind| {
        let mut chain =
            prefix_fields::service::tree_source_chain(0.into(), &[0.into()], &shape).unwrap();
        chain.regs[0].expr = CompiledExpr::Atom(PrefixAtom::KindEq(LiteralWord(kind)));
        chain
    });
    assert_eq!(
        service.register_union_matcher(&branches[..1], &mut compiler),
        Lowering::Declined
    );
    assert!(compiler.matchers.is_empty());
    assert_eq!(
        service.register_chain_matcher(&branches[0], &mut compiler),
        Lowering::Compiled(PrefixNodeBinding {
            matcher: PrefixMatcherId(0),
            output: Box::new([PrefixOutCol::Tree(PrefixReg(0), PrefixPhysicalCol::Id)]),
            dedup: PrefixDedup::None,
            mode: PrefixMaterializeMode::Direct,
        })
    );
    assert_eq!(
        service.register_union_matcher(&branches, &mut compiler),
        Lowering::Compiled(PrefixNodeBinding {
            matcher: PrefixMatcherId(2),
            output: Box::new([]),
            dedup: PrefixDedup::Distinct,
            mode: PrefixMaterializeMode::Direct,
        })
    );
    let Lowering::Compiled(repeated) = service.register_union_matcher(&branches, &mut compiler)
    else {
        panic!("repeat reuses the registered union")
    };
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
