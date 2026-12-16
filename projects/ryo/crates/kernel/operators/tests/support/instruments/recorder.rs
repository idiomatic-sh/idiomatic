//! Check the observable points reached by real public worker and binding calls.
use crate::tables::TestTable;
use crate::{builder, operations};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ops::compare::types::Function;
use ryo_operators as ops;
use ryo_operators::file_run::{factory as file_run, interface::FileRunServicePort as _};
use ryo_operators::operator_catalog::concepts::operator_bindings;
use ryo_operators::{
    compare::interface::CompareServicePort as _, operator_catalog::errors::OperatorFault,
    operator_catalog::interface::OperatorCatalogServicePort as _,
    operator_catalog::types::OperatorCall, operator_catalog::types::ProjectArguments,
    prepare::types::PlanInput, run::types::NodeTable, scalar_selection,
};
use ryo_replay::{Capture, Suite};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Exercise every typed worker call and require its own preparation and execution points.
pub(crate) fn operations_observed() {
    let catalog = ops::operator_catalog::factory::new(operator_bindings::factory::new(Off), Off);
    let mut visited = BTreeSet::new();
    for call in operations::calls() {
        let kind = catalog.name(&call);
        let word = <&str>::from(catalog.word(kind));
        let kit = Recorder::default();
        let mut worker = operations::workload(kind, 4, kit.clone()).expect("fixture binds");
        let result = builder::execute(&mut worker).expect("fixture executes");
        assert!(!matches!(result, NodeTable::Absent), "{word}");
        let snapshot = kit.snapshot().expect("worker closed its spans");
        let points = &snapshot.threads[&std::thread::current().id()].points;
        for phase in ["prepare", "kernel"] {
            let point = format!("operators.{phase}.{word}");
            assert_eq!(
                points.get(point.as_str()).map(|data| data.calls),
                Some(
                    if phase == "prepare"
                        && matches!(
                            kind,
                            ops::operator_catalog::types::OperatorName::Replace
                                | ops::operator_catalog::types::OperatorName::SourceMatches
                        )
                    {
                        2
                    } else {
                        1
                    }
                ),
                "{point}"
            );
        }
        let module = word.replace('-', "_");
        let method = match word {
            "antijoin" => "run_with_context",
            "project" => "project",
            "union" => "union_many",
            _ => "run",
        };
        let point = format!(
            "ryo_operators::operator_catalog::collections::operators::{module}::item::{method}"
        );
        assert_eq!(
            points.get(point.as_str()).map(|data| data.calls),
            Some(1),
            "{point}"
        );
        assert!(visited.insert(kind), "{word}");
    }
    let mut expected = catalog.operators().iter().copied().collect::<BTreeSet<_>>();
    assert!(expected.remove(&ops::operator_catalog::types::OperatorName::Join));
    assert!(expected.insert(ops::operator_catalog::types::OperatorName::Base));
    assert_eq!(visited, expected);
}

/// Authored scalar identities, public names and admissibility for comparison.
pub(crate) const SCALARS: [(Function, &str, bool); 14] = [
    (Function::Camel, "camel", false),
    (Function::Concat, "concat", false),
    (Function::EndsWith, "ends_with", true),
    (Function::FloatTextGreaterOrEqual, "float_text_gte", true),
    (Function::GlobAny, "glob_any", true),
    (Function::IntegerSuccessor, "integer_successor", true),
    (Function::Kebab, "kebab", false),
    (Function::Lower, "lower", false),
    (Function::Matches, "matches", true),
    (Function::NaturalLess, "natural_lt", true),
    (Function::NumericGreaterOrEqual, "numeric_gte", true),
    (Function::Pascal, "pascal", false),
    (Function::Snake, "snake", false),
    (Function::StartsWith, "starts_with", true),
];

