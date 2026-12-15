//! Exercise literal, row and computed pattern operands through complete prepared worker frames.
#![cfg(test)]
use crate::{
    ExpressionPair, Function, FunctionCall, OperatorCall, OperatorFault, PlanExpression, PlanInput,
    ReplaceArguments, cases,
    test_streams::{column, literal, output, select, text},
    test_tables::TestTable,
    test_worker,
};
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_table::{CellKind, Shape, ShapeColumn};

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
    call(Function::Matches, vec![column("text"), right])
}
fn glob(values: &[&str]) -> PlanExpression {
    call(
        Function::GlobAny,
        vec![
            column("text"),
            PlanExpression::List(values.iter().map(|pattern| literal(pattern)).collect()),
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
    let fixture_words = ryo_symbols::factory::new(Off);
    let mut dictionary = ryo_symbols::factory::new(Off)
        .layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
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
    let shadow = select(shadow);
    let mut worker = test_worker::using_dictionary(
        ryo_symbols::factory::new(Off),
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
        let answer = match output(&mut worker, 0) {
            Ok(rows) => Ok(rows
                .iter()
                .flatten()
                .map(|id| {
                    String::from_utf8(text(&mut worker, *id))
                        .expect("fixture spellings are valid UTF-8")
                })
                .collect()),
            Err(OperatorFault::InvalidPattern(detail)) => Err(detail.reason.as_ref().to_owned()),
            Err(fault) => return Err(fault),
        };
        results.push(answer);
        crate::run::service::ended(&mut worker.worker);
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
        (select(regex(literal(r"\s+"))), spaced, vec![spaced]),
        (select(glob(&["*.rs"])), "src/lib.rs", vec!["src/lib.rs"]),
        (replace(r"\s+", "$1"), "a \t b", vec!["a \t b", "a$1b"]),
    ];
    let mut observed = Vec::new();
    let mut expected = Vec::new();
    for (operation, subject, rows) in original {
        observed.push(run(&operation, &[subject], regex(literal("a.*")), 3)?);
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
        left: Box::new(PlanExpression::Compare(crate::RowComparison {
            comparator: crate::Comparator::Equal,
            left: Box::new(column("text")),
            right: Box::new(literal("never")),
        })),
        right: Box::new(regex(literal("["))),
    });
    let mut expected = Vec::new();
    let mut observed = Vec::new();
    for operation in [select(regex(literal("["))), replace("[", "x")] {
        observed.push(run(&operation, &[], regex(literal("[")), 1)?);
        expected.push(answers(&[], 1));
        observed.push(run(&operation, &["actual"], regex(literal("[")), 2)?);
        expected.push(vec![Err(UNCLOSED.to_owned()); 2]);
    }
    observed.push(run(&select(short), &["actual"], regex(literal("[")), 1)?);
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
        (literal("a.*"), "alpha", true),
        (literal("b.*"), "alpha", false),
        (
            call(Function::Concat, vec![literal("a"), literal(".*")]),
            "alpha",
            true,
        ),
        (column("text"), "a.*", true),
    ] {
        observed.push(run(
            &select(regex(operand)),
            &[subject],
            regex(literal("a.*")),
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
        observed.push(run(&select(glob(patterns)), &["alpha"], glob(&["a*"]), 1)?);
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
        observed.push(run(&select(predicate), &[subject], glob(&["*"]), 2)?);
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
        &select(regex(literal("*"))),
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
