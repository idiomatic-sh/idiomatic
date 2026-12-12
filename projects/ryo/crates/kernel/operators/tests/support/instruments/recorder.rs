//! Check the observable points reached by real public worker and binding calls.
use crate::{builder, operations, tables::TestTable};
use instrumentation::{Instruments, Off, recording::Recorder};
use ryo_operators::{self as ops, Compare as _, OperatorCatalog as _};
use ryo_symbols::Intern as _;
use ryo_table::{CellKind, Shape, ShapeColumn};
use std::collections::BTreeSet;

/// Exercise every typed worker call and require its own preparation and execution points.
pub(crate) fn operations_observed() {
    let catalog = ops::OperatorCatalogService::new(Off);
    let mut visited = BTreeSet::new();
    for call in operations::calls() {
        let kind = catalog.name(&call);
        let word = <&str>::from(catalog.word(kind));
        let kit = Recorder::default();
        let mut worker = operations::workload(kind, 4, kit.clone()).expect("fixture binds");
        let result = builder::execute(&mut worker).expect("fixture executes");
        assert!(!matches!(result, ops::NodeTable::Absent), "{word}");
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
                            ops::OperatorName::Replace | ops::OperatorName::SourceMatches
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
    assert!(expected.remove(&ops::OperatorName::Join));
    assert!(expected.insert(ops::OperatorName::Base));
    assert_eq!(visited, expected);
}

/// Bind each scalar through the real operation and check its declared response.
pub(crate) fn bindings_observed() {
    use ops::Function;
    let kit = Recorder::default();
    let service = ops::CompareService::new(kit.clone());
    let mut expected = BTreeSet::new();
    for (function, word, predicate) in [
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
    ] {
        let answer = service.bind(function, b"2".as_slice().into());
        if predicate {
            assert!(answer.is_ok(), "{word}");
            assert!(expected.insert(format!(
                "ryo_operators::compare::collections::functions::{word}::item::bind"
            )));
        } else {
            assert!(
                matches!(answer, Err(ops::OperatorFault::WrongTest)),
                "{word}"
            );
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

/// Physical Select corresponding to build 139's four Function rows from one source file.
fn function_file(kit: &impl Instruments) {
    // build 139's Function fixture records node, name, file and span for all four rows.
    let shape = Shape::from(
        [
            ("id", CellKind::Node),
            ("name", CellKind::Symbol),
            ("file", CellKind::File),
            ("span", CellKind::Span),
        ]
        .map(|(name, kind)| ShapeColumn {
            name: name.to_owned().into(),
            kind,
        })
        .to_vec(),
    );
    let text = include_bytes!("../../fixtures/profile/function-file/files/function/input.rs");
    let lines = text
        .split_inclusive(|byte| *byte == b'\n')
        .collect::<Vec<_>>();
    let absolute = |line: usize, column: usize| -> u64 {
        (lines[..line - 1]
            .iter()
            .map(|line| line.len())
            .sum::<usize>()
            + column
            - 1)
        .try_into()
        .unwrap()
    };
    let mut symbols =
        ryo_symbols::intern::service::layer(&ryo_symbols::FrozenDictionary::default());
    let rows = [
        (1, "outer", 1, 1, 29),
        (14, "inner", 1, 14, 27),
        (30, "run", 3, 1, 12),
        (44, "run", 5, 1, 12),
    ]
    .map(|(node, name, line, start, end)| {
        [
            node,
            u64::from(u32::from(symbols.intern(name.as_bytes().into()))),
            0,
            (absolute(line, start) << u32::BITS) | absolute(line, end),
        ]
    });
    let source = TestTable::from_rows(&shape, &rows.each_ref().map(<[_; 4]>::as_slice));
    let call = ops::OperatorCall::Select(ops::SelectArguments {
        sources: vec![ops::SelectSource {
            step: 0.into(),
            alias: ops::SourceAlias::Unwritten,
        }],
        columns: ops::SelectedColumns::Items(
            vec![ops::SelectItem {
                name: "f".to_owned().into(),
                value: ops::PlanExpression::Column(ops::ExpressionColumn {
                    column: "file".to_owned().into(),
                    alias: ops::SourceAlias::Unwritten,
                }),
            }]
            .into(),
        ),
        condition: ops::RowCondition::Every,
        count: ops::CountMark::Unmarked,
        probe: ops::ProbeMark::Unmarked,
    });
    let mut worker = builder::using_dictionary(
        &[(&call, &[ops::PlanInput::Relation(0.into())])],
        &[shape],
        vec![source],
        kit.clone(),
        symbols,
    )
    .expect("original projection binds");
    let ops::NodeTable::Materialized(table) =
        builder::execute(&mut worker).expect("original projection executes")
    else {
        panic!("original projection returns one file")
    };
    assert!(table.names().eq(["f"]));
    assert_eq!(table.rows_as_words(), [vec![0]]);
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
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/profile/function-file");
    let capture = ryo_replay::Capture::load(&ryo_replay::Capture::manifest(&directory))
        .expect("signed original query, source and point expectations");
    assert_eq!(
        capture
            .operation_count(ryo_replay::OperationId::new("function-file"))
            .unwrap(),
        1
    );
    function_file(&Off);
    let kit = Recorder::default();
    function_file(&kit);
    let captured = kit.snapshot().expect("all service spans closed");
    let points = &captured.threads[&std::thread::current().id()].points;
    let names = include_str!("../../fixtures/profile/function-file/points");
    assert_eq!(
        points.keys().copied().collect::<Vec<_>>(),
        names
            .lines()
            .chain([
                "ryo_operators::compare::concepts::binding::service::bind_select_step",
                "ryo_operators::kernels::concepts::flat_eval::service::compile_projections",
                "ryo_operators::kernels::concepts::select::service::build_selection",
                "ryo_operators::kernels::concepts::select_uniqueness::service::select_multiplicity",
                "ryo_operators::kernels::service::kernel",
                "ryo_operators::operator_catalog::collections::operators::select::item::run",
                "ryo_operators::operator_catalog::concepts::select_execution::service::plan_candidates",
                "ryo_operators::prepare::concepts::binding::service::build_graph",
                "ryo_operators::prepare::concepts::demands::service::collect_demands",
                "ryo_operators::prepare::concepts::stop_meta::service::populate_stop_metadata",
                "ryo_operators::prepare::concepts::subgraph::service::precompute_partition_subgraphs",
                "ryo_operators::run::concepts::inputs::service::resolve_input",
                "ryo_operators::run::concepts::writers::service::finish_lazy",
                "ryo_operators::run::service::install",
            ])
            .collect::<Vec<_>>()
    );
    let stops: std::collections::BTreeMap<String, u64> = serde_json::from_str(include_str!(
        "../../fixtures/profile/function-file/stops.json"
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
    use ops::Stops as _;
    let shape = operations::schema();
    let call = ops::OperatorCall::Project(ops::ProjectArguments {
        from: 0.into(),
        columns: vec!["node".to_owned().into()],
    });
    let kit = Recorder::default();
    let mut worker = builder::restore_graph(
        &[
            (&call, &[ops::PlanInput::Relation(0.into())]),
            (&call, &[ops::PlanInput::Node(0.into())]),
        ],
        std::slice::from_ref(&shape),
        vec![TestTable::from_rows(&shape, &[])],
        Off,
    )
    .expect("both projections bind");
    assert!(matches!(
        builder::at(&mut worker, 0.into()).unwrap(),
        ops::NodeTable::Empty
    ));
    let service = ops::StopsService::new(kit.clone());
    let answer = service.stopped(
        &worker.plan,
        worker.node,
        &mut worker.worker,
        &mut worker.input,
        &mut worker.context,
    );
    assert_eq!(answer, ops::StopAnswer::Empty);
    let capture = kit.snapshot().expect("stop span closed");
    let stop = &capture.threads[&std::thread::current().id()].points["operators.stop"];
    assert_eq!(stop.calls, 1);
    assert_eq!(stop.outcomes.get("Empty"), Some(&1));
    assert!(!stop.outcomes.contains_key("Proceed"));
}