/// Bind each scalar through the real operation and check its declared response.
pub(crate) fn bindings_observed() {
    let kit = Recorder::default();
    let service = ryo_operators::compare::factory::new(
        builder::evaluation(scalar_selection::factory::new(kit.clone()), &kit),
        kit.clone(),
    );
    let mut expected = BTreeSet::new();
    for (function, word, predicate) in SCALARS {
        let answer = service.bind(function, b"2".as_slice().into());
        if predicate {
            assert!(answer.is_ok(), "{word}");
            assert!(expected.insert(format!(
                "ryo_operators::compare::collections::functions::{word}::item::bind"
            )));
        } else {
            assert!(matches!(answer, Err(OperatorFault::WrongTest)), "{word}");
        }
        assert!(expected.insert(format!("operators.compare.bind.{word}")));
    }
    assert!(expected.insert(
        "ryo_operators::compare::concepts::glob_matching::service::compile_globs".to_owned()
    ));
    let snapshot = kit.snapshot().expect("binding spans closed");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(
        points.keys().copied().collect::<Vec<_>>(),
        expected.iter().map(String::as_str).collect::<Vec<_>>()
    );
    assert!(points.values().all(|point| point.calls == 1));
}

/// Both the bench and contract tests must expose the historical profile selector.
#[test]
fn function_file_is_registered_and_runs_by_name() {
    let mut output = Vec::new();
    let mut suite =
        Suite::from_args(["--case", "function-file", "--samples", "1"], &mut output).unwrap();
    crate::function_file::register(&mut suite).unwrap();
    suite
        .finish()
        .expect("profile selector must match the registered case");
    let report = String::from_utf8(output).unwrap();
    assert_eq!(
        report
            .lines()
            .filter(|line| line.starts_with("REPLAY\tfunction-file\t"))
            .count(),
        1
    );
}

