//! Released build-139 behavior under indexed, scanning, and deliberately inequivalent calls.
#![cfg(test)]
use crate::test_tables::TestTable;
use crate::{
    cases, compare::types::Comparator, compare::types::ExpressionPair, compare::types::Function,
    compare::types::FunctionCall, compare::types::PlanExpression, compare::types::RowComparison,
    operator_catalog::errors::OperatorFault, operator_catalog::types::AntijoinArguments,
    operator_catalog::types::OperatorCall, prepare::types::PlanInput, test_probes,
    test_streams as streams, test_worker,
};
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;

const OWNER: &str = "crates/ryo/crates/operators/src/inbound/use_cases/run/use_case_test.rs";
const KEYED: &str = "crates/ryo/crates/operators/src/domain/physical_plan/collections/rewrites/keyed_select/item_test.rs";
const EXISTENCE: &str = "crates/ryo/crates/operators/src/domain/physical_plan/collections/rewrites/existence_probe/item_test.rs";
fn equality(name: &str) -> PlanExpression {
    PlanExpression::Compare(RowComparison {
        comparator: Comparator::Equal,
        left: Box::new(streams::column("name")),
        right: Box::new(streams::literal(name)),
    })
}
fn regex(column: &str) -> PlanExpression {
    PlanExpression::Call(FunctionCall {
        function: Function::Matches,
        arguments: vec![streams::column(column), streams::column(column)],
    })
}
#[test]
fn shared_literal_postings() -> Result<(), OperatorFault> {
    let names: Vec<_> = (0..43_u32).map(|n| format!("n{n}")).collect();
    let words = names.iter().map(String::as_str).collect::<Vec<_>>();
    let calls: Vec<_> = words
        .iter()
        .map(|word| (streams::equals("name", word), vec![streams::relation()]))
        .collect();
    let mut worker = streams::file(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &calls,
        &words,
        words.iter().map(|name| (*name, 1)),
        Off,
    )?;
    assert!(
        worker.input.tables[0].reader().postings()[3]
            .get()
            .is_none()
    );
    let expected = test_probes::candidate_rows(86);
    let mut previous = None;
    for i in 0..43_u32 {
        let rows = streams::output(&mut worker, i)?;
        let mut want = expected[usize::try_from(i * 2).unwrap()].clone();
        want[0] = u64::from(i);
        want[4] = u64::from(i);
        assert_eq!(rows, [want]);
        let reader = worker.input.tables[0].reader();
        let actual = std::ptr::from_ref(reader.postings()[3].get().expect("name postings"));
        if let Some(first) = previous {
            assert_eq!(first, actual);
        }
        previous = Some(actual);
    }
    let initialized = worker.input.tables[0]
        .reader()
        .postings()
        .iter()
        .filter(|slot| slot.get().is_some())
        .count();
    cases::check(
        OWNER,
        "selects_keyed_on_one_column_read_it_once",
        &1,
        &initialized,
    );
    cases::check(KEYED, "two_keyed_filters_share_one_index", &1, &initialized);
    Ok(())
}

