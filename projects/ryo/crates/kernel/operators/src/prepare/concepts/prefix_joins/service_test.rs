//! Unit proofs for `prefix_joins::service` register unification and probed semijoin checks.
#![cfg(test)]
use super::interface::PrefixJoinsServicePort;
use super::schema::PairSelectCtx;
use crate::compare::types::{Comparator, Scalar};
use crate::operands::types::SelectSource;
use crate::operator_catalog::collections::operators::select::types::{
    Candidates, Multiplicity, Selection,
};
use crate::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use crate::prepare::concepts::prefix::schema::Connectivity;
use crate::prepare::concepts::prefix::schema::PrefixCompiler;
use crate::prepare::concepts::prefix::schema::TreeProjection;
use crate::prepare::concepts::prefix::schema::{ChainLink, ChainState, CompiledExpr, RegState};
use crate::prepare::concepts::prefix::types::FieldCondition;
use crate::prepare::concepts::prefix::types::Lowering;
use crate::prepare::concepts::prefix::types::{
    PrefixDedup, PrefixMaterializeMode, PrefixOutCol, PrefixPhysicalCol, PrefixReg,
};
use crate::prepare::concepts::prefix_fields;
use crate::prepare::concepts::prefix_predicates;
use crate::prepare::concepts::{prefix_patterns, prefix_probes, prefix_semijoins};
use crate::prepare::types::LogicalProgram;
use crate::prepare::types::PreparedOverview;
use crate::{
    compare::types::SourceAlias, operands::types::CountMark, operands::types::ProbeMark,
    operands::types::RowCondition, operands::types::SelectedColumns,
    operator_catalog::types::OperatorCall, operator_catalog::types::SelectArguments,
    prepare::interface::PrepareServicePort as _, prepare::types::LogicalNode,
    prepare::types::PlanInput, prepare::types::PlanInputList, prepare::types::StepScope,
    prepare::types::TreeForm, prepare::types::TreeInput,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_tree::tree_read::types::Presence;
use std::ops::Index;

#[test]
fn connectivity_requires_link_between_all_registers() {
    let reg = || RegState {
        expr: CompiledExpr::True,
        field: FieldCondition::default(),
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
    assert_eq!(Connectivity::from(&chain), Connectivity::Disconnected);
    chain.links.push(ChainLink::ParentChild {
        parent: PrefixReg(0),
        child: PrefixReg(1),
    });
    assert_eq!(Connectivity::from(&chain), Connectivity::Connected);
}

#[test]
fn compile_select_pair_declines_a_cartesian_product_without_refusing_the_plan() {
    let kit = Recorder::default();
    let owner = crate::run_factory::planner(
        crate::test_worker::kernels(crate::kernel_fixture::symbols(Off), kit.clone()),
        crate::kernel_fixture::symbols(kit.clone()),
        crate::run_factory::relation_catalog(kit.clone()),
        crate::run_factory::prefix_compiler(
            crate::kernel_fixture::symbols(kit.clone()),
            kit.clone(),
        ),
        kit.clone(),
    );
    let alias = |name: &str| SourceAlias::Written(name.to_owned().into());
    let select = OperatorCall::Select(SelectArguments {
        sources: vec![
            SelectSource {
                step: 0.into(),
                alias: alias("l"),
            },
            SelectSource {
                step: 1.into(),
                alias: alias("r"),
            },
        ],
        columns: SelectedColumns::Items(
            vec![crate::operands::types::SelectItem {
                value: crate::compare::types::PlanExpression::Column(
                    crate::compare::types::ExpressionColumn {
                        alias: alias("l"),
                        column: "id".to_owned().into(),
                    },
                ),
                name: "id".to_owned().into(),
            }]
            .into(),
        ),
        count: CountMark::Unmarked,
        probe: ProbeMark::Unmarked,
        condition: RowCondition::Every,
    });
    let source = PlanInput::Tree(TreeInput {
        relation: 0.into(),
        catalog: Relation::SyntaxTree,
        slot: 0.into(),
        form: TreeForm::Elements,
        columns: &[0.into()],
    });
    let inputs = [source, source];
    let builder = crate::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    builder.input(
        &mut logical,
        source,
        Shape::from(vec![ShapeColumn {
            name: "id".to_owned().into(),
            kind: CellKind::Node,
        }]),
    );
    let node = builder.node(
        &mut logical,
        LogicalNode {
            call: &select,
            inputs: PlanInputList(&inputs),
            scope: StepScope::PerFile,
        },
    );
    builder.emit(&mut logical, 0.into(), node, 0.into());
    let mut dictionary = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    let prepared = owner.prepare(&logical, &[], &mut dictionary).unwrap();
    assert!(PreparedOverview::from(&prepared).refused.is_empty());
    let recording = kit.snapshot().unwrap();
    let point = &recording.threads[&std::thread::current().id()].points["ryo_operators::prepare::concepts::prefix_joins::service::compile_select_pair"];
    assert_eq!(point.calls, 1);
    assert_eq!(point.outcomes["Declined"], 1);
}

#[test]
fn pair_join_preserves_the_kept_identifier_only_for_matching_probes() {
    let patterns = prefix_patterns::factory::new(
        Off,
        crate::kernel_fixture::symbols(Off),
        prefix_predicates::factory::new(Off),
        prefix_fields::factory::new(Off),
    );
    let semijoins =
        prefix_semijoins::factory::new(Off, patterns.clone(), prefix_probes::factory::new(Off));
    check(&super::factory::new(Off, patterns, semijoins));
}

fn check(service: &impl PrefixJoinsServicePort) {
    let shape = Shape::from(vec![ShapeColumn {
        name: "id".to_owned().into(),
        kind: CellKind::Node,
    }]);
    let chain =
        Option::<ChainState>::from(TreeProjection::Elements(0.into(), &[], &shape)).unwrap();
    let source = PlanInput::Tree(TreeInput {
        relation: 0.into(),
        catalog: Relation::SyntaxTree,
        slot: 0.into(),
        form: TreeForm::Elements,
        columns: &[],
    });
    let args = SelectArguments {
        sources: vec![
            SelectSource {
                step: 0.into(),
                alias: SourceAlias::Written("l".to_owned().into()),
            },
            SelectSource {
                step: 1.into(),
                alias: SourceAlias::Written("r".to_owned().into()),
            },
        ],
        columns: SelectedColumns::All,
        condition: RowCondition::Every,
        count: CountMark::Unmarked,
        probe: ProbeMark::Probed(1.into()),
    };
    let work = crate::test_worker::restore(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &OperatorCall::Select(args.clone()),
        [source, source],
        &[shape],
        Vec::new(),
        Off,
    )
    .unwrap();
    let bound = Index::index(work.plan.as_ref(), work.node);
    let dictionary = &work.context.dictionary;
    let id = |side: usize| Scalar::Column(side.into(), 0.into(), CellKind::Node);
    let select = |condition| Selection {
        admission: None,
        candidates: Candidates::All,
        values: vec![id(0)],
        condition,
        multiplicity: Multiplicity::All,
        plan: std::sync::Arc::default(),
    };
    let matched = select(Scalar::Compare(
        Comparator::Equal,
        Box::new(id(0)),
        Box::new(id(1)),
    ));
    let unrelated = select(Scalar::Value(CellKind::Flag, 1_u64.into()));
    let mut compiler = PrefixCompiler::default();
    let pair = PairSelectCtx {
        graph: work.plan.as_ref(),
        bound,
        args: &args,
        selection: &matched,
        chains: &[],
    };
    assert_eq!(
        service.compile_select_pair(&pair, dictionary, &mut compiler),
        Lowering::Compiled(chain)
    );
    let cartesian = PairSelectCtx {
        selection: &unrelated,
        ..pair
    };
    assert_eq!(
        service.compile_select_pair(&cartesian, dictionary, &mut compiler),
        Lowering::Declined
    );
}