/// Compare the complete request-specific recording, including zero-count stop outcomes.
#[test]
fn original_function_file_points() {
    assert_eq!(
        include_str!("../../fixtures/profile/inventory")
            .lines()
            .collect::<Vec<_>>(),
        ["function-file"]
    );
    let directory =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/profile/function-file");
    let capture = Capture::load(&Capture::manifest(&directory))
        .expect("signed original query, source and point expectations");
    assert_eq!(
        capture
            .operation_count(ryo_replay::OperationId::new("function-file"))
            .unwrap(),
        1
    );
    let run = |answer: Result<NodeTable<TestTable>, OperatorFault>| {
        let NodeTable::Materialized(table) = answer.unwrap() else {
            panic!("original projection returns one file")
        };
        assert!(table.names().eq(["f"]));
        assert_eq!(table.rows_as_words(), [vec![0]]);
    };
    let text = capture.file("files/function/input.rs").unwrap();
    let facts = || crate::function_file::decode(text).unwrap();
    run(crate::function_file::execute(facts(), Off));
    let kit = Recorder::default();
    run(crate::function_file::execute(facts(), kit.clone()));
    let captured = kit.snapshot().expect("all service spans closed");
    let points = &captured.threads[&std::thread::current().id()].points;
    let names = include_str!("../../fixtures/profile/function-file/points");
    assert_eq!(
        points.keys().copied().collect::<Vec<_>>(),
        names
            .lines()
            .chain([
                "operators.stop.bind",
                "operators.stop.policy",
                "operators.worker.run",
                "ryo_operators::active_kernel::service::kernel",
                "ryo_operators::compare::concepts::binding::service::bind_select_step",
                "ryo_operators::kernels::concepts::flat_eval::service::compile_projections",
                "ryo_operators::kernels::concepts::kernel_execution::service::execute",
                "ryo_operators::kernels::concepts::select::service::build_selection",
                "ryo_operators::kernels::concepts::select_uniqueness::service::select_multiplicity",
                "ryo_operators::kernels::concepts::selection_paths::service::run_select_pair",
                "ryo_operators::kernels::concepts::selection_scan::service::scan",
                "ryo_operators::operator_catalog::collections::operators::select::item::run",
                "ryo_operators::operator_catalog::concepts::candidate_cursor::service::open",
                "ryo_operators::operator_catalog::concepts::select_execution::service::plan_candidates",
                "ryo_operators::prepare::concepts::demands::service::collect_demands",
                "ryo_operators::prepare::concepts::graph_binding::service::build_graph",
                "ryo_operators::prepare::concepts::prefix::service::compile_program",
                "ryo_operators::prepare::concepts::stop_meta::service::populate_stop_metadata",
                "ryo_operators::prepare::concepts::subgraph::service::precompute_partition_subgraphs",
                "ryo_operators::run::concepts::inputs::service::resolve_input",
                "ryo_operators::run::concepts::native_keyed::service::select_bucket",
                "ryo_operators::run::concepts::writers::service::finish_lazy",
                "ryo_operators::run::service::install",
                "ryo_operators::worker::service::prefix",
            ])
            .collect::<Vec<_>>()
    );
    assert_eq!(points["operators.stop.bind"].calls, 1);
    assert_eq!(points["operators.stop.policy"].calls, 1);
    assert_eq!(points["operators.worker.run"].calls, 1);
    assert_eq!(points["ryo_operators::worker::service::prefix"].calls, 1);
    let active = &points["ryo_operators::active_kernel::service::kernel"];
    assert_eq!(active.calls, 1);
    assert_eq!(active.outcomes["Succeeded"], 1);
    let pair =
        &points["ryo_operators::kernels::concepts::selection_paths::service::run_select_pair"];
    assert_eq!(pair.calls, 1);
    assert_eq!(pair.outcomes["Succeeded"], 1);
    let scan = &points["ryo_operators::kernels::concepts::selection_scan::service::scan"];
    assert_eq!(scan.calls, 1);
    assert_eq!(scan.outcomes["Succeeded"], 1);
    let stops: BTreeMap<String, u64> = serde_json::from_str(include_str!(
        "../../fixtures/profile/function-file/stops.capture"
    ))
    .unwrap();
    for (outcome, count) in stops {
        assert_eq!(
            points["operators.stop"]
                .outcomes
                .get(outcome.as_str())
                .copied()
                .unwrap_or_default(),
            count
        );
    }
    assert_eq!(points["operators.kernel.select"].counts["rows_in"], 4);
    assert_eq!(points["operators.kernel.select"].counts["rows_out"], 1);
}

/// A downstream projection can stop after the already evaluated upstream input yielded no rows.
pub(crate) fn empty_observed() {
    let shape = operations::schema();
    let call = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec!["node".to_owned().into()],
    });
    let kit = Recorder::default();
    let mut worker = builder::restore_graph(
        builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[
            (&call, &[PlanInput::Relation(0.into())]),
            (&call, &[PlanInput::Node(0.into())]),
        ],
        std::slice::from_ref(&shape),
        vec![TestTable::from_rows(&shape, &[])],
        kit.clone(),
    )
    .expect("both projections bind");
    assert!(matches!(
        builder::at(&mut worker, 0.into()).unwrap(),
        NodeTable::Empty
    ));
    let first = kit.snapshot().expect("producer span closed");
    let producer = &first.threads[&std::thread::current().id()].points["operators.stop"];
    assert_eq!(producer.calls, 1);
    assert_eq!(producer.outcomes.get("Proceed"), Some(&1));
    assert!(!producer.outcomes.contains_key("Empty"));
    let answer = file_run::new(&mut worker.worker, &mut worker.input, &mut worker.context)
        .stopped(&worker.plan, worker.node);
    assert_eq!(answer, ops::stops::types::StopAnswer::Empty);
    let capture = kit.snapshot().expect("stop span closed");
    let stop = &capture.threads[&std::thread::current().id()].points["operators.stop"];
    assert_eq!(stop.calls, 2);
    assert_eq!(stop.outcomes.get("Empty"), Some(&1));
    assert_eq!(stop.outcomes.get("Proceed"), Some(&1));
}