#[test]
fn literal_lookup_and_scan() -> Result<(), OperatorFault> {
    for word in ["n1", "absent"] {
        // This anchored regex matches exactly the original spelling, and consumes ordinary rows.
        let scan = streams::select(PlanExpression::Call(FunctionCall {
            function: Function::Matches,
            arguments: vec![
                streams::column("name"),
                streams::literal(&format!("^{word}$")),
            ],
        }));
        let calls = [
            (streams::equals("name", word), vec![streams::relation()]),
            (scan, vec![streams::relation()]),
        ];
        let restore = |steps: &[(OperatorCall, Vec<PlanInput<'static>>)]| {
            streams::file(
                crate::run_factory::empty_tree(),
                crate::kernel_fixture::symbols(Off),
                steps,
                &["n1", "n2"],
                ["n2", "n1", "n2", "n1"].map(|name| (name, 1)),
                Off,
            )
        };
        let mut alone = restore(&calls[..1])?;
        let keyed = streams::output(&mut alone, 0)?;
        let mut filter = restore(&calls[1..])?;
        let scanned = streams::output(&mut filter, 0)?;
        assert!(
            filter.input.tables[0].reader().postings()[3]
                .get()
                .is_none()
        );
        assert!(alone.input.tables[0].reader().postings()[3].get().is_some());
        let expected: Vec<u64> = if word == "n1" { vec![1, 3] } else { vec![] };
        assert_eq!(
            scanned.iter().map(|row| row[0]).collect::<Vec<_>>(),
            expected
        );
        cases::check(
            OWNER,
            "lookup_answers_what_filter_answers",
            &scanned,
            &keyed,
        );
        cases::check(KEYED, "one_keyed_filter_keeps_its_scan", &scanned, &keyed);
    }
    Ok(())
}

fn stage_faults(total: usize, early: usize, late: usize) -> Result<[String; 3], OperatorFault> {
    let fixture_words = crate::kernel_fixture::symbols(Off);
    let mut symbols = fixture_words.layer(&FrozenDictionary::default());
    for key in ["a", "(", "["] {
        let _word = fixture_words.intern(&mut symbols, key.as_bytes().into());
    }
    let physical = (0..total)
        .map(|i| {
            [
                u64::try_from(i).unwrap(),
                0,
                if i == late { 2 } else { 0 },
                u64::from(i == early),
                0,
                0,
                1,
            ]
        })
        .collect::<Vec<_>>();
    let first = streams::select(regex("kind"));
    let second = streams::select(regex("name"));
    let calls = vec![
        (first, vec![streams::relation()]),
        (second.clone(), vec![streams::node(0)]),
        (second, vec![streams::relation()]),
    ];
    let mut work = streams::with_definitions(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &calls,
        &physical,
        Off,
        symbols,
    )?;
    Ok([0, 1, 2].map(|node| {
        let Err(OperatorFault::InvalidPattern(detail)) = streams::output(&mut work, node) else {
            panic!("expected a row-dependent regex fault")
        };
        String::from(detail.pattern)
    }))
}

#[test]
fn whole_stage_faults() -> Result<(), OperatorFault> {
    let fixture_words = crate::kernel_fixture::symbols(Off);
    for (label, n, early, late) in [
        ("a_later_stage_fault_on_an_earlier_row_wins", 3, 0, 2),
        (
            "a_later_stage_fault_on_an_earlier_row_wins_across_chunks",
            10_000,
            4100,
            4102,
        ),
    ] {
        cases::check(
            OWNER,
            label,
            &["[", "[", "("].map(str::to_owned),
            &stage_faults(n, early, late)?,
        );
    }
    let guard = streams::select(PlanExpression::And(ExpressionPair {
        left: Box::new(regex("kind")),
        right: Box::new(equality("n1")),
    }));
    let calls = [
        (guard.clone(), vec![streams::relation()]),
        (guard, vec![streams::relation()]),
    ];
    let mut dict = fixture_words.layer(&FrozenDictionary::default());
    for word in ["[", "a", "n1"] {
        let _id = fixture_words.intern(&mut dict, word.as_bytes().into());
    }
    let mut work = streams::with_definitions(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &calls,
        &[[0, 0, 0, 2, 0, 0, 1], [1, 1, 1, 2, 1, 0, 1]],
        Off,
        dict,
    )?;
    for node in [0, 1] {
        let Err(OperatorFault::InvalidPattern(detail)) = streams::output(&mut work, node) else {
            panic!("regex is evaluated before checking the literal")
        };
        let pattern = detail.pattern;
        cases::check(
            OWNER,
            "a_dynamic_regex_before_a_constant_key_keeps_its_error",
            &"[",
            &pattern.as_ref(),
        );
    }
    Ok(())
}
/// Each seeded row is retained or rejected by the actual set operator. An extra
/// matching partner cannot add a left row; swapping semi and anti changes the answer.
#[test]
fn existence_answers() -> Result<(), OperatorFault> {
    let shape = crate::test_dispatch::numeric_shape(1);
    let left = TestTable::from_rows(&shape, &[&[2], &[4], &[7]]);
    let anti = OperatorCall::Antijoin(AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["0".to_owned().into()],
        right_on: vec!["0".to_owned().into()],
    });
    let semi = OperatorCall::Intersection(test_probes::set());
    let call = |op: &OperatorCall, right: &[&[u64]]| {
        let mut worker = test_worker::restore(
            crate::run_factory::empty_tree(),
            crate::kernel_fixture::symbols(Off),
            op,
            [PlanInput::Relation(0.into()), PlanInput::Relation(1.into())],
            &[shape.clone(), shape.clone()],
            vec![left.clone(), TestTable::from_rows(&shape, right)],
            Off,
        )?;
        streams::output(&mut worker, 0)
    };
    let one: &[&[u64]] = &[&[4], &[8]];
    let many: &[&[u64]] = &[&[4], &[4], &[8], &[4]];
    let anti_once = call(&anti, one)?;
    let semi_once = call(&semi, one)?;
    let anti_many = call(&anti, many)?;
    let semi_many = call(&semi, many)?;
    assert_eq!(anti_once, [vec![2], vec![7]]);
    assert_eq!(semi_once, [vec![4]]);
    cases::check(
        EXISTENCE,
        "an_antijoin_stops_at_the_first_match",
        &anti_once,
        &anti_many,
    );
    cases::check(
        EXISTENCE,
        "an_intersection_stops_at_the_first_match",
        &semi_once,
        &semi_many,
    );
    cases::check(
        OWNER,
        "every_rewrite_preserves_rows",
        &(&anti_once, &semi_once),
        &(&anti_many, &semi_many),
    );
    cases::check(
        OWNER,
        "a_rewrite_changing_rows_fails_every_rewrite_preserves_rows",
        &false,
        &(anti_once == semi_many),
    );
    Ok(())
}

