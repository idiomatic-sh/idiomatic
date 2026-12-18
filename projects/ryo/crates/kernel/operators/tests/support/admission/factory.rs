//! The original six admission operations with independently declared schemas and real worker inputs.
#![cfg(test)]
use crate::run_factory as test_worker;
use crate::tables::TestTable;
use instrumentation::Off;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use ryo_operators::prepare::types::LogicalProgram;
use ryo_operators::prepare::types::PreparedOverview;
use ryo_operators::{
    compare::types::ExpressionColumn, compare::types::PlanExpression, compare::types::SourceAlias,
    operands::types::CountMark, operands::types::ProbeMark, operands::types::RowCondition,
    operands::types::SelectItem, operands::types::SelectSource, operands::types::SelectedColumns,
    operands::types::StepInputs, operator_catalog::errors::OperatorFault,
    operator_catalog::types::OperatorCall, operator_catalog::types::ProjectArguments,
    operator_catalog::types::SelectArguments, operator_catalog::types::SetArguments,
    operator_catalog::types::UnionArguments, prepare::interface::PrepareServicePort as _,
    prepare::types::LogicalNode, prepare::types::PlanInput, prepare::types::PlanInputList,
    prepare::types::PreparedProgram, prepare::types::StepScope, run::types::NodeTable,
};
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;

pub(crate) const ORIGINAL: &str = "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/admission_order/test.rs";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Select,
    Project,
    Join,
    Union,
    Intersection,
    Difference,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Supply {
    Present,
    MissingLeft,
    MissingRight,
}

pub(crate) fn call(kind: Kind, invalid: bool) -> OperatorCall {
    let source = |step: usize, word: &str| SelectSource {
        step: step.into(),
        alias: SourceAlias::Written(word.to_owned().into()),
    };
    let col = |alias: &str, name: &str| SelectItem {
        name: alias.to_owned().into(),
        value: PlanExpression::Column(ExpressionColumn {
            alias: SourceAlias::Written(alias.to_owned().into()),
            column: name.to_owned().into(),
        }),
    };
    let name = if invalid { "99" } else { "id" };
    match kind {
        Kind::Project => OperatorCall::Project(ProjectArguments {
            from: 0.into(),
            columns: vec![name.to_owned().into()],
        }),
        Kind::Join | Kind::Select => {
            let mut sources = vec![source(0, "lhs")];
            let mut items = vec![col("lhs", name)];
            if kind == Kind::Join {
                sources.push(source(1, "rhs"));
                items.push(col("rhs", "occurrence"));
            }
            OperatorCall::Select(SelectArguments {
                sources,
                columns: SelectedColumns::Items(items.into()),
                condition: RowCondition::Every,
                probe: ProbeMark::Unmarked,
                count: CountMark::Unmarked,
            })
        }
        Kind::Union => OperatorCall::Union(UnionArguments {
            left: 0.into(),
            right: 1.into(),
            extra: Vec::new(),
        }),
        Kind::Intersection | Kind::Difference => {
            let args = SetArguments {
                left: 0.into(),
                right: 1.into(),
                written_inputs: StepInputs(vec![0.into(), 1.into()]),
            };
            if kind == Kind::Intersection {
                OperatorCall::Intersection(args)
            } else {
                OperatorCall::Difference(args)
            }
        }
    }
}
pub(crate) fn relations(kind: Kind, invalid: bool) -> Vec<Relation> {
    let mut result = vec![Relation::Function];
    if !matches!(kind, Kind::Select | Kind::Project) {
        result.push(if invalid || kind == Kind::Join {
            Relation::Resolves
        } else {
            Relation::Function
        });
    }
    result
}
fn sources(relations: &[Relation]) -> Vec<PlanInput<'static>> {
    relations
        .iter()
        .map(|relation| PlanInput::Relation(u32::from(*relation == Relation::Resolves).into()))
        .collect()
}

