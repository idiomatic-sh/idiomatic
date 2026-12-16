//! The original request's finite literals under the signed shared-owner and per-worker lifetime.
#![cfg(test)]
use super::super::worker::test;
use crate::compare::interface::CompareServicePort as _;
use crate::compare::types::ExpressionColumn;
use crate::compare::types::Function;
use crate::compare::types::FunctionCall;
use crate::compare::types::FunctionItems;
use crate::compare::types::PlanConstant;
use crate::compare::types::PlanExpression;
use crate::compare::types::PredicateOutcome;
use crate::compare::types::SourceAlias;
use crate::file_resources::interface::FileResourcesServicePort as _;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::operands::types::CountMark;
use crate::operands::types::Direction;
use crate::operands::types::ExistsMark;
use crate::operands::types::ProbeMark;
use crate::operands::types::RowCondition;
use crate::operands::types::SelectSource;
use crate::operands::types::SelectedColumns;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::AxisArguments;
use crate::operator_catalog::types::OperatorCall;
use crate::operator_catalog::types::ReplaceArguments;
use crate::operator_catalog::types::SelectArguments;
use crate::prepare::types::PlanInput;
use crate::run::concepts::file_run::{factory as file_run, interface::FileRunServicePort as _};
use crate::run::interface::RunServicePort as _;
use crate::run::types::NodeTable;
use crate::test_tables::TestTable;
use crate::test_worker;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use std::sync::Arc;

const PREPARED: &str =
    "crates/ryo/crates/operators/src/domain/patterns/types/prepared/value_test.rs";

#[test]
fn joined_filter_keeps_its_owner_pattern_before_workers_start() {
    let mut work = test::prepared_select(&["αα", "ordinary"], "α+", Function::Matches, true);
    assert!(work.plan.as_ref().nodes[0].binding.is_some());
    assert!(work.worker.frame().scratch.steps.is_empty());
    let id = u64::from(u32::from(work.context.intern_word("αα".as_bytes().into())));
    let rows = test::kept(&mut work);
    crate::cases::check(
        PREPARED,
        "join_literals_are_declared_before_any_worker",
        &vec![vec![1, id]],
        &rows,
    );
}

#[test]
fn replacement_owns_the_compiled_pattern_before_workers_start() {
    let (words, ids) = test::dictionary(&["αα", "unchanged"]);
    let shape = Shape::from(vec![ShapeColumn {
        name: "text".to_owned().into(),
        kind: CellKind::Symbol,
    }]);
    let input = TestTable::from_rows(&shape, &[&[ids[0]], &[ids[1]]]);
    let call = OperatorCall::Replace(ReplaceArguments {
        from: 0.into(),
        text: "text".to_owned().into(),
        pattern: "α+".to_owned().into(),
        replacement: "$1".to_owned().into(),
        output: "out".to_owned().into(),
    });
    let mut work = test_worker::using_dictionary(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[(&call, &[PlanInput::Relation(0.into())])],
        &[shape],
        vec![input],
        Off,
        words,
    )
    .expect("valid replacement");
    let bound = work.plan.as_ref().nodes[0]
        .binding
        .as_ref()
        .expect("owner bound before the first worker");
    let BoundOperation::Pattern(Ok(pattern)) = &bound.as_ref().as_ref().data else {
        panic!("expected replacement pattern")
    };
    assert!(pattern.is_match("αα".as_bytes()));
    assert!(work.worker.frame().scratch.steps.is_empty());
    let literal_replacement =
        u64::from(u32::from(work.context.intern_word(b"$1".as_slice().into())));
    let rows = test::kept(&mut work);
    crate::cases::check(
        PREPARED,
        "replace_literals_are_declared_before_any_worker",
        &vec![vec![ids[0], literal_replacement], vec![ids[1], ids[1]]],
        &rows,
    );
}

#[test]
fn bad_shared_pattern_is_reported_only_by_workers_that_reach_it() {
    let mut unreached = test::prepared_select(&[], "[", Function::Matches, false);
    assert!(matches!(
        test_worker::execute(&mut unreached),
        Ok(NodeTable::Empty)
    ));
    let mut work = test::prepared_select(&["1"], "[", Function::Matches, false);
    let recipe = work.plan.as_ref().nodes[0]
        .binding
        .clone()
        .expect("prepared once");
    assert!(work.worker.frame().scratch.steps.is_empty());
    for _file in 0_u8..2 {
        let error = test_worker::execute(&mut work).expect_err("invalid reached regex");
        let OperatorFault::InvalidPattern(detail) = error else {
            panic!("invalid regex fault")
        };
        let (pattern, reason) = (detail.pattern, detail.reason);
        assert_eq!(pattern.as_ref(), "[");
        assert!(reason.as_ref().contains("unclosed character class"));
        work.worker.ended();
    }
    crate::cases::check(
        PREPARED,
        "invalid_literals_stay_lazy_and_fail_once_on_demand",
        &true,
        &Arc::ptr_eq(
            &recipe,
            work.plan.as_ref().nodes[0]
                .binding
                .as_ref()
                .expect("retained refusal"),
        ),
    );
}

