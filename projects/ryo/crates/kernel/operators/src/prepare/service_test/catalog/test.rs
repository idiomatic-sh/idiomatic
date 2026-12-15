//! Independent results of the original admission cases and the public rule-fault boundary.
#![cfg(test)]
use crate::test_admission::{Kind, ORIGINAL, REFUSALS, Supply, admit, call, held_rows, relations};
use crate::{self as ops, OperatorCall, OperatorFault, PlanInput, Prepare as _, test_worker};
use instrumentation::Off;
use ryo_relations::{CatalogService, catalog::interface::Catalog as _, catalog::types::Relation};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_table::table::{schema::Shape, types::ShapeColumn};
/// The actual Function and Resolves schema from the same catalog used by the compiler.
fn shape(relation: Relation) -> Shape {
    Shape::from(
        CatalogService
            .columns(relation)
            .iter()
            .zip(CatalogService.kinds(relation))
            .map(|(&column, &kind)| ShapeColumn {
                name: <&str>::from(CatalogService.column_name(column))
                    .to_owned()
                    .into(),
                kind,
            })
            .collect::<Vec<_>>(),
    )
}

#[test]
fn admission_order_refuses() {
    for &(label, kind, supply) in REFUSALS {
        let inputs = relations(kind, true);
        let plan = admit(&call(kind, true), &inputs, supply, shape).unwrap();
        let [fault] = ops::prepare::service::refused(&plan) else {
            panic!("expected one rule refusal for {label}")
        };
        assert_eq!(u32::from(fault.rule), 7);
        let expected = if supply != Supply::Present {
            OperatorFault::MissingInput
        } else if matches!(kind, Kind::Select | Kind::Project | Kind::Join) {
            OperatorFault::NoColumnNamed(Box::new(crate::NoColumnNamedFault {
                name: "99".to_owned().into(),
                shape: shape(Relation::Function),
            }))
        } else {
            OperatorFault::NoColumnNamed(Box::new(crate::NoColumnNamedFault {
                name: "id".to_owned().into(),
                shape: shape(Relation::Resolves),
            }))
        };
        crate::cases::check(ORIGINAL, label, &expected, &fault.fault);
    }
}

#[test]
fn admission_order_succeeds() {
    for (label, kind) in [
        (
            "valid_populations_and_exact_snapshot_identity_are_preserved",
            Kind::Select,
        ),
        ("a_valid_projection_keeps_both_node_rows", Kind::Project),
        ("a_valid_join_pairs_every_row", Kind::Join),
        ("a_valid_union_keeps_both_rows", Kind::Union),
        ("a_valid_intersection_keeps_both_rows", Kind::Intersection),
        (
            "a_valid_difference_of_a_source_with_itself_is_empty",
            Kind::Difference,
        ),
    ] {
        let expected = match kind {
            Kind::Select | Kind::Project => vec![vec![1], vec![2]],
            Kind::Join => vec![vec![1, 1], vec![1, 2], vec![2, 1], vec![2, 2]],
            Kind::Union | Kind::Intersection => vec![vec![1, 0, 0, 0], vec![2, 0, 0, 0]],
            Kind::Difference => vec![],
        };
        crate::cases::check(ORIGINAL, label, &expected, &held_rows(kind, shape).unwrap());
    }
}

#[test]
fn a_refused_population_on_a_valid_plan_reaches_the_worker() {
    let operation = call(Kind::Project, false);
    let mut work = test_worker::restore(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &operation,
        [PlanInput::Relation(0.into())],
        &[shape(Relation::Function)],
        vec![],
        Off,
    )
    .unwrap();
    assert!(matches!(
        test_worker::execute(&mut work),
        Err(OperatorFault::NotRun)
    ));
}

