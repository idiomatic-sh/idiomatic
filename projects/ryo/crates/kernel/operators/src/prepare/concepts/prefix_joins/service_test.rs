//! Unit proofs for `prefix_joins::service` register unification and probed semijoin checks.
#![cfg(test)]

use crate::prepare::concepts::prefix::schema::{ChainLink, ChainState, CompiledExpr, RegState};
use crate::prepare::concepts::prefix::types::{
    PrefixDedup, PrefixMaterializeMode, PrefixOutCol, PrefixPhysicalCol, PrefixReg,
};
use crate::prepare::concepts::prefix_fields::service::field_always;
use crate::prepare::concepts::prefix_patterns::service::is_connected;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_tree::tree_read::types::Presence;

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

#[test]
fn compile_select_pair_declines_a_cartesian_product_without_refusing_the_plan() {
    use crate::prepare::service as plan;
    use crate::{PlanInput, Prepare as _};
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
    let alias = |name: &str| crate::SourceAlias::Written(name.to_owned().into());
    let select = crate::OperatorCall::Select(crate::SelectArguments {
        sources: vec![
            crate::SelectSource {
                step: 0.into(),
                alias: alias("l"),
            },
            crate::SelectSource {
                step: 1.into(),
                alias: alias("r"),
            },
        ],
        columns: crate::SelectedColumns::Items(
            vec![crate::SelectItem {
                value: crate::PlanExpression::Column(crate::ExpressionColumn {
                    alias: alias("l"),
                    column: "id".to_owned().into(),
                }),
                name: "id".to_owned().into(),
            }]
            .into(),
        ),
        count: crate::CountMark::Unmarked,
        probe: crate::ProbeMark::Unmarked,
        condition: crate::RowCondition::Every,
    });
    let source = PlanInput::Tree(crate::TreeInput {
        relation: 0.into(),
        catalog: ryo_relations::catalog::types::Relation::SyntaxTree,
        slot: 0.into(),
        form: crate::TreeForm::Elements,
        columns: &[0.into()],
    });
    let inputs = [source, source];
    let mut logical = plan::logical_program();
    plan::input(
        &mut logical,
        source,
        Shape::from(vec![ShapeColumn {
            name: "id".to_owned().into(),
            kind: CellKind::Node,
        }]),
    );
    let node = plan::node(
        &mut logical,
        crate::LogicalNode {
            call: &select,
            inputs: crate::PlanInputList(&inputs),
            scope: crate::StepScope::PerFile,
        },
    );
    plan::emit(&mut logical, 0.into(), node, 0.into());
    let mut dictionary = ryo_symbols::factory::new(instrumentation::Off)
        .layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
    let prepared = owner.prepare(&logical, &[], &mut dictionary).unwrap();
    assert!(plan::refused(&prepared).is_empty());
    let recording = kit.snapshot().unwrap();
    let point = &recording.threads[&std::thread::current().id()].points["ryo_operators::prepare::concepts::prefix_joins::service::compile_select_pair"];
    assert_eq!(point.calls, 1);
    assert_eq!(point.outcomes["Declined"], 1);
}