#[test]
fn source_population_and_distinct_empty_projection() -> Result<(), OperatorFault> {
    let calls = [
        (streams::equals("name", "n1"), vec![streams::relation()]),
        (streams::project(&["scope"]), vec![streams::node(0)]),
        (streams::project(&[]), vec![streams::relation()]),
    ];
    let mut work = streams::file(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &calls,
        &["n1", "n2"],
        [("n1", 1), ("n1", 1), ("n2", 1), ("n1", 1)],
        Off,
    )?;
    let physical = work.input.tables[0].clone();
    assert_eq!(physical.rows_as_words().len(), 4);
    let expected = vec![vec![0_u64]];
    let out = streams::output(&mut work, 1)?;
    cases::check(OWNER, "facts_are_never_decoded", &expected, &out);
    assert!(physical.reader().postings()[3].get().is_some());
    let empty_rows = streams::output(&mut work, 2)?;
    cases::check(
        OWNER,
        "zero_column_rows_keep_their_count",
        &vec![Vec::<u64>::new()],
        &empty_rows,
    );
    assert_eq!(physical.rows_as_words().len(), 4);
    Ok(())
}

#[test]
fn ordinary_right_uses_table_postings() -> Result<(), OperatorFault> {
    let calls = test_probes::join_steps(PlanInput::Relation(3.into()));
    let names = test_probes::FILES[0];
    let mut work = test_probes::indexed_worker(&calls, names, true);
    assert_eq!(test_probes::populated(&work), 0);
    let rows = streams::output(&mut work, 2)?;
    assert_eq!(rows, test_probes::original_pairs(names, 2));
    cases::check(
        "crates/ryo/crates/operators/src/domain/physical_plan/collections/rewrites/tree_probe/item_test.rs",
        "a_facts_right_keeps_its_index",
        &1,
        &test_probes::populated(&work),
    );
    Ok(())
}
