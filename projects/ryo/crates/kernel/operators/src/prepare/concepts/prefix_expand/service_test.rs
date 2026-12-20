//! Unit tests for Wave C3d prefix expansion helpers (`Extend`, `GroupCount`, `Union`).
use super::interface::PrefixExpandServicePort;
use crate::compare::types::LiteralWord;
use crate::compare::types::{LiteralText, PlanConstant, PlanNumber};
use crate::operands::types::ExtendedValue;
use crate::operator_catalog::types::{ExtendArguments, OperatorCall, ProjectArguments};
use crate::prepare::concepts::prefix::schema::ChainState;
use crate::prepare::concepts::prefix::schema::TreeProjection;
use crate::prepare::concepts::prefix::schema::{Chains, StepResult, Unions};
use crate::prepare::concepts::prefix::schema::{CompiledExpr, PrefixCompiler};
use crate::prepare::concepts::prefix::types::PrefixTextId;
use crate::prepare::concepts::prefix::types::{
    Lowering, MatcherPlan, PrefixAtom, PrefixDedup, PrefixMatcherId, PrefixMaterializeMode,
    PrefixNodeBinding, PrefixOutCol, PrefixPhysicalCol, PrefixReg,
};
use crate::prepare::concepts::{prefix_anchors, prefix_fields, prefix_predicates};
use crate::prepare::types::{PlanInput, PreparedProgram};
use crate::steps::types::PlanNodeId;
use crate::steps::types::StepNumber;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::table::types::{CellWord, ColumnName};
use std::ops::Index;

#[test]
fn register_union_matcher_declines_an_empty_union_without_visiting_branches() {
    let kit = Recorder::default();
    let owner = super::factory::new(
        kit.clone(),
        crate::kernel_fixture::symbols(kit.clone()),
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
fn projection_constants_and_distinct_kind_filters_share_the_compiler() {
    let kit = Off;
    let words = crate::kernel_fixture::symbols(kit);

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
    let (plan, node) = projection(shape);
    let bound = Index::index(plan.as_ref(), node);
    let dictionary = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    let chains = [Some(unconstrained.clone())];
    assert_eq!(
        service.compile_unary_step(
            bound,
            0.into(),
            Chains(&chains),
            Unions::default(),
            &dictionary,
            &mut compiler
        ),
        Lowering::Compiled(StepResult::Single(Box::new(unconstrained)))
    );
    assert_eq!(
        service.compile_unary_step(
            bound,
            0.into(),
            Chains::default(),
            Unions::default(),
            &dictionary,
            &mut compiler
        ),
        Lowering::Declined
    );

    let (args, invalid) = constants();
    assert_eq!(
        service.compile_extend_values(&args, &dictionary, &mut compiler),
        Lowering::Compiled(
            crate::prepare::concepts::prefix::types::PrefixOutputColumns(vec![
                PrefixOutCol::Const(CellKind::Number, CellWord::from(7_u64)),
                PrefixOutCol::Const(CellKind::Flag, CellWord::from(1_u64)),
                PrefixOutCol::ConstText(PrefixTextId(0)),
            ])
        )
    );
    assert_eq!(
        Option::<crate::prepare::concepts::prefix::types::PrefixOutputColumns>::from(
            service.compile_extend_values(&args, &dictionary, &mut compiler),
        )
        .expect("repeated constants")
        .0[2],
        PrefixOutCol::ConstText(PrefixTextId(0))
    );

    assert_eq!(
        service.compile_extend_values(&invalid, &dictionary, &mut compiler),
        Lowering::Declined
    );

    verify_union(service, &branches, &mut compiler);
}

fn verify_union(
    service: &impl PrefixExpandServicePort,
    branches: &[ChainState],
    compiler: &mut PrefixCompiler,
) {
    let repeated =
        Option::<PrefixNodeBinding>::from(service.register_union_matcher(branches, compiler))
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

fn projection(shape: Shape) -> (PreparedProgram, PlanNodeId) {
    let work = crate::test_worker::restore_graph(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[
            (
                &OperatorCall::Base(0.into()),
                &[PlanInput::Relation(0.into())],
            ),
            (
                &OperatorCall::Project(ProjectArguments {
                    from: 0.into(),
                    columns: vec!["id".to_owned().into()],
                }),
                &[PlanInput::Node(0.into())],
            ),
        ],
        &[shape],
        Vec::new(),
        Off,
    )
    .unwrap();
    (work.plan, work.node)
}

fn constants() -> (ExtendArguments, ExtendArguments) {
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
    let invalid = ExtendArguments {
        from: StepNumber::from(0_usize),
        values: vec![ExtendedValue {
            name: ColumnName::from("bad".to_owned()),
            value: PlanConstant::Absent,
        }],
    };
    (args, invalid)
}
