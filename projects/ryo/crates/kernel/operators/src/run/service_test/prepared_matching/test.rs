//! Exercise literal, row and computed pattern operands through complete prepared worker frames.
#![cfg(test)]
use crate::test_tables::TestTable;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use crate::{
    cases, compare::types::Comparator, compare::types::ExpressionPair, compare::types::Function,
    compare::types::FunctionCall, compare::types::PlanExpression, compare::types::RowComparison,
    operator_catalog::errors::OperatorFault, operator_catalog::types::OperatorCall,
    operator_catalog::types::ReplaceArguments, prepare::types::PlanInput, test_streams,
    test_worker,
};
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};

const ORIGIN: &str = "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/prepared_matching/test.rs";
const UNCLOSED: &str = "regex parse error:\n    [\n    ^\nerror: unclosed character class";
const BAD_STAR: &str =
    "regex parse error:\n    *\n    ^\nerror: repetition operator missing expression";

fn call(function: Function, arguments: Vec<PlanExpression>) -> PlanExpression {
    PlanExpression::Call(FunctionCall {
        function,
        arguments,
    })
}
fn regex(right: PlanExpression) -> PlanExpression {
    call(Function::Matches, vec![test_streams::column("text"), right])
}
fn glob(values: &[&str]) -> PlanExpression {
    call(
        Function::GlobAny,
        vec![
            test_streams::column("text"),
            PlanExpression::List(
                values
                    .iter()
                    .map(|pattern| test_streams::literal(pattern))
                    .collect(),
            ),
        ],
    )
}
fn replace(pattern: &str, replacement: &str) -> OperatorCall {
    OperatorCall::Replace(ReplaceArguments {
        from: 0.into(),
        text: "text".to_owned().into(),
        pattern: pattern.to_owned().into(),
        replacement: replacement.to_owned().into(),
        output: "replaced".to_owned().into(),
    })
}

/// The second, undemanded node deliberately has the regex or glob a dynamic caller could mistakenly borrow.
fn run(
    primary: &OperatorCall,
    subject: &[&str],
    shadow: PlanExpression,
    files: usize,
) -> Result<Vec<Result<Vec<String>, String>>, OperatorFault> {
    let fixture_words = crate::kernel_fixture::symbols(Off);
    let mut dictionary = fixture_words.layer(&FrozenDictionary::default());
    let ids = subject
        .iter()
        .map(|spelling| {
            [u64::from(u32::from(
                fixture_words.intern(&mut dictionary, spelling.as_bytes().into()),
            ))]
        })
        .collect::<Vec<_>>();
    let shape = Shape::from(vec![ShapeColumn {
        name: "text".to_owned().into(),
        kind: CellKind::Symbol,
    }]);
    let table = TestTable::from_rows(
        &shape,
        &ids.iter().map(<[u64; 1]>::as_slice).collect::<Vec<_>>(),
    );
    let shadow = test_streams::select(shadow);
    let mut worker = test_worker::using_dictionary(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[
            (primary, &[PlanInput::Relation(0.into())]),
            (&shadow, &[PlanInput::Node(0.into())]),
        ],
        &[shape],
        vec![table],
        Off,
        dictionary,
    )?;
    let mut results = Vec::new();
    for _ in 0..files {
        let answer = match test_streams::output(&mut worker, 0) {
            Ok(rows) => Ok(rows
                .iter()
                .flatten()
                .map(|id| {
                    String::from_utf8(test_streams::text(&mut worker, *id))
                        .expect("fixture spellings are valid UTF-8")
                })
                .collect()),
            Err(OperatorFault::InvalidPattern(detail)) => Err(detail.reason.as_ref().to_owned()),
            Err(fault) => return Err(fault),
        };
        results.push(answer);
        worker.worker.ended();
    }
    Ok(results)
}
fn answers(words: &[&str], files: usize) -> Vec<Result<Vec<String>, String>> {
    vec![Ok(words.iter().map(|word| (*word).to_owned()).collect()); files]
}
#[test]
fn literal_lifetimes() -> Result<(), OperatorFault> {
    let spaced = "é\u{2003}雪";
    let original = [
        (
            test_streams::select(regex(test_streams::literal(r"\s+"))),
            spaced,
            vec![spaced],
        ),
        (
            test_streams::select(glob(&["*.rs"])),
            "src/lib.rs",
            vec!["src/lib.rs"],
        ),
        (replace(r"\s+", "$1"), "a \t b", vec!["a \t b", "a$1b"]),
    ];
    let mut observed = Vec::new();
    let mut expected = Vec::new();
    for (operation, subject, rows) in original {
        observed.push(run(
            &operation,
            &[subject],
            regex(test_streams::literal("a.*")),
            3,
        )?);
        expected.push(answers(&rows, 3));
    }
    cases::check(
        ORIGIN,
        "literal_matchers_survive_real_rule_and_file_workspaces",
        &expected,
        &observed,
    );
    Ok(())
}