#[test]
fn regex_and_glob_bindings_repeat_across_files_and_remain_separate() {
    let build = |function: Function, pattern: &str| {
        let (words, ids) = test::dictionary(&["é\u{2003}雪", "a.rs"]);
        let base = ryo_symbols::factory::new(Off).freeze(words);
        let layered = ryo_symbols::factory::new(Off).layer(&base);
        let shape = Shape::from(vec![ShapeColumn {
            name: String::from("text").into(),
            kind: CellKind::Symbol,
        }]);
        let rows = ids.iter().map(std::slice::from_ref).collect::<Vec<_>>();
        let table = TestTable::from_rows(&shape, &rows);
        let call = OperatorCall::Select(SelectArguments {
            sources: vec![SelectSource {
                alias: SourceAlias::Unwritten,
                step: 0.into(),
            }],
            columns: SelectedColumns::All,
            condition: RowCondition::Tested(
                PlanExpression::Call(FunctionCall {
                    function,
                    arguments: vec![
                        PlanExpression::Column(ExpressionColumn {
                            alias: SourceAlias::Unwritten,
                            column: String::from("text").into(),
                        }),
                        PlanExpression::Literal(PlanConstant::Text(pattern.to_owned().into())),
                    ],
                })
                .into(),
            ),
            probe: ProbeMark::Unmarked,
            count: CountMark::Unmarked,
        });
        test_worker::using_dictionary(
            crate::builder::empty_tree(),
            ryo_symbols::factory::new(Off),
            &[(&call, &[PlanInput::Relation(0.into())])],
            &[shape],
            vec![table],
            Off,
            layered,
        )
        .expect("valid base-dictionary select")
    };
    let mut regex = build(Function::Matches, r"\s+");
    let mut glob = build(Function::GlobAny, "*.rs");
    let unicode = u64::from(u32::from(
        regex.context.intern_word("é\u{2003}雪".as_bytes().into()),
    ));
    let path = u64::from(u32::from(
        glob.context.intern_word(b"a.rs".as_slice().into()),
    ));
    for _file in 0_u8..3 {
        assert_eq!(test::kept(&mut regex), vec![vec![unicode]]);
        assert_eq!(test::kept(&mut glob), vec![vec![path]]);
        regex.worker.ended();
        glob.worker.ended();
    }
    crate::cases::check(
        PREPARED,
        "literal_regex_replace_and_glob_slots_survive_repeated_users",
        &(2, 2),
        &(test::measured(&regex), test::measured(&glob)),
    );
}

#[test]
fn separate_requests_have_separate_patterns_and_verdict_storage() {
    let mut prefix = test::worker(&["ban", "cat"], "b*");
    let mut wildcard = test::worker(&["ban", "cat"], "*");
    assert_eq!(test::kept(&mut prefix).len(), 1);
    assert_eq!(test::kept(&mut wildcard).len(), 2);
    crate::cases::check(
        PREPARED,
        "undeclared_literals_do_not_enter_another_request",
        &(2, 2),
        &(test::measured(&prefix), test::measured(&wildcard)),
    );
}

#[test]
fn text_glob_polarity_and_regex_family_keep_their_own_meanings() {
    let compare =
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off);
    let star = compare
        .bind(Function::GlobAny, b"*".as_slice().into())
        .unwrap();
    let letter = compare
        .bind(Function::GlobAny, "α?".as_bytes().into())
        .unwrap();
    let bad = compare.bind(Function::Matches, b"*".as_slice().into());
    assert!(matches!(bad, Err(OperatorFault::InvalidPattern(_))));
    let positive = PredicateOutcome::from((&star, "αβ".as_bytes().into()));
    let unicode = PredicateOutcome::from((&letter, "αβ".as_bytes().into()));
    let (words, ids) = test::dictionary(&["αβ"]);
    let text = Shape::from(vec![ShapeColumn {
        name: "text".to_owned().into(),
        kind: CellKind::Symbol,
    }]);
    let source = TestTable::from_rows(&text, &[&[ids[0]]]);
    let negative = OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            alias: SourceAlias::Unwritten,
            step: 0.into(),
        }],
        columns: SelectedColumns::All,
        condition: RowCondition::Tested(
            PlanExpression::Not(Box::new(PlanExpression::Call(FunctionCall {
                function: Function::GlobAny,
                arguments: vec![
                    PlanExpression::Column(ExpressionColumn {
                        alias: SourceAlias::Unwritten,
                        column: "text".to_owned().into(),
                    }),
                    PlanExpression::Literal(PlanConstant::Text("*".to_owned().into())),
                ],
            })))
            .into(),
        ),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    });
    let mut work = test_worker::using_dictionary(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[(&negative, &[PlanInput::Relation(0.into())])],
        &[text],
        vec![source],
        Off,
        words,
    )
    .unwrap();
    let absent = match test_worker::execute(&mut work).unwrap() {
        NodeTable::Empty => true,
        NodeTable::Materialized(rows) => rows.rows_as_words().is_empty(),
        NodeTable::Absent => false,
    };
    crate::cases::check(
        PREPARED,
        "glob_polarity_unicode_and_regex_families_do_not_alias",
        &(PredicateOutcome::Holds, PredicateOutcome::Holds, true),
        &(positive, unicode, absent),
    );
}