pub(crate) fn admit(
    operation: &OperatorCall,
    relations: &[Relation],
    supply: Supply,
    shape: impl Fn(Relation) -> Shape,
) -> Result<PreparedProgram, OperatorFault> {
    let builder = ryo_operators::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    let inputs = sources(relations);
    for (relation, &input) in relations.iter().zip(&inputs) {
        if !matches!(
            (relation, supply),
            (Relation::Function, Supply::MissingLeft) | (Relation::Resolves, Supply::MissingRight)
        ) {
            builder.input(&mut logical, input, shape(*relation));
        }
    }
    let node = builder.node(
        &mut logical,
        LogicalNode {
            call: operation,
            inputs: PlanInputList(&inputs),
            scope: StepScope::PerFile,
        },
    );
    builder.emit(&mut logical, 7.into(), node, 0.into());
    crate::run_factory::planner(
        test_worker::kernels(crate::kernel_fixture::symbols(Off), Off),
        crate::kernel_fixture::symbols(Off),
        crate::run_factory::relation_catalog(Off),
        crate::run_factory::prefix_compiler(crate::kernel_fixture::symbols(Off), Off),
        Off,
    )
    .prepare(
        &logical,
        &[],
        &mut crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default()),
    )
}

pub(crate) fn held_rows(
    kind: Kind,
    shape: impl Fn(Relation) -> Shape,
) -> Result<Vec<Vec<u64>>, OperatorFault> {
    let relations = relations(kind, false);
    let operation = call(kind, false);
    let plan = admit(&operation, &relations, Supply::Present, &shape)?;
    assert!(PreparedOverview::from(&plan).refused.is_empty());
    let shapes = [shape(Relation::Function), shape(Relation::Resolves)];
    let tables = shapes
        .iter()
        .map(|schema| {
            let rows = [1, 2].map(|position| {
                schema
                    .as_ref()
                    .iter()
                    .map(|field| u64::from(field.kind == CellKind::Node) * position)
                    .collect::<Vec<_>>()
            });
            TestTable::from_rows(schema, &rows.each_ref().map(Vec::as_slice))
        })
        .collect();
    let inputs = sources(&relations);
    let mut work = test_worker::restore_graph(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[(&operation, &inputs)],
        &shapes,
        tables,
        Off,
    )?;
    let result = test_worker::execute(&mut work)?;
    match result {
        NodeTable::Materialized(table) => Ok(table.rows_as_words()),
        NodeTable::Empty => Ok(Vec::new()),
        NodeTable::Absent => Err(OperatorFault::NotRun),
    }
}

/// Each original competing failure paired with the source availability which caused it.
pub(crate) const REFUSALS: &[(&str, Kind, Supply)] = &[
    (
        "all_six_schema_first_layout_faults_precede_malformed_physical_populations",
        Kind::Select,
        Supply::Present,
    ),
    (
        "a_projection_layout_fault_precedes_its_malformed_population",
        Kind::Project,
        Supply::Present,
    ),
    (
        "a_join_layout_fault_precedes_its_malformed_populations",
        Kind::Join,
        Supply::Present,
    ),
    (
        "a_union_shape_fault_precedes_its_malformed_populations",
        Kind::Union,
        Supply::Present,
    ),
    (
        "an_intersection_shape_fault_precedes_its_malformed_populations",
        Kind::Intersection,
        Supply::Present,
    ),
    (
        "a_difference_shape_fault_precedes_its_malformed_populations",
        Kind::Difference,
        Supply::Present,
    ),
    (
        "actual_source_availability_faults_precede_local_static_layout",
        Kind::Select,
        Supply::MissingLeft,
    ),
    (
        "a_missing_left_source_precedes_a_projection_layout_fault",
        Kind::Project,
        Supply::MissingLeft,
    ),
    (
        "a_missing_left_source_precedes_a_join_layout_fault",
        Kind::Join,
        Supply::MissingLeft,
    ),
    (
        "a_missing_left_source_precedes_a_union_shape_fault",
        Kind::Union,
        Supply::MissingLeft,
    ),
    (
        "a_missing_left_source_precedes_an_intersection_shape_fault",
        Kind::Intersection,
        Supply::MissingLeft,
    ),
    (
        "a_missing_left_source_precedes_a_difference_shape_fault",
        Kind::Difference,
        Supply::MissingLeft,
    ),
    (
        "a_declared_later_join_source_remains_authoritative",
        Kind::Join,
        Supply::MissingRight,
    ),
    (
        "a_declared_later_union_source_remains_authoritative",
        Kind::Union,
        Supply::MissingRight,
    ),
    (
        "a_declared_later_intersection_source_remains_authoritative",
        Kind::Intersection,
        Supply::MissingRight,
    ),
    (
        "a_declared_later_difference_source_remains_authoritative",
        Kind::Difference,
        Supply::MissingRight,
    ),
];