#[test]
fn invalids() -> Result<(), OperatorFault> {
    let short = PlanExpression::And(ExpressionPair {
        left: Box::new(PlanExpression::Compare(RowComparison {
            comparator: Comparator::Equal,
            left: Box::new(test_streams::column("text")),
            right: Box::new(test_streams::literal("never")),
        })),
        right: Box::new(regex(test_streams::literal("["))),
    });
    let mut expected = Vec::new();
    let mut observed = Vec::new();
    for operation in [
        test_streams::select(regex(test_streams::literal("["))),
        replace("[", "x"),
    ] {
        observed.push(run(&operation, &[], regex(test_streams::literal("[")), 1)?);
        expected.push(answers(&[], 1));
        observed.push(run(
            &operation,
            &["actual"],
            regex(test_streams::literal("[")),
            2,
        )?);
        expected.push(vec![Err(UNCLOSED.to_owned()); 2]);
    }
    observed.push(run(
        &test_streams::select(short),
        &["actual"],
        regex(test_streams::literal("[")),
        1,
    )?);
    expected.push(answers(&[], 1));
    cases::check(
        ORIGIN,
        "invalid_literals_keep_errors_empty_and_short_circuit_laziness",
        &expected,
        &observed,
    );
    Ok(())
}
#[test]
fn dynamic_patterns() -> Result<(), OperatorFault> {
    let mut expected = Vec::new();
    let mut observed = Vec::new();
    for (operand, subject, kept) in [
        (test_streams::literal("a.*"), "alpha", true),
        (test_streams::literal("b.*"), "alpha", false),
        (
            call(
                Function::Concat,
                vec![test_streams::literal("a"), test_streams::literal(".*")],
            ),
            "alpha",
            true,
        ),
        (test_streams::column("text"), "a.*", true),
    ] {
        observed.push(run(
            &test_streams::select(regex(operand)),
            &[subject],
            regex(test_streams::literal("a.*")),
            1,
        )?);
        expected.push(answers(
            if kept {
                std::slice::from_ref(&subject)
            } else {
                &[]
            },
            1,
        ));
    }
    for (patterns, kept) in [
        (&["a*", "α*"][..], true),
        (&["b*"][..], false),
        (&[][..], false),
    ] {
        observed.push(run(
            &test_streams::select(glob(patterns)),
            &["alpha"],
            glob(&["a*"]),
            1,
        )?);
        expected.push(answers(if kept { &["alpha"] } else { &[] }, 1));
    }
    cases::check(
        ORIGIN,
        "bound_lists_functions_and_row_patterns_remain_invocation_owned",
        &expected,
        &observed,
    );
    Ok(())
}
#[test]
fn glob_families() -> Result<(), OperatorFault> {
    let subject = "αβ";
    let mut expected = Vec::new();
    let mut observed = Vec::new();
    for (predicate, kept) in [
        (glob(&["*"]), true),
        (PlanExpression::Not(Box::new(glob(&["*"]))), false),
        (glob(&["α?"]), true),
    ] {
        observed.push(run(
            &test_streams::select(predicate),
            &[subject],
            glob(&["*"]),
            2,
        )?);
        expected.push(answers(
            if kept {
                std::slice::from_ref(&subject)
            } else {
                &[]
            },
            2,
        ));
    }
    observed.push(run(
        &test_streams::select(regex(test_streams::literal("*"))),
        &[subject],
        glob(&["*"]),
        1,
    )?);
    expected.push(vec![Err(BAD_STAR.to_owned())]);
    cases::check(
        ORIGIN,
        "literal_glob_fallback_family_and_polarity_match_real_output",
        &expected,
        &observed,
    );
    Ok(())
}