#[test]
fn a_bad_admitted_select_preserves_its_own_step_and_authored_sources_without_any_file() {
    use ops::prepare::service;
    let OperatorCall::Select(mut select) = call(Kind::Select, false) else {
        panic!("expected a select")
    };
    select.sources[0].step = 17.into();
    select.condition = ops::RowCondition::Tested(
        ops::PlanExpression::Call(ops::FunctionCall {
            function: ops::Function::Matches,
            arguments: vec![
                ops::PlanExpression::Column(ops::ExpressionColumn {
                    alias: ops::SourceAlias::Written("lhs".to_owned().into()),
                    column: "name".to_owned().into(),
                }),
                ops::PlanExpression::Literal(ops::PlanConstant::Text("[".to_owned().into())),
            ],
        })
        .into(),
    );
    let mut valid = select.clone();
    valid.condition = ops::RowCondition::Every;
    let good = OperatorCall::Select(valid);
    let bad = OperatorCall::Select(select);
    let mut logical = service::logical_program();
    let relation = PlanInput::Relation(0.into());
    service::input(&mut logical, relation, shape(Relation::Function));
    let relation_input = [relation];
    let good_node = service::node(
        &mut logical,
        ops::LogicalNode {
            call: &good,
            inputs: ops::PlanInputList(&relation_input),
            scope: ops::StepScope::PerFile,
        },
    );
    let bad_node = service::node(
        &mut logical,
        ops::LogicalNode {
            call: &bad,
            inputs: ops::PlanInputList(&relation_input),
            scope: ops::StepScope::PerFile,
        },
    );
    let child_input = [PlanInput::Node(bad_node)];
    let downstream = OperatorCall::Project(ops::ProjectArguments {
        from: 1.into(),
        columns: vec!["lhs".to_owned().into()],
    });
    let child = service::node(
        &mut logical,
        ops::LogicalNode {
            call: &downstream,
            inputs: ops::PlanInputList(&child_input),
            scope: ops::StepScope::PerFile,
        },
    );
    // Both selects declare the same fields. These recipes derive the output shape from the
    // left select alone, even when the author's written input order puts the right side first.
    let union = call(Kind::Union, false);
    let written = ops::SetArguments {
        left: 0.into(),
        right: 1.into(),
        written_inputs: ops::StepInputs(vec![1.into(), 0.into()]),
    };
    let intersection = OperatorCall::Intersection(written.clone());
    let difference = OperatorCall::Difference(written);
    let anti = OperatorCall::Antijoin(ops::AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec![],
        right_on: vec![],
    });
    let good_bad = [PlanInput::Node(good_node), PlanInput::Node(bad_node)];
    let bad_good = [PlanInput::Node(bad_node), PlanInput::Node(good_node)];
    for (index, operation, inputs) in [
        (3, &union, &good_bad),
        (4, &intersection, &bad_good),
        (5, &difference, &bad_good),
        (6, &anti, &good_bad),
        (7, &union, &bad_good),
        (8, &difference, &good_bad),
    ] {
        let output = service::node(
            &mut logical,
            ops::LogicalNode {
                call: operation,
                inputs: ops::PlanInputList(inputs),
                scope: ops::StepScope::PerFile,
            },
        );
        service::emit(&mut logical, index.into(), output, 0.into());
    }
    for (rule, node) in [(0, good_node), (1, bad_node), (2, child)] {
        service::emit(&mut logical, rule.into(), node, 0.into());
    }
    let symbols = ryo_symbols::factory::new(Off);
    let mut words = symbols.layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
    let kernels = test_worker::kernels(symbols.clone(), Off);
    let plan = service::PrepareService::new(kernels, symbols, Off)
        .prepare(&logical, &[], &mut words)
        .unwrap();
    original_rule_faults(&plan);
}

fn original_rule_faults(plan: &ops::PreparedProgram) {
    use ops::prepare::service;
    let refused = service::refused(plan);
    assert_eq!(
        refused
            .iter()
            .map(|rule| u32::from(rule.rule))
            .collect::<Vec<_>>(),
        [7, 8, 1, 2]
    );
    for refusal in refused {
        let OperatorFault::InvalidPattern(detail) = &refusal.fault else {
            panic!("expected the invalid bound regex")
        };
        let (pattern, reason) = (&detail.pattern, &detail.reason);
        assert_eq!(pattern.as_ref(), "[");
        assert!(
            reason.as_ref().ends_with(" in step 1 over [17]"),
            "{reason:?}"
        );
    }
    assert_eq!(service::rule_demands(plan, 0.into()).len(), 1);
}

