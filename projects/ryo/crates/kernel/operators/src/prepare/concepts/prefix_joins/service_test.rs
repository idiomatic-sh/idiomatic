//! Unit proofs for `prefix_joins::service` register unification and probed semijoin checks.
#![cfg(test)]
use crate::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use crate::prepare::concepts::prefix::schema::{ChainLink, ChainState, CompiledExpr, RegState};
use crate::prepare::concepts::prefix::types::{
    PrefixDedup, PrefixMaterializeMode, PrefixOutCol, PrefixPhysicalCol, PrefixReg,
};
use crate::prepare::concepts::prefix_fields::service as prefix_fields;
use crate::prepare::concepts::prefix_patterns::service::is_connected;
use crate::prepare::types::LogicalProgram;
use crate::prepare::types::PreparedOverview;
use crate::{
    compare::types::SourceAlias, operands::types::CountMark, operands::types::ProbeMark,
    operands::types::RowCondition, operands::types::SelectedColumns,
    operator_catalog::types::OperatorCall, operator_catalog::types::SelectArguments,
    prepare::interface::PrepareServicePort as _, prepare::service::PrepareService,
    prepare::types::LogicalNode, prepare::types::PlanInput, prepare::types::PlanInputList,
    prepare::types::StepScope, prepare::types::TreeForm, prepare::types::TreeInput,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_tree::tree_read::types::Presence;

#[test]
fn connectivity_requires_link_between_all_registers() {
    let reg = || RegState {
        expr: CompiledExpr::True,
        field: prefix_fields::field_always(),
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

#[test]
fn compile_select_pair_declines_a_cartesian_product_without_refusing_the_plan() {
    let kit = Recorder::default();
    let owner = PrepareService::new(
        crate::test_worker::kernels(ryo_symbols::factory::new(Off), kit.clone()),
        ryo_symbols::factory::new(kit.clone()),
        crate::builder::relation_catalog(kit.clone()),
        crate::builder::prefix_compiler(ryo_symbols::factory::new(kit.clone()), kit.clone()),
        kit.clone(),
    );
    let alias = |name: &str| SourceAlias::Written(name.to_owned().into());
    let select = OperatorCall::Select(SelectArguments {
        sources: vec![
            crate::operands::types::SelectSource {
                step: 0.into(),
                alias: alias("l"),
            },
            crate::operands::types::SelectSource {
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
    let mut dictionary = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let prepared = owner.prepare(&logical, &[], &mut dictionary).unwrap();
    assert!(PreparedOverview::from(&prepared).refused.is_empty());
    let recording = kit.snapshot().unwrap();
    let point = &recording.threads[&std::thread::current().id()].points["ryo_operators::prepare::concepts::prefix_joins::service::compile_select_pair"];
    assert_eq!(point.calls, 1);
    assert_eq!(point.outcomes["Declined"], 1);
}
