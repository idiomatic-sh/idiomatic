//! Verify static closed partition-keyed subgraph precomputation at prepare time.
use super::interface::SubgraphServicePort as _;
use super::service::compute_static_partition_entry;
use crate::operands::types::{
    CountMark, OrderComparison, OrderKind, ProbeMark, RowCondition, SelectSource, SelectedColumns,
    SortDirection,
};
use crate::prepare::interface::Prepare as _;
use crate::prepare::service::{self as preparing, PrepareService, bound_node};
use crate::prepare::types::{
    FaultRisk, LogicalNode, PlanInput, PlanInputList, PreparedProgram, StepScope,
};
use crate::{
    OperatorCall, OrderArguments, SelectArguments, SourceAlias, SpanBetweenArguments, test_worker,
};
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_table::table::{
    schema::Shape,
    types::{CellKind, ShapeColumn},
};

#[test]
fn empty_program_has_no_precomputed_partition_subgraphs() {
    let program = PreparedProgram::default();
    let kit = instrumentation::recording::Recorder::default();
    let planner = PrepareService::new(
        test_worker::kernels(ryo_symbols::factory::new(Off), kit.clone()),
        ryo_symbols::factory::new(kit.clone()),
        kit.clone(),
    );
    assert!(planner.precompute_partition_subgraphs(&program).is_empty());
    let snapshot = kit.snapshot().expect("empty plan closes");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    let measured = &points["ryo_operators::prepare::concepts::subgraph::service::precompute_partition_subgraphs"];
    assert_eq!(measured.calls, 1);
    assert_eq!(measured.counts["rows_in"], 0);
    assert_eq!(measured.counts["rows_out"], 0);
    assert!(compute_static_partition_entry(&program, 0.into(), 0.into()).is_none());
}

fn pass_through_select() -> OperatorCall {
    OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            alias: SourceAlias::Unwritten,
            step: 0.into(),
        }],
        columns: SelectedColumns::All,
        condition: RowCondition::Every,
        count: CountMark::Unmarked,
        probe: ProbeMark::Unmarked,
    })
}

#[test]
fn order_partition_entry_allows_key_column_and_rejects_passthrough_column() {
    let base_shape = Shape::from(vec![
        ShapeColumn {
            name: "grp".to_owned().into(),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: "val".to_owned().into(),
            kind: CellKind::Number,
        },
    ]);
    let select_call = pass_through_select();
    let order_call = OperatorCall::Order(OrderArguments {
        from: 0.into(),
        keys: vec!["grp".to_owned().into()],
        by: vec![OrderComparison {
            column: "val".to_owned().into(),
            kind: OrderKind::Number,
            direction: SortDirection::Ascending,
        }],
        position: "pos".to_owned().into(),
        rank: "rank".to_owned().into(),
        step: "step".to_owned().into(),
    });
    let catalog = PlanInput::Catalog {
        input: 0.into(),
        relation: ryo_relations::catalog::types::Relation::SyntaxTree,
        slot: 0.into(),
    };
    let select_inputs = [catalog];
    let mut logical = preparing::logical_program();
    preparing::input(&mut logical, catalog, base_shape);
    let select_id = preparing::node(
        &mut logical,
        LogicalNode {
            call: &select_call,
            inputs: PlanInputList(&select_inputs),
            scope: StepScope::PerFile,
        },
    );
    let order_inputs = [PlanInput::Node(select_id)];
    let order_id = preparing::node(
        &mut logical,
        LogicalNode {
            call: &order_call,
            inputs: PlanInputList(&order_inputs),
            scope: StepScope::PerFile,
        },
    );
    preparing::emit(&mut logical, 0.into(), order_id, 0.into());
    let mut dictionary = ryo_symbols::factory::new(Off)
        .layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
    let plan = PrepareService::new(
        test_worker::kernels(ryo_symbols::factory::new(Off), Off),
        ryo_symbols::factory::new(Off),
        Off,
    )
    .prepare(&logical, &[], &mut dictionary)
    .expect("prepare order graph");
    assert!(
        compute_static_partition_entry(&plan, order_id, 0.into()).is_some(),
        "Order partition key column must be admitted into static partition entry"
    );
    assert!(
        compute_static_partition_entry(&plan, order_id, 1.into()).is_none(),
        "Order non-key pass-through column must be rejected to avoid corrupting rank/step"
    );
    assert!(
        compute_static_partition_entry(&plan, order_id, 2.into()).is_none(),
        "Order generated rank column must be rejected"
    );
}

#[test]
fn span_between_is_marked_may_fault_and_excluded_from_partition_subgraph() {
    let base_shape = Shape::from(vec![
        ShapeColumn {
            name: "id".to_owned().into(),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: "left".to_owned().into(),
            kind: CellKind::Span,
        },
        ShapeColumn {
            name: "right".to_owned().into(),
            kind: CellKind::Span,
        },
    ]);
    let select_call = pass_through_select();
    let span_call = OperatorCall::SpanBetween(SpanBetweenArguments {
        from: 0.into(),
        start: "left".to_owned().into(),
        end: "right".to_owned().into(),
        output: "merged".to_owned().into(),
    });
    let catalog = PlanInput::Catalog {
        input: 0.into(),
        relation: ryo_relations::catalog::types::Relation::SyntaxTree,
        slot: 0.into(),
    };
    let select_inputs = [catalog];
    let mut logical = preparing::logical_program();
    preparing::input(&mut logical, catalog, base_shape);
    let select_id = preparing::node(
        &mut logical,
        LogicalNode {
            call: &select_call,
            inputs: PlanInputList(&select_inputs),
            scope: StepScope::PerFile,
        },
    );
    let span_inputs = [PlanInput::Node(select_id)];
    let span_id = preparing::node(
        &mut logical,
        LogicalNode {
            call: &span_call,
            inputs: PlanInputList(&span_inputs),
            scope: StepScope::PerFile,
        },
    );
    preparing::emit(&mut logical, 0.into(), span_id, 0.into());
    let mut dictionary = ryo_symbols::factory::new(Off)
        .layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
    let plan = PrepareService::new(
        test_worker::kernels(ryo_symbols::factory::new(Off), Off),
        ryo_symbols::factory::new(Off),
        Off,
    )
    .prepare(&logical, &[], &mut dictionary)
    .expect("prepare span-between graph");
    assert_eq!(
        bound_node(&plan, span_id).profile.subgraph_may_fault,
        FaultRisk::MayFault,
        "SpanBetween has data-dependent InvalidSpan and must be marked FaultRisk::MayFault"
    );
    assert!(
        compute_static_partition_entry(&plan, span_id, 0.into()).is_none(),
        "SpanBetween must not be admitted into static partition subgraphs"
    );
}