#[test]
fn concurrent_literal_users_initialize_one_slot() {
    let plan = test::prepared_select(&["αα", "z"], "α+", Function::Matches, false).plan;
    let shared = plan.as_ref().nodes[0]
        .binding
        .as_ref()
        .expect("one shared owner binding");
    let locals = std::thread::scope(|scope| {
        let handles = std::iter::repeat_with(|| {
            scope.spawn(|| {
                let mut work = test::prepared_select(&["αα", "z"], "α+", Function::Matches, false);
                file_run::new(&mut work.worker, &mut work.input, &mut work.context)
                    .run(&plan, work.node)
                    .expect("worker reads the published pattern");
                let NodeTable::Materialized(data) = work.worker.table(work.node) else {
                    panic!("one actual match")
                };
                let id = u64::from(u32::from(work.context.intern_word("αα".as_bytes().into())));
                assert_eq!(data.rows_as_words(), vec![vec![id]]);
                Arc::clone(work.worker.frame().scratch.steps[0].as_ref().unwrap())
            })
        })
        .take(4)
        .collect::<Vec<_>>();
        handles
            .into_iter()
            .map(|handle| handle.join().unwrap())
            .collect::<Vec<_>>()
    });
    for (index, local) in locals.iter().enumerate() {
        assert!(
            !Arc::ptr_eq(shared, local),
            "the worker owns its execution state"
        );
        assert!(
            locals[..index]
                .iter()
                .all(|earlier| !Arc::ptr_eq(local, earlier)),
            "all four workers keep independent matcher state"
        );
    }
}

/// Build 139 feeds the axis a domain step; the owning `Select` binds the former `domain_filter`.
#[test]
fn axis_reads_the_domain_filtered_by_its_prepared_regex() {
    let (words, ids) = test::dictionary(&["αα", "ordinary"]);
    let shape = |fields: &[(&str, CellKind)]| {
        Shape::from(
            fields
                .iter()
                .map(|&(name, kind)| ShapeColumn {
                    name: name.to_owned().into(),
                    kind,
                })
                .collect::<Vec<_>>(),
        )
    };
    let start = shape(&[("id", CellKind::Node)]);
    let edges = shape(&[("parent", CellKind::Node), ("child", CellKind::Node)]);
    let domain = shape(&[("id", CellKind::Node), ("word", CellKind::Symbol)]);
    let tables = vec![
        TestTable::from_rows(&start, &[&[1]]),
        TestTable::from_rows(&edges, &[&[1, 2], &[1, 3]]),
        TestTable::from_rows(&domain, &[&[2, ids[0]], &[3, ids[1]]]),
    ];
    let filter = OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            step: 2.into(),
            alias: SourceAlias::Unwritten,
        }],
        columns: SelectedColumns::All,
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
        condition: RowCondition::Tested(
            PlanExpression::Call(FunctionCall {
                function: Function::Matches,
                arguments: vec![
                    PlanExpression::Column(ExpressionColumn {
                        column: "word".to_owned().into(),
                        alias: SourceAlias::Unwritten,
                    }),
                    PlanExpression::Literal(PlanConstant::Text("α+".to_owned().into())),
                ],
            })
            .into(),
        ),
    });
    let axis = OperatorCall::Axis(AxisArguments {
        from: 0.into(),
        relation: 1.into(),
        domain: 2.into(),
        direction: Direction::Child,
        exists: ExistsMark::Unmarked,
    });
    let mut work = test_worker::using_dictionary(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[
            (&filter, &[PlanInput::Relation(2.into())]),
            (
                &axis,
                &[
                    PlanInput::Relation(0.into()),
                    PlanInput::Relation(1.into()),
                    PlanInput::Node(0.into()),
                ],
            ),
        ],
        &[start, edges, domain],
        tables,
        Off,
        words,
    )
    .expect("valid filtered domain");
    assert!(
        work.plan.as_ref().nodes[0].binding.is_some(),
        "upstream regex bound by the owner"
    );
    assert!(work.worker.frame().scratch.steps.is_empty());
    let rows = test::kept(&mut work);
    crate::cases::check(
        PREPARED,
        "axis_literals_are_declared_before_any_worker",
        &vec![vec![1, 2]],
        &rows,
    );
}
