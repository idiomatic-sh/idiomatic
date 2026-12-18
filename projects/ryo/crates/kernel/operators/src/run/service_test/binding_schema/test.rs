//! The original schema gate and row-dependent regex fault are separate observations.
#![cfg(test)]
use crate::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use crate::prepare::types::LogicalProgram;
use crate::prepare::types::PreparedNode;
use crate::prepare::types::PreparedOverview;
use crate::test_tables::TestTable;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use crate::{
    cases, compare::types::Comparator, compare::types::ExpressionColumn,
    compare::types::ExpressionPair, compare::types::Function, compare::types::FunctionCall,
    compare::types::PlanExpression, compare::types::RowComparison, compare::types::SourceAlias,
    operands::types::RowCondition, operator_catalog::errors::InvalidPatternFault,
    operator_catalog::errors::OperatorFault, operator_catalog::types::OperatorCall,
    prepare::interface::PrepareServicePort as _, prepare::types::LogicalNode,
    prepare::types::PlanInputList, prepare::types::StepScope, run::types::NodeTable, test_dispatch,
    test_streams, test_worker,
};
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};

const BINDINGS: &str = "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/binding_schema/test.rs";

#[test]
fn lazy_bad_patterns() {
    for (label, names, pattern) in [
        (
            "bound_regex_fails_only_when_its_row_is_executed",
            &["word"][..],
            test_streams::literal("["),
        ),
        (
            "row_regex_fails_only_when_its_row_is_executed",
            &["word", "pattern"][..],
            test_streams::column("pattern"),
        ),
    ] {
        let call = test_streams::select(PlanExpression::Call(FunctionCall {
            function: Function::Matches,
            arguments: vec![test_streams::column("word"), pattern],
        }));
        let shape = Shape::from(
            names
                .iter()
                .map(|&name| ShapeColumn {
                    name: name.to_owned().into(),
                    kind: CellKind::Symbol,
                })
                .collect::<Vec<_>>(),
        );
        let mut work = test_worker::restore(
            crate::run_factory::empty_tree(),
            crate::kernel_fixture::symbols(Off),
            &call,
            [test_streams::relation()],
            std::slice::from_ref(&shape),
            vec![TestTable::from_rows(&shape, &[])],
            Off,
        )
        .unwrap();
        assert_eq!(PreparedNode::from((&work.plan, work.node)).shape, &shape);
        match test_worker::execute(&mut work).unwrap() {
            NodeTable::Empty => {}
            NodeTable::Materialized(table) => assert_eq!(usize::from(table.rows()), 0),
            NodeTable::Absent => panic!("missing empty result"),
        }
        work.worker.ended();
        let ids = ["word", "["].map(|word| {
            u64::from(u32::from(
                work.context
                    .dictionaries
                    .intern(&mut work.context.dictionary, word.as_bytes().into()),
            ))
        });
        work.input.tables[0] = TestTable::from_rows(&shape, &[&ids[..names.len()]]);
        let fault = test_worker::execute(&mut work).expect_err("populated input reaches pattern");
        let OperatorFault::InvalidPattern(detail) = fault else {
            panic!("{fault:?}");
        };
        let InvalidPatternFault {
            pattern: rejected,
            reason,
        } = *detail;
        assert_eq!(String::from(rejected), "[");
        cases::check(
            BINDINGS,
            label,
            &"regex parse error:\n    [\n    ^\nerror: unclosed character class",
            &reason.as_ref(),
        );
    }
}

#[test]
fn false_branch_keeps_invalid_literal_dormant_on_nonempty_rows() {
    let invalid = PlanExpression::Call(FunctionCall {
        function: Function::Matches,
        arguments: vec![test_streams::column("0"), test_streams::literal("[")],
    });
    let predicate = PlanExpression::And(ExpressionPair {
        left: Box::new(PlanExpression::Compare(RowComparison {
            comparator: Comparator::Equal,
            left: Box::new(test_streams::literal("left")),
            right: Box::new(test_streams::literal("right")),
        })),
        right: Box::new(invalid),
    });
    let call = test_streams::select(predicate);
    let rows = test_dispatch::hosted_rowset(&call, &[(1, &[&[4]])])
        .expect("short-circuited invalid literal");
    assert_eq!(rows, Vec::<Vec<u64>>::new());
}

/// A later invalid column cannot displace the first literal regex in the rule's authored condition.
#[test]
fn first_invalid_operand_owns_the_emitted_diagnostic() {
    let invalid = || {
        PlanExpression::Call(FunctionCall {
            function: Function::Matches,
            arguments: vec![test_streams::column("0"), test_streams::literal("[")],
        })
    };
    let missing = || {
        PlanExpression::Column(ExpressionColumn {
            alias: SourceAlias::Written("lhs".to_owned().into()),
            column: "missing".to_owned().into(),
        })
    };
    let source = [test_streams::relation()];
    let shape = test_dispatch::numeric_shape(1);
    let first_fault = |left, right| {
        let OperatorCall::Select(mut args) = test_streams::all_selected() else {
            panic!("select")
        };
        args.sources[0].alias = SourceAlias::Written("lhs".to_owned().into());
        args.condition = RowCondition::Tested(
            PlanExpression::And(ExpressionPair {
                left: Box::new(left),
                right: Box::new(right),
            })
            .into(),
        );
        let call = OperatorCall::Select(args);
        let builder = crate::prepare::concepts::logical_program::factory::new(Off);
        let mut logical = LogicalProgram::default();
        builder.input(&mut logical, source[0], shape.clone());
        let id = builder.node(
            &mut logical,
            LogicalNode {
                call: &call,
                inputs: PlanInputList(&source),
                scope: StepScope::PerFile,
            },
        );
        builder.emit(&mut logical, 7.into(), id, 0.into());
        let mut words = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
        let plan = crate::run_factory::planner(
            test_worker::kernels(crate::kernel_fixture::symbols(Off), Off),
            crate::kernel_fixture::symbols(Off),
            crate::run_factory::relation_catalog(Off),
            crate::run_factory::prefix_compiler(crate::kernel_fixture::symbols(Off), Off),
            Off,
        )
        .prepare(&logical, &[], &mut words)
        .unwrap();
        let rule = PreparedOverview::from(&plan)
            .refused
            .first()
            .map(|record| record.fault.clone());
        let mut work = test_worker::restore(
            crate::run_factory::empty_tree(),
            crate::kernel_fixture::symbols(Off),
            &call,
            source,
            std::slice::from_ref(&shape),
            vec![TestTable::from_rows(&shape, &[&[0]])],
            Off,
        )
        .unwrap();
        (
            rule,
            test_worker::execute(&mut work).expect_err("two malformed operands"),
        )
    };
    let (
        Some(OperatorFault::InvalidPattern(refused_detail)),
        OperatorFault::InvalidPattern(pattern_detail),
    ) = first_fault(invalid(), missing())
    else {
        panic!("first regex fault was lost")
    };
    assert!(
        refused_detail
            .reason
            .as_ref()
            .ends_with(" in step 0 over [0]")
    );
    assert_eq!(pattern_detail.pattern.as_ref(), "[");
    let (rule, worker) = first_fault(missing(), invalid());
    assert_eq!(rule, None);
    assert!(
        matches!(worker,OperatorFault::NoColumnNamed(detail) if detail.name.as_ref()=="missing")
    );
}