const LOWERING: &str =
    "crates/ryo/crates/operators/src/domain/physical_plan/service_test/catalog_test.rs";
/// The executor's complete signed set, including the internal base and both joins' shared Select kernel.
const EXECUTABLES: &[&str] = &[
    "antijoin",
    "as-of",
    "axis",
    "base",
    "capture",
    "closure",
    "cycles",
    "difference",
    "extend",
    "fits-rendered",
    "follow",
    "group-count",
    "group-digest",
    "group-max",
    "group-min",
    "group-ordinal",
    "intersection",
    "order",
    "ordered-dfs",
    "ordered-match",
    "prefixes",
    "project",
    "rank",
    "render-syntax",
    "replace",
    "rows",
    "select",
    "source-matches",
    "span-between",
    "span-bounds",
    "subtree-class",
    "union",
    "words",
    "worklist",
];

/// Observe the actual bound calls and the concrete executed kernels in a single genuine recorder.
fn catalog_coverage(
    lower: impl Fn(ops::OperatorName) -> bool,
    execute: impl Fn(ops::OperatorName) -> bool,
) -> (
    std::collections::BTreeSet<String>,
    std::collections::BTreeSet<String>,
) {
    use crate::OperatorCatalog as _;
    let recorder = instrumentation::recording::Recorder::default();
    let catalog = ops::OperatorCatalogService::new(crate::OperatorItems::all(), Off);
    let mut lowered = std::collections::BTreeSet::new();
    for call in crate::test_operations::calls() {
        let name = catalog.name(&call);
        if !lower(name) {
            continue;
        }
        let mut work = crate::test_operations::workload(name, 4, recorder.clone())
            .expect("registered operation binds");
        let bound = catalog.name(ops::prepare::service::call(&work.plan, work.node));
        assert_eq!(name, bound);
        assert_eq!(
            matches!(
                ops::prepare::service::select_arguments(&work.plan, work.node),
                ops::prepare::types::SelectCall::Select(_)
            ),
            bound == ops::OperatorName::Select
        );
        assert!(lowered.insert(<&str>::from(catalog.word(bound)).to_owned()));
        if execute(name) {
            let _table = test_worker::execute(&mut work).unwrap();
        }
    }
    let log = recorder.snapshot().unwrap();
    let reached = log
        .threads
        .values()
        .flat_map(|thread| &thread.points)
        .filter(|(_, point)| point.calls > 0)
        .filter_map(|(point, _)| point.strip_prefix("operators.kernel.").map(str::to_owned))
        .filter(|point: &String| !point.contains('.'))
        .collect();
    (lowered, reached)
}

#[test]
fn succeeds() {
    let (lowered, reached) = catalog_coverage(|_| true, |_| true);
    let expected = EXECUTABLES
        .iter()
        .copied()
        .collect::<std::collections::BTreeSet<_>>();
    for (label, observed) in [
        ("every_kind_lowers_once", lowered),
        ("every_kernel_is_reached", reached),
    ] {
        let actual = observed
            .iter()
            .map(String::as_str)
            .collect::<std::collections::BTreeSet<_>>();
        crate::cases::check(LOWERING, label, &expected, &actual);
    }
}

#[test]
fn refuses() {
    // Omit an actual lowering and, separately, one real execution. Keep every other call live.
    let (lowered, _) = catalog_coverage(|name| name != ops::OperatorName::Extend, |_| true);
    let (_, reached) = catalog_coverage(|_| true, |name| name != ops::OperatorName::GroupCount);
    for (label, missing, observed) in [
        (
            "a_kind_left_unlowered_fails_every_kind_lowers_once",
            "extend",
            lowered,
        ),
        (
            "a_kernel_no_lowering_runs_fails_every_kernel_is_reached",
            "group-count",
            reached,
        ),
    ] {
        let absent = EXECUTABLES
            .iter()
            .copied()
            .filter(|name| !observed.contains(*name))
            .collect::<Vec<_>>();
        crate::cases::check(LOWERING, label, &vec![missing], &absent);
    }
}
