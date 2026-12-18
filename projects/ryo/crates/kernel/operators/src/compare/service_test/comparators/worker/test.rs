//! The worker’s retained literal glob runs only for new spellings across file dictionaries.
#![cfg(test)]
use crate::compare::schema::WorkerFork;
use crate::compare::types::Function;
use crate::compare::types::FunctionCall;
use crate::compare::types::PlanConstant;
use crate::compare::types::PlanExpression;
use crate::compare::types::SourceAlias;
use crate::compare::types::{AnswerScope, Scalar};
use crate::compare::types::{BoundComparison, ExpressionColumn};
use crate::file_resources::interface::FileResourcesServicePort as _;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::operands::types::CountMark;
use crate::operands::types::ProbeMark;
use crate::operands::types::RowCondition;
use crate::operands::types::SelectSource;
use crate::operands::types::SelectedColumns;
use crate::operator_catalog::collections::operators::select::types::Selection;
use crate::operator_catalog::types::OperatorCall;
use crate::operator_catalog::types::SelectArguments;
use crate::prepare::types::PlanInput;
use crate::run::interface::RunServicePort;
use crate::run::types::NodeTable;
use crate::test_tables::Store;
use crate::test_tables::TestTable;
use crate::test_worker;
use crate::test_worker::Work;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_tree::tree_read::interface::TreeReadServicePort;

const ORIGINAL: &str =
    "crates/ryo/crates/operators/src/domain/comparing/service_test/names_test.rs";

/// Insert names in their file's order and retain the genuine symbol words.
pub(in super::super) fn dictionary(names: &[&str]) -> (Dictionary, Vec<u64>) {
    let symbols = crate::kernel_fixture::symbols(Off);
    let mut words = symbols.layer(&FrozenDictionary::default());
    let ids = names
        .iter()
        .map(|text| {
            u64::from(u32::from(
                symbols.intern(&mut words, text.as_bytes().into()),
            ))
        })
        .collect();
    (words, ids)
}

/// Bind exactly one literal glob in a one-column Select using the genuine plan, store and worker.
pub(in super::super) fn worker(
    names: &[&str],
    pattern: &str,
) -> Work<
    impl TreeReadServicePort + use<>,
    impl InternServicePort + use<>,
    impl RunServicePort<Store> + use<>,
> {
    prepared_select(names, pattern, Function::GlobAny, false)
}

/// A concrete one-source select or its two-source lowered join.
pub(in super::super) fn prepared_select(
    names: &[&str],
    pattern: &str,
    function: Function,
    join: bool,
) -> Work<
    impl TreeReadServicePort + use<>,
    impl InternServicePort + use<>,
    impl RunServicePort<Store> + use<>,
> {
    select_with(names, pattern, function, join, std::convert::identity)
}

fn select_with<F>(
    names: &[&str],
    pattern: &str,
    function: Function,
    join: bool,
    condition: F,
) -> Work<
    impl TreeReadServicePort + use<F>,
    impl InternServicePort + use<F>,
    impl RunServicePort<Store> + use<F>,
>
where
    F: FnOnce(PlanExpression) -> PlanExpression,
{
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
    test_worker::using_dictionary(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[(&call, &inputs)],
        &shapes,
        tables,
        Off,
        words,
    )
    .expect("valid one-column select")
}

/// Count actual predicate computations inside this worker's bound literal.
pub(in super::super) fn measured(
    worker: &Work<impl TreeReadServicePort, impl InternServicePort, impl RunServicePort<Store>>,
) -> usize {
    let bound = worker.worker.frame().scratch.steps[0]
        .as_ref()
        .expect("retained step");
    let BoundOperation::Select(selection) = &bound.as_ref().as_ref().data else {
        panic!("expected select")
    };
    let predicate = if let Scalar::Not(inner) = &selection.condition {
        inner.as_ref()
    } else {
        &selection.condition
    };
    let Scalar::Test(_, _, AnswerScope::Worker(slot)) = predicate else {
        panic!("expected worker matcher")
    };
    worker.worker.frame().scratch.answers.matchers[slot.0]
        .evaluations
        .0
}
/// Return only the retained text IDs, in original row order.
pub(in super::super) fn kept(
    worker: &mut Work<impl TreeReadServicePort, impl InternServicePort, impl RunServicePort<Store>>,
) -> Vec<Vec<u64>> {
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
        work.context.intern_word(b"main".as_slice().into()),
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
fn retains_base_dictionary_verdicts_across_files_and_truncates_file_local_ids() {
    let symbols = crate::kernel_fixture::symbols(Off);
    let mut base = symbols.layer(&FrozenDictionary::default());
    let intern = |words: &mut _, name: &str| {
        u64::from(u32::from(symbols.intern(words, name.as_bytes().into())))
    };
    let base_skip = intern(&mut base, "skip");
    let base_main = intern(&mut base, "main");
    let frozen_base = symbols.freeze(base);

    let mut file_one = symbols.layer(&frozen_base);
    let local_one = intern(&mut file_one, "other");
    let text = String::from("text");
    let source = Shape::from(vec![ShapeColumn {
        name: text.clone().into(),
        kind: CellKind::Symbol,
    }]);
    let table_one = TestTable::from_rows(&source, &[&[base_skip], &[base_main], &[local_one]]);
    let call = OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            alias: SourceAlias::Unwritten,
            step: 0.into(),
        }],
        columns: SelectedColumns::All,
        condition: RowCondition::Tested(
            PlanExpression::Call(FunctionCall {
                function: Function::GlobAny,
                arguments: vec![
                    PlanExpression::Column(ExpressionColumn {
                        alias: SourceAlias::Unwritten,
                        column: text.into(),
                    }),
                    PlanExpression::Literal(PlanConstant::Text("{main,other}".to_owned().into())),
                ],
            })
            .into(),
        ),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    });
    let mut work = test_worker::using_dictionary(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[(&call, &[PlanInput::Relation(0.into())])],
        std::slice::from_ref(&source),
        vec![table_one],
        Off,
        file_one,
    )
    .expect("valid one-column select");
    assert_eq!(kept(&mut work), vec![vec![base_main], vec![local_one]]);
    assert_eq!(measured(&work), 3);

    work.worker.ended();
    // File-local pages are cleared at `ended()`, while base pages remain populated.
    let step = work.worker.frame().scratch.steps[0].as_ref().unwrap();
    let BoundOperation::Select(select) = &step.as_ref().as_ref().data else {
        panic!("expected select")
    };
    let Scalar::Test(_, _, AnswerScope::Worker(slot)) = &select.condition else {
        panic!("expected worker slot")
    };
    assert_eq!(
        work.worker.frame().scratch.answers.matchers[slot.0]
            .local
            .slots
            .len(),
        0
    );
    assert_eq!(
        work.worker.frame().scratch.answers.matchers[slot.0]
            .local
            .tested
            .len(),
        0
    );
    assert_ne!(
        work.worker.frame().scratch.answers.matchers[slot.0]
            .base
            .slots
            .len(),
        0
    );

    // File 2 reuses the same base IDs (0 evaluations) and assigns a different spelling to the local ID.
    let mut file_two = symbols.layer(&frozen_base);
    let local_two = intern(&mut file_two, "stranger");
    assert_eq!(local_two, local_one);
    *work.context.symbols() = file_two;
    work.input.tables = vec![TestTable::from_rows(&source, &[&[base_skip], &[base_main]])];
    assert_eq!(kept(&mut work), vec![vec![base_main]]);
    crate::cases::check(
        ORIGINAL,
        "a_text_decided_in_one_file_is_not_decided_again_in_the_next",
        &3_usize,
        &measured(&work),
    );
    work.worker.ended();
    work.input.tables = vec![TestTable::from_rows(&source, &[&[base_main], &[local_two]])];
    assert_eq!(kept(&mut work), vec![vec![base_main]]);
    assert_eq!(
        measured(&work),
        4,
        "file-local ID was truncated at ended() and re-tested for its new spelling"
    );
}

