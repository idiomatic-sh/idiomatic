//! Exercise compiled rank layers through the physical worker and its actual symbol dictionary.
use crate::cases::Recipe;
use crate::test_tables::TestTable;
use crate::{
    compare::types::PlanConstant, operator_catalog::errors::OperatorFault,
    operator_catalog::types::OperatorCall, operator_catalog::types::OperatorName,
    operator_catalog::types::RankArguments, prepare::types::PlanInput, run::types::NodeTable,
    test_worker,
};
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};

const EXEC: &str =
    "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/rank/test.rs";
fn text(value: &str) -> PlanConstant {
    PlanConstant::Text(value.to_owned().into())
}
fn layers(sets: &[&[&str]]) -> PlanConstant {
    PlanConstant::List(
        sets.iter()
            .map(|set| PlanConstant::List(set.iter().map(|value| text(value)).collect()))
            .collect(),
    )
}
fn ranked(values: &[&str], sets: PlanConstant) -> Result<Vec<(String, u64)>, OperatorFault> {
    let fixture_words = crate::kernel_fixture::symbols(Off);
    let mut dictionary = fixture_words.layer(&FrozenDictionary::default());
    let shape = Shape::from(vec![ShapeColumn {
        name: "value".to_owned().into(),
        kind: CellKind::Symbol,
    }]);
    let rows = values
        .iter()
        .map(|value| {
            [u64::from(u32::from(
                fixture_words.intern(&mut dictionary, value.as_bytes().into()),
            ))]
        })
        .collect::<Vec<_>>();
    let table = TestTable::from_rows(
        &shape,
        &rows.iter().map(<[_; 1]>::as_slice).collect::<Vec<_>>(),
    );
    let call = OperatorCall::Rank(RankArguments {
        from: 0.into(),
        column: "value".to_owned().into(),
        sets,
        output: "rank".to_owned().into(),
    });
    let mut work = test_worker::using_dictionary(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[(&call, &[PlanInput::Relation(0.into())])],
        &[shape],
        vec![table],
        Off,
        dictionary,
    )?;
    match test_worker::execute(&mut work)? {
        NodeTable::Materialized(answer) => Ok(answer
            .rows_as_words()
            .iter()
            .map(|row| {
                let [id, rank] = row.as_slice() else {
                    panic!("expected the spelling and rank")
                };
                let bytes = <&[u8]>::from(TextBytes::from(
                    &work.context.dictionary[u32::try_from(*id).unwrap().into()],
                ));
                (str::from_utf8(bytes).unwrap().to_owned(), *rank)
            })
            .collect()),
        NodeTable::Empty => Ok(Vec::new()),
        NodeTable::Absent => panic!("worker did not publish the result"),
    }
}
#[test]
fn domain_rank_service_test_succeeds() {
    for (label, value, expected) in [
        ("first_duplicate_layer_wins", "same", Some(0)),
        ("later_layer_is_its_index", "later", Some(1)),
        ("unmatched_text_has_no_rank", "absent", None),
    ] {
        let actual = ranked(&[value], layers(&[&["same"], &["same", "later"]])).unwrap();
        assert!(actual.len() <= 1);
        for origin in [
            "crates/ryo/crates/operators/src/domain/rank/service_test.rs",
            "crates/ryo/crates/values/src/domain/rank/service_test.rs",
        ] {
            crate::cases::check(
                origin,
                label,
                &expected,
                &actual.first().map(|(_, rank)| *rank),
            );
        }
    }
}
#[test]
fn rank_succeeds() {
    for (label, values, sets, expected) in [
        (
            "a_text_takes_the_place_of_the_first_set_that_holds_it",
            &["cli", "core", "sdk"][..],
            layers(&[&["cli"], &["sdk", "core"], &["core"]]),
            &[("cli", 0), ("core", 1), ("sdk", 1)][..],
        ),
        (
            "a_text_no_set_holds_is_dropped",
            &["cli", "leaf"][..],
            layers(&[&["cli"], &["core"]]),
            &[("cli", 0)][..],
        ),
        ("no_sets_drop_every_row", &["cli"][..], layers(&[]), &[][..]),
    ] {
        let actual = ranked(values, sets).unwrap();
        let rows = actual
            .iter()
            .map(|(text, rank)| (text.as_str(), *rank))
            .collect::<Vec<_>>();
        crate::cases::check(EXEC, label, &expected, &rows.as_slice());
    }
}
#[test]
fn refuses() {
    for (label, sets, expected) in [
        (
            "a_rank_parameter_nothing_bound_is_refused",
            PlanConstant::Absent,
            OperatorFault::Unbound,
        ),
        (
            "a_rank_parameter_bound_to_a_text_is_refused",
            text("cli"),
            OperatorFault::WrongBinding,
        ),
    ] {
        crate::cases::check(EXEC, label, &expected, &ranked(&["cli"], sets).unwrap_err());
    }
    assert_eq!(ranked(&[], PlanConstant::Absent), Ok(vec![]));
}

#[test]
fn operator_contract() {
    crate::cases::check_operator(
        &crate::cases::operator_calls(),
        operator_sample!(Rank, super::factory::new),
        OperatorName::Rank,
        &[0],
        crate::cases::appended(&[("output", CellKind::Number)]),
        Recipe::Ranks,
    );
}
