//! Verify select kernel execution on worker buffers.
use super::interface::SelectionAccessServicePort;
use super::types::{AccessPath, CandidateSource, PredicateAdmission};
use crate::compare::types::Comparator;
use crate::compare::types::Scalar;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::kernels::concepts::select_uniqueness::interface::SelectUniquenessServicePort;
use crate::kernels::concepts::select_uniqueness::types::ProjectionFacts;
use crate::kernels::concepts::select_uniqueness::types::RowDelivery;
use crate::kernels::concepts::selection_compiler::interface::SelectionCompilerServicePort as _;
use crate::kernels::concepts::selection_compiler::types::{
    BoundProjectionValues, DeferredAdmission, SelectionTarget,
};
use crate::kernels::types::SelectionPolicies;
use crate::operands::types::{
    CountMark, ProbeMark, RowCondition, SelectItem, SelectSource, SelectedColumns,
};
use crate::operator_catalog::collections::operators::select::types::{Candidates, Multiplicity};
use crate::operator_catalog::types::SelectArguments;
use crate::{
    compare::types::ExpressionColumn, compare::types::PlanExpression, compare::types::SourceAlias,
    operator_catalog::errors::OperatorFault, operator_catalog::types::OperatorCall,
    operator_catalog::types::OperatorName, prepare::types::PlanInput, prepare::types::TreeForm,
    prepare::types::TreeInput, run::types::NodeTable, test_operations, test_worker,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use std::ops::Index;

#[test]
fn runs_select_kernel_end_to_end() {
    let mut work =
        test_operations::workload(OperatorName::Select, 4, Off).expect("select workload builds");
    let output = test_worker::execute(&mut work).expect("select executes");
    assert!(matches!(output, NodeTable::Materialized(_)));
}

#[test]
fn single_source_projection_skips_distinct_when_retaining_elements_id() {
    let elem_shape = Shape::from(vec![
        ShapeColumn {
            name: "id".to_owned().into(),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: "kind".to_owned().into(),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: "text".to_owned().into(),
            kind: CellKind::Symbol,
        },
    ]);
    let select_cols = |cols: &[&str]| {
        OperatorCall::Select(SelectArguments {
            sources: vec![SelectSource {
                step: 0.into(),
                alias: SourceAlias::Unwritten,
            }],
            columns: SelectedColumns::Items(
                cols.iter()
                    .map(|name| SelectItem {
                        name: (*name).to_owned().into(),
                        value: PlanExpression::Column(ExpressionColumn {
                            alias: SourceAlias::Unwritten,
                            column: (*name).to_owned().into(),
                        }),
                    })
                    .collect::<Vec<_>>()
                    .into(),
            ),
            condition: RowCondition::Every,
            probe: ProbeMark::Unmarked,
            count: CountMark::Unmarked,
        })
    };
    let base_call = OperatorCall::Base(0.into());
    let keep_id = select_cols(&["id", "kind"]);
    let chain_id = select_cols(&["id"]);
    let drop_id = select_cols(&["kind"]);
    let tree_cols = [0.into(), 1.into(), 2.into()];
    let work = test_worker::restore_graph(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[
            (
                &base_call,
                &[PlanInput::Tree(TreeInput {
                    catalog: Relation::SyntaxTree,
                    form: TreeForm::Elements,
                    relation: 0.into(),
                    slot: 0.into(),
                    columns: &tree_cols,
                })],
            ),
            (&keep_id, &[PlanInput::Node(0.into())]),
            (&chain_id, &[PlanInput::Node(1.into())]),
            (&drop_id, &[PlanInput::Node(0.into())]),
        ],
        &[elem_shape],
        Vec::new(),
        Off,
    )
    .expect("graph binds");

    let multiplicity_of = |id: u32| {
        let bound = Index::index(work.plan.as_ref(), id.into());
        let step = bound.binding.as_ref().expect("bound select");
        let BoundOperation::Select(sel) = &step.as_ref().0.data else {
            panic!("expected select binding");
        };
        sel.multiplicity
    };
    assert_eq!(multiplicity_of(1), Multiplicity::All);
    assert_eq!(multiplicity_of(2), Multiplicity::All);
    assert_eq!(multiplicity_of(3), Multiplicity::Distinct);
}

#[test]
fn build_selection_preserves_deferred_fault_and_records_both_decisions() {
    let work = test_operations::workload(OperatorName::Select, 1, Off).unwrap();
    let bound = Index::index(work.plan.as_ref(), work.node);
    let kit = Recorder::default();
    let kernels = crate::kernels::concepts::recipe_binding::service_test::worker(
        crate::kernel_fixture::symbols(Off),
        kit.clone(),
    );
    let symbols = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    for fault in [None, Some(Box::new(OperatorFault::SourceNotText))] {
        let result = kernels.build_selection(
            SelectionTarget {
                program: &work.plan,
                node: work.node,
            },
            &[&bound.source_shapes[0]],
            Scalar::Value(CellKind::Flag, 1.into()),
            BoundProjectionValues(vec![Scalar::Column(0.into(), 0.into(), CellKind::Node)]),
            fault
                .clone()
                .map_or(DeferredAdmission::Admitted, DeferredAdmission::Deferred),
            &symbols,
        );
        assert_eq!(result.admission, fault);
        assert!(matches!(result.candidates, Candidates::All));
        assert!(matches!(
            result.values.as_slice(),
            [Scalar::Column(_, _, CellKind::Node)]
        ));
    }
    let snapshot = kit.snapshot().expect("planner spans closed");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points.len(), 3);
    let build =
        &points["ryo_operators::kernels::concepts::selection_access::service::build_selection"];
    assert_eq!(build.calls, 2);
    assert_eq!(build.outcomes["Admitted"], 1);
    assert_eq!(build.outcomes["Deferred"], 1);
    assert_eq!(
        points["ryo_operators::kernels::concepts::select_uniqueness::service::select_multiplicity"]
            .calls,
        2
    );
    assert_eq!(points["ryo_operators::operator_catalog::concepts::select_execution::service::plan_candidates"].calls,2);
}