#[test]
fn an_unseen_spelling_at_a_previously_accepted_id_is_tested_again() {
    let mut work = worker(&["skip", "main"], "{main,other}");
    assert_eq!(kept(&mut work).len(), 1);
    work.worker.ended();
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
fn worker_fork_preserves_the_glob_but_leaves_its_answer_slot_with_the_source() {
    let mut work = worker(&["frog", "frog", "toad"], "*o*");
    assert_eq!(kept(&mut work).len(), 3);
    let scratch = &work.worker.frame().scratch;
    let step = scratch.steps[0].as_ref().unwrap();
    let BoundOperation::Select(source) = &step.as_ref().as_ref().data else {
        panic!("expected a bound select")
    };
    let fork = Selection::from(WorkerFork(source));
    assert!(Option::<&BoundComparison>::from(source).is_some());
    assert!(Option::<&BoundComparison>::from(&fork).is_some());
    assert!(matches!(
        fork.condition,
        Scalar::Test(_, _, AnswerScope::Shared)
    ));
    let Scalar::Test(_, _, AnswerScope::Worker(slot)) = source.condition else {
        panic!("expected a worker-scoped matcher")
    };
    assert_eq!(scratch.answers.matchers.len(), 1);
    assert_eq!(scratch.answers.matchers[slot.0].evaluations.0, 2);
}

#[test]
fn answer_pages_store_compact_2bit_verdicts_without_copying_spellings() {
    let mut work = worker(&["frog", "frog", "toad"], "*o*");
    let _rows = kept(&mut work);
    let step = work.worker.frame().scratch.steps[0].as_ref().unwrap();
    let BoundOperation::Select(select) = &step.as_ref().as_ref().data else {
        panic!("expected an actual select")
    };
    let Scalar::Test(_, _, AnswerScope::Worker(slot)) = select.condition else {
        panic!("expected retained literal")
    };
    let pages = &work.worker.frame().scratch.answers.matchers[slot.0];
    // Both symbols fall in one 512-symbol page with uniform Holds outcome -> 0 exception bitmaps.
    assert_eq!(pages.local.tested.len(), 1);
    assert_eq!(pages.local.exceptions.len(), 0);
    assert_eq!(pages.evaluations.0, 2);
    work.worker.ended();
    let cleared = &work.worker.frame().scratch.answers.matchers[slot.0];
    assert_eq!(cleared.local.slots.len(), 0);
    assert_eq!(cleared.local.tested.len(), 0);
}

#[test]
fn negated_regex_keeps_its_raw_verdict_when_file_symbols_are_renumbered() {
    let mut work = select_with(&["λ", "skip"], "^λ$", Function::Matches, false, |inner| {
        PlanExpression::Not(Box::new(inner))
    });
    let first_skip = u64::from(u32::from(
        work.context.intern_word(b"skip".as_slice().into()),
    ));
    assert_eq!(kept(&mut work), vec![vec![first_skip]]);
    assert_eq!(measured(&work), 2);
    work.worker.ended();

    let (renumbered, ids) = dictionary(&["skip", "λ"]);
    assert_ne!(ids[0], first_skip);
    *work.context.symbols() = renumbered;
    assert_eq!(kept(&mut work), vec![vec![ids[0]]]);
    assert_eq!(
        measured(&work),
        4,
        "file-local IDs are truncated across ended() so renumbered spellings are never stale"
    );
}
