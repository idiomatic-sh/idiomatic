//! Replay the cross-operator population through the public prepare and worker ports.
#![cfg(test)]
use crate::file_run::interface::FileSessionServicePort as _;
use crate::run::interface::RunServicePort as _;
use crate::test_observed::{Observed, Supply};
use crate::test_streams::number;
use crate::{
    operands::types::CountedRows, operands::types::SelectItem, operands::types::SelectedColumns,
    operands::types::StepInputs, operator_catalog::errors::OperatorFault,
    operator_catalog::types::AntijoinArguments, operator_catalog::types::GroupCountArguments,
    operator_catalog::types::OperatorCall, operator_catalog::types::SetArguments,
    operator_catalog::types::UnionArguments, prepare::types::PlanInput, test_streams,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;

const ORIGIN: &str =
    "crates/ryo/crates/operators/src/inbound/use_cases/run/use_case_test/cross_kind/test.rs";
const REPEATED: &[(&str, &str)] = &[("r1", "a"), ("r1", "b"), ("r1", "a")];
type Step = (OperatorCall, Vec<PlanInput<'static>>);

/// Select the requested ordered columns, including repeated names or an empty list.
fn selected(mut call: OperatorCall, names: &[&str]) -> OperatorCall {
    let OperatorCall::Select(select) = &mut call else {
        panic!("registered Select needed")
    };
    select.columns = SelectedColumns::Items(
        names
            .iter()
            .map(|&name| SelectItem {
                name: name.to_owned().into(),
                value: test_streams::column(name),
            })
            .collect::<Vec<_>>()
            .into(),
    );
    call
}
fn group(distinct: CountedRows) -> OperatorCall {
    OperatorCall::GroupCount(GroupCountArguments {
        from: 0.into(),
        keys: vec!["kind".to_owned().into()],
        count: "n".to_owned().into(),
        distinct,
    })
}
fn sets() -> SetArguments {
    SetArguments {
        left: 0.into(),
        right: 1.into(),
        written_inputs: StepInputs(vec![0.into(), 1.into()]),
    }
}
fn same() -> OperatorCall {
    test_streams::join("name", "name", &[("l", "l", "node"), ("r", "r", "node")])
}

/// Price the original row multiplicities against build 139’s distinct projecting operation.
#[test]
fn succeeds() -> Result<(), OperatorFault> {
    let fixture_words = crate::kernel_fixture::symbols(Off);
    let mut symbols = fixture_words.layer(&FrozenDictionary::default());
    let [r1, r2, alpha, beta] = ["r1", "r2", "a", "b"].map(|word| {
        u64::from(u32::from(
            fixture_words.intern(&mut symbols, word.as_bytes().into()),
        ))
    });
    let source = test_streams::relation();
    let first = test_streams::node(0);
    let next = test_streams::node(1);
    let projection = test_streams::project(&["name"]);
    let base = (projection, vec![source]);
    let full = test_streams::relational(std::slice::from_ref(&base), REPEATED)?;
    let union = OperatorCall::Union(UnionArguments {
        left: 0.into(),
        right: 1.into(),
        extra: Vec::new(),
    });
    let mut outcomes = vec![full.clone()];
    for op in [union, OperatorCall::Intersection(sets())] {
        outcomes.push(test_streams::relational(
            &[base.clone(), (op, vec![first, first])],
            REPEATED,
        )?);
    }
    outcomes.push(test_streams::relational(
        &[
            base.clone(),
            (
                selected(test_streams::equals("name", "b"), &["name"]),
                vec![source],
            ),
            (OperatorCall::Difference(sets()), vec![first, next]),
        ],
        REPEATED,
    )?);
    outcomes.push(test_streams::relational(
        &[(test_streams::project(&["name"]), vec![source])],
        REPEATED,
    )?);
    outcomes.push(test_streams::relational(
        &[
            base.clone(),
            (test_streams::extend(vec![("one", number(1))]), vec![first]),
        ],
        REPEATED,
    )?);
    let distinct = vec![vec![alpha], vec![beta]];
    crate::cases::check(
        ORIGIN,
        "set_operations_keep_a_row_once",
        &vec![
            distinct.clone(),
            distinct.clone(),
            distinct.clone(),
            vec![vec![alpha]],
            distinct.clone(),
            vec![vec![alpha, 1], vec![beta, 1]],
        ],
        &outcomes,
    );
    let anti = OperatorCall::Antijoin(AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["name".to_owned().into()],
        right_on: vec!["name".to_owned().into()],
    });
    let actual = test_streams::relational(
        &[
            base,
            (test_streams::equals("name", "zzz"), vec![source]),
            (anti, vec![first, next]),
        ],
        REPEATED,
    )?;
    crate::cases::check(
        ORIGIN,
        "antijoin_with_no_right_rows_is_left",
        &distinct,
        &actual,
    );
    ordered_rows(beta, full, distinct)?;
    counts_and_lenders(r1, r2, alpha, beta)
}
/// Check row order and multiplicity for ordered joins and both projection widths.
fn ordered_rows(
    beta: u64,
    full: Vec<Vec<u64>>,
    distinct: Vec<Vec<u64>>,
) -> Result<(), OperatorFault> {
    let source = test_streams::relation();
    let ordered = [("r1", "b"), ("r1", "a"), ("r1", "b")];
    let join_rows = vec![vec![0, 0], vec![0, 2], vec![1, 1], vec![2, 0], vec![2, 2]];
    crate::cases::check(
        ORIGIN,
        "join_keeps_left_order_then_right_order",
        &join_rows,
        &test_streams::relational(&[(same(), vec![source, source])], &ordered)?,
    );
    let actual = test_streams::relational(
        &[(
            selected(test_streams::equals("name", "b"), &["name", "node", "name"]),
            vec![source],
        )],
        &ordered,
    )?;
    crate::cases::check(
        ORIGIN,
        "select_keeps_source_row_order_and_duplicate_columns",
        &vec![vec![beta, 0, beta], vec![beta, 2, beta]],
        &actual,
    );
    let no_columns = test_streams::relational(
        &[(selected(test_streams::all_selected(), &[]), vec![source])],
        REPEATED,
    )?;
    let projected =
        test_streams::relational(&[(test_streams::project(&[]), vec![source])], REPEATED)?;
    crate::cases::check(
        ORIGIN,
        "project_keeps_zero_column_and_repeated_rows",
        &(vec![Vec::<u64>::new()], distinct, vec![Vec::<u64>::new()]),
        &(no_columns, full, projected),
    );
    Ok(())
}
/// The same physical source has identical results when read as facts or as a table.
fn counts_and_lenders(r1: u64, r2: u64, alpha: u64, beta: u64) -> Result<(), OperatorFault> {
    let join_rows = vec![vec![0, 0], vec![0, 2], vec![1, 1], vec![2, 0], vec![2, 2]];
    let first = test_streams::node(0);
    let source = test_streams::relation();
    let counted = [("r1", "a"), ("r1", "a"), ("r1", "b"), ("r2", "a")];
    let all = group(CountedRows::Every);
    let unique = group(CountedRows::Distinct("name".to_owned().into()));
    crate::cases::check(
        ORIGIN,
        "group_count_counts_distinct_when_asked",
        &(
            vec![vec![r1, 3], vec![r2, 1]],
            vec![vec![r1, 2], vec![r2, 1]],
        ),
        &(
            test_streams::relational(&[(all.clone(), vec![source])], &counted)?,
            test_streams::relational(&[(unique, vec![source])], &counted)?,
        ),
    );
    let pairs = [("r1", "b"), ("r1", "a"), ("r2", "b")];
    let expected = vec![
        vec![vec![1, alpha]],
        vec![vec![0, beta], vec![1, alpha], vec![2, beta]],
        vec![vec![r1, 2], vec![r2, 1]],
        join_rows,
    ];
    for read in [source, first] {
        let mut outputs = vec![];
        for (call, inputs) in [
            (
                selected(test_streams::equals("name", "a"), &["node", "name"]),
                vec![read],
            ),
            (test_streams::project(&["node", "name"]), vec![read]),
            (all.clone(), vec![read]),
            (same(), vec![read, read]),
        ] {
            let held: Step = (
                test_streams::project(&["node", "kind", "name"]),
                vec![source],
            );
            outputs.push(test_streams::relational(&[held, (call, inputs)], &pairs)?);
        }
        assert_eq!(outputs, expected);
        if read == first {
            crate::cases::check(
                ORIGIN,
                "facts_and_table_inputs_answer_the_same",
                &expected,
                &outputs,
            );
        }
    }
    Ok(())
}

#[test]
fn each_kind_reads_only_declared_populations() {
    let steps = crate::test_feeds::text_program();
    let mut work = crate::test_feeds::prepared(&steps, &["a", "b"], Recorder::default());
    let mut observed = Observed {
        input: &mut work.input,
        reads: RefCell::default(),
        fills: Vec::new(),
        supply: Supply::All,
        external: Cell::default(),
    };
    let mut allowed: Vec<BTreeSet<u32>> = Vec::new();
    let mut read_defines = false;
    for (index, (_, sources)) in steps.iter().enumerate() {
        let mut reachable = BTreeSet::new();
        for source in sources {
            match *source {
                PlanInput::Node(prior) => reachable.extend(
                    allowed[usize::try_from(u32::from(prior)).unwrap()]
                        .iter()
                        .copied(),
                ),
                PlanInput::Relation(input) => {
                    let _present = reachable.insert(u32::from(input));
                }
                PlanInput::Frontier(_)
                | PlanInput::Hosted(_)
                | PlanInput::Supplied(_)
                | PlanInput::Observation(_)
                | PlanInput::Catalog { .. }
                | PlanInput::Tree(_) => panic!("historical program has only nodes and relations"),
            }
        }
        let _node_result = work.worker.file()(&mut observed, &mut work.context)
            .run(&work.plan, u32::try_from(index).unwrap().into());
        for read in observed
            .reads
            .borrow_mut()
            .drain(..)
            .chain(observed.fills.drain(..))
        {
            assert!(
                reachable.contains(&read),
                "step {index} read {read} outside {reachable:?}"
            );
            read_defines |= read == 0;
        }
        allowed.push(reachable);
    }
    crate::cases::check(
        ORIGIN,
        "a_meaning_never_reads_past_its_inputs",
        &(true, 0_usize),
        &(read_defines, observed.external.get()),
    );
}
