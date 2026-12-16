//! Verify the bound cursor against written row ordinals.
use super::interface::CandidateCursorServicePort;
use crate::compare::types::LiteralWord;
use crate::kernels::concepts::band::schema::PairPhase;
use crate::operator_catalog::collections::operators::select::types::Candidates;
use crate::operator_catalog::concepts::select_execution::schema::{PairDirection, ProbeMode};
use crate::operator_catalog::errors::OperatorFault;
use crate::test_dispatch;
use crate::test_tables::TestTable;
use ryo_table::table::types::{KeyReach, RowHit};

fn check(mut scan: impl CandidateCursorServicePort, hit: RowHit, expected: &[&[u32]]) {
    let mut previous = RowHit::Miss;
    for &row in expected {
        let tuple = scan
            .next_candidate(previous)
            .unwrap()
            .expect("candidate tuple");
        assert_eq!(
            tuple.iter().copied().map(u32::from).collect::<Vec<_>>(),
            row
        );
        previous = hit;
    }
    assert_eq!(scan.next_candidate(previous), Ok(None));
    assert_eq!(scan.next_candidate(RowHit::Miss), Ok(None));
}

#[test]
fn pair_access_paths_preserve_order_and_only_stop_after_a_probe_hit() {
    let shape = test_dispatch::numeric_shape(1);
    let driver = TestTable::from_rows(&shape, &[&[7], &[u64::MAX], &[3], &[7]]);
    let pair = Candidates::Pair {
        left: 0.into(),
        right: 0.into(),
    };
    for (size, reach) in [
        (4, KeyReach::EveryPiece),
        (17, KeyReach::EveryPiece),
        (17, KeyReach::FilePieces),
    ] {
        let mut rows = vec![&[11_u64][..]; size];
        rows[..4].copy_from_slice(&[&[7], &[u64::MAX], &[7], &[3]]);
        let partner = TestTable::from_rows(&shape, &rows);
        let inputs = [driver.reader(), partner.reader()];
        let reversed = [partner.reader(), driver.reader()];
        let scan = super::factory::new(
            &inputs,
            &pair,
            ProbeMode::Exhaustive,
            PairDirection::Forward,
            [reach; 2],
            PairPhase::SingleFile,
        )
        .unwrap();
        check(
            scan,
            RowHit::Hit,
            &[&[0, 0], &[0, 2], &[2, 3], &[3, 0], &[3, 2]],
        );
        for hit in [RowHit::Hit, RowHit::Miss] {
            let probe = super::factory::new(
                &reversed,
                &pair,
                ProbeMode::StopOnFirst,
                PairDirection::Reversed,
                [reach; 2],
                PairPhase::SingleFile,
            )
            .unwrap();
            match hit {
                RowHit::Hit => check(probe, hit, &[&[0, 0], &[3, 2], &[0, 3]]),
                RowHit::Miss => check(probe, hit, &[&[0, 0], &[2, 0], &[3, 2], &[0, 3], &[2, 3]]),
            }
        }
    }
}

#[test]
fn literal_and_member_scans_emit_source_ordinals_only_once() {
    let shape = test_dispatch::numeric_shape(1);
    for (size, reach) in [
        (4, KeyReach::EveryPiece),
        (18, KeyReach::EveryPiece),
        (18, KeyReach::FilePieces),
    ] {
        let mut rows = vec![&[11_u64][..]; size];
        rows[..4].copy_from_slice(&[&[7], &[3], &[7], &[u64::MAX]]);
        let table = TestTable::from_rows(&shape, &rows);
        let inputs = [table.reader()];
        let literal = Candidates::Literal {
            column: 0.into(),
            key: 7.into(),
        };
        let member = Candidates::Member {
            column: 0.into(),
            keys: [LiteralWord(3), LiteralWord(7)].into(),
        };
        let open = |plan: &Candidates| {
            super::factory::new(
                &inputs,
                plan,
                ProbeMode::Exhaustive,
                PairDirection::Forward,
                [reach; 2],
                PairPhase::SingleFile,
            )
            .unwrap()
        };
        check(open(&literal), RowHit::Hit, &[&[0], &[2]]);
        check(open(&member), RowHit::Hit, &[&[0], &[1], &[2]]);
        let invalid = Candidates::Pair {
            left: 0.into(),
            right: 0.into(),
        };
        assert!(matches!(
            super::factory::new(
                &inputs,
                &invalid,
                ProbeMode::Exhaustive,
                PairDirection::Forward,
                [reach; 2],
                PairPhase::SingleFile
            ),
            Err(OperatorFault::ShapeMismatch)
        ));
    }
}
