//! Group aggregation in the operator worker.
#![cfg(test)]
use crate::operator_catalog::collections::operators::project::types::ProjectWriter;
use crate::run::concepts::group_keys::interface::GroupKeysServicePort as _;
use crate::run::concepts::row_groups::schema::Groups;
use crate::run::concepts::row_groups::service_test as grouping;
use crate::test_streams::{node, relation};
use crate::test_tables::TestTable;
use crate::{
    operands::types::CountedRows, operator_catalog::errors::OperatorFault,
    operator_catalog::types::AntijoinArguments, operator_catalog::types::GroupCountArguments,
    operator_catalog::types::GroupDigestArguments, operator_catalog::types::OperatorCall,
    prepare::types::PlanInput, run::types::NodeTable, test_streams, test_worker as run_factory,
};
use instrumentation::Off;
use rustc_hash::FxHasher;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, CellWord, DirectSlice, RowNumber, ShapeColumn};
use std::cell::Cell;
use std::hash::Hasher as _;

#[derive(Clone, Copy)]
struct CountingGroupCursor<'a>(&'a Cell<u32>);

impl ColumnReadServicePort for CountingGroupCursor<'_> {
    fn at(&self, row: RowNumber) -> CellWord {
        self.0.set(self.0.get() + 1);
        u64::from(u32::from(row) % 7).into()
    }
    fn direct_slice(&self) -> DirectSlice<'_> {
        DirectSlice::Translated
    }
}

/// Count actual column accesses during hashing and during equality against the group's first row.
#[test]
fn groups_read_each_key_cell_once_per_insert_and_compare() {
    let hits = Cell::new(0);
    let keys = [CountingGroupCursor(&hits); 3];
    let mut groups = Groups::<()>::default();
    let grouping = crate::run::concepts::row_groups::factory::new(Off, ProjectWriter::default());
    let projected = grouping::project_keys(&grouping, &keys);
    for row in 0_u32..1000 {
        assert_eq!(
            projected.position(&mut groups, row.into()).0,
            usize::try_from(row % 7).unwrap()
        );
    }
    assert_eq!(hits.get(), 3 * 1000 + 2 * 3 * (1000 - 7));
    // Force the same full hash on different rows; two occupied candidates must remain distinct.
    let mut collided = Groups::<()>::default();
    for row in [0_u32, 1, 7, 8] {
        assert_eq!(
            projected
                .position_hashed(
                    &mut collided,
                    row.into(),
                    crate::run::concepts::row_groups::schema::GroupHash(99),
                )
                .0,
            usize::try_from(row % 7).unwrap()
        );
    }
    assert_eq!(
        collided
            .into_iter()
            .map(|record| u32::from(record.first))
            .collect::<Vec<_>>(),
        [0, 1]
    );
}

/// First rows own group order when counts, distinct counts and digests are published.
#[test]
fn groups_answer_as_the_tip() {
    let shape = Shape::from(vec![
        ShapeColumn {
            name: "group".to_owned().into(),
            kind: CellKind::Number,
        },
        ShapeColumn {
            name: "member".to_owned().into(),
            kind: CellKind::Number,
        },
    ]);
    let input = TestTable::from_rows(&shape, &[&[7, 3], &[2, 5], &[7, 3], &[7, 9], &[2, 5]]);
    let keys = vec![String::from("group").into()];
    let count = |distinct| {
        OperatorCall::GroupCount(GroupCountArguments {
            from: 0.into(),
            keys: keys.clone(),
            count: "n".to_owned().into(),
            distinct,
        })
    };
    let digest = OperatorCall::GroupDigest(GroupDigestArguments {
        from: 0.into(),
        keys: keys.clone(),
        distinct: "member".to_owned().into(),
        digest: "digest".to_owned().into(),
        count: "n".to_owned().into(),
    });
    // Independent build-139 recipe: sort unique typed value hashes and feed each to FxHasher.
    let hash = |values: &[i64]| {
        let mut hashes = values
            .iter()
            .map(|value| {
                let mut hasher = FxHasher::default();
                hasher.write_i64(*value);
                hasher.finish()
            })
            .collect::<Vec<_>>();
        hashes.sort_unstable();
        hashes.dedup();
        let mut digest_state = FxHasher::default();
        for value in hashes {
            digest_state.write_u64(value);
        }
        digest_state.finish()
    };
    for (operation, rows) in [
        (count(CountedRows::Every), vec![vec![7, 3], vec![2, 2]]),
        (
            count(CountedRows::Distinct("member".to_owned().into())),
            vec![vec![7, 2], vec![2, 1]],
        ),
        (
            digest,
            vec![vec![7, hash(&[3, 9]), 2], vec![2, hash(&[5]), 1]],
        ),
    ] {
        let mut work = run_factory::restore(
            run_factory::empty_tree(),
            crate::kernel_fixture::symbols(Off),
            &operation,
            [PlanInput::Relation(0.into())],
            std::slice::from_ref(&shape),
            vec![input.clone()],
            Off,
        )
        .unwrap();
        let NodeTable::Materialized(output) = run_factory::execute(&mut work).unwrap() else {
            panic!("missing grouped output")
        };
        assert_eq!(output.rows_as_words(), rows);
    }
}

const SOURCE: &str =
    "crates/ryo/crates/operators/src/inbound/use_cases/run/use_case_test/relational/test.rs";