#[test]
fn selection_only_probes_an_available_index() {
    check(&super::factory::new(Off));
}

fn check(service: &impl SelectionAccessServicePort) {
    assert_eq!(
        service.build_selection(CandidateSource::Scan, PredicateAdmission::Admitted),
        AccessPath::Scan
    );
    assert_eq!(
        service.build_selection(
            CandidateSource::Literal {
                column: 0.into(),
                key: 1.into()
            },
            PredicateAdmission::Deferred
        ),
        AccessPath::Probe
    );
}

/// A custom planner can decline an available probe without changing deduplication.
#[derive(Clone)]
struct ScanOnly;
impl SelectionAccessServicePort for ScanOnly {
    fn build_selection(
        &self,
        source: CandidateSource,
        admission: PredicateAdmission,
    ) -> AccessPath {
        assert!(matches!(source, CandidateSource::Literal { .. }));
        assert_eq!(admission, PredicateAdmission::Admitted);
        AccessPath::Scan
    }
}

#[derive(Clone)]
struct Deduplicate;
impl SelectUniquenessServicePort for Deduplicate {
    fn select_multiplicity(&self, facts: ProjectionFacts) -> RowDelivery {
        assert_eq!(facts, ProjectionFacts::Preserve);
        RowDelivery::Distinct
    }
}

#[test]
fn the_worker_accepts_independent_candidate_and_duplicate_policies() {
    let work = test_operations::workload(OperatorName::Select, 1, Off).unwrap();
    let node = Index::index(work.plan.as_ref(), work.node);
    let kernel_words = crate::kernel_fixture::symbols(Off);
    let candidate_kit = Recorder::default();
    let planner = crate::kernels::concepts::recipe_binding::service_test::selected(
        kernel_words,
        Off,
        SelectionPolicies {
            planner: crate::operator_catalog::concepts::select_execution::factory::new(
                candidate_kit.clone(),
            ),
            access: ScanOnly,
        },
        Deduplicate,
    );
    let condition = || {
        Scalar::Compare(
            Comparator::Equal,
            Box::new(Scalar::Column(0.into(), 0.into(), CellKind::Node)),
            Box::new(Scalar::Value(CellKind::Node, 1.into())),
        )
    };
    let source = [&node.source_shapes[0]];
    let symbols = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    let baseline = crate::kernels::concepts::recipe_binding::service_test::worker(
        crate::kernel_fixture::symbols(Off),
        Off,
    )
    .build_selection(
        SelectionTarget {
            program: &work.plan,
            node: work.node,
        },
        &source,
        condition(),
        BoundProjectionValues(vec![Scalar::Value(CellKind::Flag, 1.into())]),
        DeferredAdmission::Admitted,
        &symbols,
    );
    assert!(matches!(baseline.candidates, Candidates::Literal { .. }));
    assert_eq!(baseline.multiplicity, Multiplicity::All);
    let custom = planner.build_selection(
        SelectionTarget {
            program: &work.plan,
            node: work.node,
        },
        &source,
        condition(),
        BoundProjectionValues(vec![Scalar::Value(CellKind::Flag, 1.into())]),
        DeferredAdmission::Admitted,
        &symbols,
    );
    assert!(matches!(custom.candidates, Candidates::All));
    assert_eq!(custom.multiplicity, Multiplicity::Distinct);
    let snapshot = candidate_kit.snapshot().expect("candidate plan closed");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["ryo_operators::operator_catalog::concepts::select_execution::service::plan_candidates"].outcomes["Literal"], 1);
}
