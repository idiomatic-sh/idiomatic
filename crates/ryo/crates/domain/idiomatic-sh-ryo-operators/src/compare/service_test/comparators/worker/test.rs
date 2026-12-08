//! The worker’s retained literal glob runs only for new spellings across file dictionaries.
#![cfg(test)]
use crate::compare::types::{AnswerScope, Scalar};
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::operator_catalog::collections::operators::select::item::condition;
use crate::test_tables::TestTable;
use crate::test_worker::{self, Work};
use crate::{
    CountMark, ExpressionColumn, Function, FunctionCall, NodeTable, OperatorCall, PlanConstant,
    PlanExpression, PlanInput, ProbeMark, Resources as _, RowCondition, SelectArguments,
    SelectSource, SelectedColumns, SourceAlias,
};
use instrumentation::Off;
use ryo_symbols::{Dictionary, FrozenDictionary, Intern as _, intern::service::layer};
use ryo_table::{CellKind, Shape, ShapeColumn};
const ORIGINAL: &str =
    "crates/ryo/crates/operators/src/domain/comparing/service_test/names_test.rs";

/// Insert names in their file's order and retain the genuine symbol words.
pub(in super::super) fn dictionary(names: &[&str]) -> (Dictionary, Vec<u64>) {
    let mut words = layer(&FrozenDictionary::default());
    let ids = names
        .iter()
        .map(|text| u64::from(u32::from(words.intern(text.as_bytes().into()))))
        .collect();
    (words, ids)
}

/// Bind exactly one literal glob in a one-column Select using the genuine plan, store and worker.
pub(in super::super) fn worker(names: &[&str], pattern: &str) -> Work<Off> {
    prepared_select(names, pattern, Function::GlobAny, false)
}

/// A concrete one-source select or its two-source lowered join.
pub(in super::super) fn prepared_select(
    names: &[&str],
    pattern: &str,
    function: Function,
    join: bool,
) -> Work<Off> {
    select_with(names, pattern, function, join, std::convert::identity)
}

fn select_with(
    names: &[&str],
    pattern: &str,
    function: Function,
    join: bool,
    condition: impl FnOnce(PlanExpression) -> PlanExpression,
) -> Work<Off> {
    let (words, ids) = dictionary(names);
    let text = String::from("text");
    let source = Shape::from(vec![ShapeColumn {
        name: text.clone().into(),
        kind: CellKind::Symbol,
    }]);
    let rows = ids.iter().map(std::slice::from_ref).collect::<Vec<_>>();
    let table = TestTable::from_rows(&source, &rows);
    let other = Shape::from(vec![ShapeColumn {
        name: String::from("left").into(),
        kind: CellKind::Number,
    }]);
    let mut sources = vec![SelectSource {
        alias: SourceAlias::Unwritten,
        step: 0.into(),
    }];
    let mut inputs = vec![PlanInput::Relation(0.into())];
    let (shapes, tables) = if join {
        sources.push(SelectSource {
            alias: SourceAlias::Unwritten,
            step: 1.into(),
        });
        inputs.push(PlanInput::Relation(1.into()));
        (
            vec![other.clone(), source],
            vec![TestTable::from_rows(&other, &[&[1]]), table],
        )
    } else {
        (vec![source], vec![table])
    };
    let call = OperatorCall::Select(SelectArguments {
        sources,
        columns: SelectedColumns::All,
        condition: RowCondition::Tested(
            condition(PlanExpression::Call(FunctionCall {
                function,
                arguments: vec![
                    PlanExpression::Column(ExpressionColumn {
                        alias: SourceAlias::Unwritten,
                        column: text.into(),
                    }),
                    PlanExpression::Literal(PlanConstant::Text(pattern.to_owned().into())),
                ],
            }))
            .into(),
        ),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    });
    test_worker::using_dictionary(&[(&call, &inputs)], &shapes, tables, Off, words)
        .expect("valid one-column select")
}

/// Count actual predicate computations inside this worker's bound literal.
pub(in super::super) fn measured(worker: &Work<Off>) -> usize {
    let bound = worker.worker.as_ref().steps[0]
        .as_ref()
        .expect("retained step");
    let BoundOperation::Select(selection) = &bound.as_ref().as_ref().data else {
        panic!("expected select")
    };
    let predicate = if let Scalar::Not(inner) = condition(selection) {
        inner.as_ref()
    } else {
        condition(selection)
    };
    let Scalar::Test(_, _, AnswerScope::Worker(answers)) = predicate else {
        panic!("expected worker matcher")
    };
    answers.lock().expect("unpoisoned worker").evaluations.0
}
/// Return only the retained text IDs, in original row order.
pub(in super::super) fn kept(worker: &mut Work<Off>) -> Vec<Vec<u64>> {
    let NodeTable::Materialized(result) = test_worker::execute(worker).expect("valid select")
    else {
        panic!("one populated output table")
    };
    result.rows_as_words()
}