#[test]
fn succeeds() -> Result<(), OperatorFault> {
    let fixture_words = crate::kernel_fixture::symbols(Off);
    let mut symbols = fixture_words.layer(&FrozenDictionary::default());
    let [r1, r2, alpha, beta] = ["r1", "r2", "a", "b"].map(|name| {
        u64::from(u32::from(
            fixture_words.intern(&mut symbols, name.as_bytes().into()),
        ))
    });
    let anti = OperatorCall::Antijoin(AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["name".to_owned().into()],
        right_on: vec!["name".to_owned().into()],
    });
    let rows = [("r1", "a"), ("r1", "b"), ("r1", "a")];
    let bag = test_streams::relational(
        &[
            (test_streams::equals("name", "b"), vec![relation()]),
            (anti, vec![relation(), node(0)]),
        ],
        &rows,
    )?;
    crate::cases::check(
        SOURCE,
        "antijoin_retains_duplicate_when_rhs_absent_and_skips_present_key",
        &vec![vec![0, r1, alpha], vec![2, r1, alpha]],
        &bag,
    );
    let read_view = test_streams::join(
        "name",
        "name",
        &[
            ("left", "l", "node"),
            ("right", "r", "node"),
            ("name1", "r", "name"),
            ("name2", "l", "name"),
        ],
    );
    let joined = test_streams::relational(
        &[
            (test_streams::project(&["name", "node"]), vec![relation()]),
            (read_view, vec![relation(), node(0)]),
        ],
        &[("r1", "b"), ("r1", "a"), ("r1", "b")],
    )?;
    crate::cases::check(
        SOURCE,
        "joined_rows_preserve_bag_order_duplicate_columns_and_view_mapping",
        &vec![
            vec![0, 0, beta, beta],
            vec![0, 2, beta, beta],
            vec![1, 1, alpha, alpha],
            vec![2, 0, beta, beta],
            vec![2, 2, beta, beta],
        ],
        &joined,
    );
    filtered_joins([r1, r2, alpha, beta])
}

/// Filtering before or after the real join yields the same ordered pairs.
fn filtered_joins([r1, r2, alpha, beta]: [u64; 4]) -> Result<(), OperatorFault> {
    let pairs = [
        ("r1", "a"),
        ("r2", "b"),
        ("r2", "a"),
        ("r1", "b"),
        ("r2", "a"),
        ("r1", "a"),
        ("r2", "b"),
    ];
    let join_views = test_streams::join(
        "name",
        "name",
        &[
            ("left", "l", "node"),
            ("right", "r", "node"),
            ("name", "l", "name"),
            ("left_kind", "l", "kind"),
            ("right_kind", "r", "kind"),
        ],
    );
    let before = test_streams::relational(
        &[
            (test_streams::equals("kind", "r1"), vec![relation()]),
            (test_streams::equals("kind", "r2"), vec![relation()]),
            (join_views.clone(), vec![node(0), node(1)]),
        ],
        &pairs,
    )?;
    let after = test_streams::relational(
        &[
            (join_views, vec![relation(), relation()]),
            (test_streams::equals("left_kind", "r1"), vec![node(0)]),
            (test_streams::equals("right_kind", "r2"), vec![node(1)]),
        ],
        &pairs,
    )?;
    let expected = vec![
        vec![0, 2, alpha, r1, r2],
        vec![0, 4, alpha, r1, r2],
        vec![3, 1, beta, r1, r2],
        vec![3, 6, beta, r1, r2],
        vec![5, 2, alpha, r1, r2],
        vec![5, 4, alpha, r1, r2],
    ];
    assert_eq!(before, expected);
    crate::cases::check(
        SOURCE,
        "a_probe_of_filtered_sides_answers_the_filtered_probe",
        &expected,
        &after,
    );
    Ok(())
}

#[test]
fn refuses() {
    let input = [("r1", "a"), ("r1", "b"), ("r1", "a")];
    let anti = OperatorCall::Antijoin(AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["outside".to_owned().into()],
        right_on: vec!["name".to_owned().into()],
    });
    let missing = |result: Result<Vec<Vec<u64>>, OperatorFault>| match result {
        Err(OperatorFault::NoColumnNamed(detail)) => detail.name.as_ref().to_owned(),
        other => panic!("expected missing column, got {other:?}"),
    };
    for (filter, label) in [
        ("b", "nonempty_right_antijoin_checks_first_missing_key"),
        ("zzz", "empty_right_antijoin_never_reads_invalid_left_key"),
    ] {
        let actual = test_streams::relational(
            &[
                (test_streams::equals("name", filter), vec![relation()]),
                (anti.clone(), vec![relation(), node(0)]),
            ],
            &input,
        );
        crate::cases::check(SOURCE, label, &String::from("outside"), &missing(actual));
    }
    let join_left = test_streams::join("left_missing", "name", &[("out", "l", "node")]);
    let rhs_fault = test_streams::relational(&[(join_left, vec![relation(), relation()])], &input);
    crate::cases::check(
        SOURCE,
        "missing_left_key_is_refused_before_candidate_access",
        &String::from("left_missing"),
        &missing(rhs_fault),
    );
    let join_right = test_streams::join(
        "name",
        "name",
        &[("out", "l", "node"), ("bad", "r", "right_missing")],
    );
    let actual = test_streams::relational(
        &[
            (test_streams::equals("name", "zzz"), vec![relation()]),
            (join_right, vec![relation(), node(0)]),
        ],
        &input,
    );
    crate::cases::check(
        SOURCE,
        "a_join_naming_a_column_past_its_right_rows_is_refused_whatever_its_matches",
        &String::from("right_missing"),
        &missing(actual),
    );
}