#[test]
fn decides_once_for_each_distinct_name() {
    let mut work = worker(&["main", "main", "other"], "{main}");
    let name_id = u64::from(u32::from(
        work.context.symbols().intern(b"main".as_slice().into()),
    ));
    assert_eq!(kept(&mut work), vec![vec![name_id], vec![name_id]]);
    crate::cases::check(
        ORIGINAL,
        "a_comparison_of_a_name_is_decided_once_for_each_distinct_name",
        &2_usize,
        &measured(&work),
    );
}
#[test]
fn caches_by_spelling_when_another_dictionary_reuses_the_ids() {
    let mut work = worker(&["skip", "main"], "{main,other}");
    let first_main = u64::from(u32::from(
        work.context.symbols().intern(b"main".as_slice().into()),
    ));
    assert_eq!(kept(&mut work), vec![vec![first_main]]);
    assert_eq!(measured(&work), 2);
    crate::run::service::ended(&mut work.worker);
    let (second, ids) = dictionary(&["main", "skip"]);
    assert_ne!(ids[0], first_main);
    *work.context.symbols() = second;
    assert_eq!(kept(&mut work), vec![vec![ids[0]]]);
    crate::cases::check(
        ORIGINAL,
        "a_text_decided_in_one_file_is_not_decided_again_in_the_next",
        &2_usize,
        &measured(&work),
    );
}

#[test]
fn an_unseen_spelling_at_a_previously_accepted_id_is_tested_again() {
    let mut work = worker(&["skip", "main"], "{main,other}");
    assert_eq!(kept(&mut work).len(), 1);
    crate::run::service::ended(&mut work.worker);
    let (next, ids) = dictionary(&["other", "stranger"]);
    *work.context.symbols() = next;
    assert_eq!(kept(&mut work), vec![vec![ids[0]]]);
    assert_eq!(measured(&work), 4);
}

#[test]
fn a_second_worker_keeps_its_own_verdicts() {
    let mut first = worker(&["main", "other"], "{main}");
    let mut second = worker(&["main", "other"], "{main}");
    assert_eq!(kept(&mut first), kept(&mut second));
    assert_eq!((measured(&first), measured(&second)), (2, 2));
}

#[test]
fn worker_indexes_share_the_spelling_bytes_and_scale_with_distinct_inputs() {
    use std::sync::Arc;
    let mut work = worker(&["frog", "frog", "toad"], "*o*");
    let _rows = kept(&mut work);
    let step = work.worker.as_ref().steps[0].as_ref().unwrap();
    let BoundOperation::Select(select) = &step.as_ref().as_ref().data else {
        panic!("expected an actual select")
    };
    let Scalar::Test(_, _, AnswerScope::Worker(slot)) = condition(select) else {
        panic!("expected retained literal")
    };
    let answers = slot.lock().unwrap();
    assert_eq!(answers.ids.len(), 2);
    assert_eq!(answers.spellings.len(), 2);
    assert_eq!(
        answers
            .spellings
            .keys()
            .map(|key| key.0.len())
            .sum::<usize>(),
        8
    );
    for id in [b"frog".as_slice(), b"toad".as_slice()]
        .map(|word| work.context.symbols().intern(word.into()))
    {
        let answer = answers.ids.get(&id).expect("selected symbol has a verdict");
        let (key, verdict) = answers.spellings.get_key_value(&answer.spelling).unwrap();
        assert!(
            Arc::ptr_eq(&key.0, &answer.spelling.0),
            "the two indexes refer to the same allocation"
        );
        assert_eq!(verdict, &answer.verdict);
    }
}

#[test]
fn negated_regex_keeps_its_raw_verdict_when_file_symbols_are_renumbered() {
    let mut work = select_with(&["λ", "skip"], "^λ$", Function::Matches, false, |inner| {
        PlanExpression::Not(Box::new(inner))
    });
    let first_skip = u64::from(u32::from(
        work.context.symbols().intern(b"skip".as_slice().into()),
    ));
    assert_eq!(kept(&mut work), vec![vec![first_skip]]);
    assert_eq!(measured(&work), 2);
    crate::run::service::ended(&mut work.worker);

    let (renumbered, ids) = dictionary(&["skip", "λ"]);
    assert_ne!(ids[0], first_skip);
    *work.context.symbols() = renumbered;
    assert_eq!(kept(&mut work), vec![vec![ids[0]]]);
    assert_eq!(
        measured(&work),
        2,
        "both spellings have already been tested"
    );
}
