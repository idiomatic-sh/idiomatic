//! Verify the bound cursor against written row ordinals.
use super::interface::CandidateCursorServicePort;
use super::schema::{BoundScan, Path, Request};
use super::types::Partner;
use crate::compare::types::LiteralWord;
use crate::kernels::concepts::band::schema::PairPhase;
use crate::operator_catalog::collections::operators::select::types::Candidates;
use crate::operator_catalog::concepts::select_execution::schema::{PairDirection, ProbeMode};
use crate::operator_catalog::errors::OperatorFault;
use crate::test_dispatch;
use crate::test_tables::TestTable;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::types::{KeyReach, RowHit};

fn check(scan: &mut impl CandidateCursorServicePort, hit: RowHit, expected: &[&[u32]]) {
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
    // Translated fixture columns use linear access only in the cross-file phase.
    for (size, phase, reaches) in [
        (4, PairPhase::CrossFile, [KeyReach::EveryPiece; 2]),
        (4, PairPhase::SingleFile, [KeyReach::EveryPiece; 2]),
        (17, PairPhase::SingleFile, [KeyReach::EveryPiece; 2]),
        (17, PairPhase::SingleFile, [KeyReach::FilePieces; 2]),
        (
            17,
            PairPhase::SingleFile,
            [KeyReach::EveryPiece, KeyReach::FilePieces],
        ),
        (
            17,
            PairPhase::SingleFile,
            [KeyReach::FilePieces, KeyReach::EveryPiece],
        ),
    ] {
        let mut rows = vec![&[11_u64][..]; size];
        rows[..4].copy_from_slice(&[&[7], &[u64::MAX], &[7], &[3]]);
        let partner = TestTable::from_rows(&shape, &rows);
        let inputs = [driver.reader(), partner.reader()];
        let reversed = [partner.reader(), driver.reader()];
        let scan = BoundScan::try_from(Request {
            inputs: &inputs,
            candidates: &pair,
            mode: ProbeMode::Exhaustive,
            direction: PairDirection::Forward,
            reaches,
            phase,
        })
        .unwrap();
        match (phase, reaches[1]) {
            (PairPhase::CrossFile, _) => assert!(matches!(
                scan.path,
                Path::Pair {
                    partner: Partner::Linear { .. },
                    ..
                }
            )),
            (_, KeyReach::EveryPiece) => assert!(matches!(
                scan.path,
                Path::Pair {
                    partner: Partner::Indexed { .. },
                    ..
                }
            )),
            (_, KeyReach::FilePieces) => assert!(matches!(
                scan.path,
                Path::Pair {
                    partner: Partner::Pieces { .. },
                    ..
                }
            )),
        }
        let mut cursor = super::factory::new(&Off, scan);
        check(
            &mut cursor,
            RowHit::Hit,
            &[&[0, 0], &[0, 2], &[2, 3], &[3, 0], &[3, 2]],
        );
        for hit in [RowHit::Hit, RowHit::Miss] {
            let probe = BoundScan::try_from(Request {
                inputs: &reversed,
                candidates: &pair,
                mode: ProbeMode::StopOnFirst,
                direction: PairDirection::Reversed,
                reaches: [reaches[1], reaches[0]],
                phase,
            })
            .unwrap();
            if reaches[1] == KeyReach::FilePieces {
                assert!(matches!(
                    probe.path,
                    Path::Pair {
                        partner: Partner::Pieces { .. },
                        ..
                    }
                ));
            }
            let mut probed_cursor = super::factory::new(&Off, probe);
            match hit {
                RowHit::Hit => check(&mut probed_cursor, hit, &[&[0, 0], &[3, 2], &[0, 3]]),
                RowHit::Miss => check(
                    &mut probed_cursor,
                    hit,
                    &[&[0, 0], &[2, 0], &[3, 2], &[0, 3], &[2, 3]],
                ),
            }
        }
    }
}

#[test]
fn literal_and_member_scans_emit_source_ordinals_only_once() {
    let shape = test_dispatch::numeric_shape(1);
    for (size, phase, reach) in [
        (4, PairPhase::CrossFile, KeyReach::EveryPiece),
        (4, PairPhase::SingleFile, KeyReach::EveryPiece),
        (18, PairPhase::SingleFile, KeyReach::EveryPiece),
        (18, PairPhase::SingleFile, KeyReach::FilePieces),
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
                &Off,
                BoundScan::try_from(Request {
                    inputs: &inputs,
                    candidates: plan,
                    mode: ProbeMode::Exhaustive,
                    direction: PairDirection::Forward,
                    reaches: [reach; 2],
                    phase,
                })
                .unwrap(),
            )
        };
        check(&mut open(&literal), RowHit::Hit, &[&[0], &[2]]);
        check(&mut open(&member), RowHit::Hit, &[&[0], &[1], &[2]]);
        let invalid = Candidates::Pair {
            left: 0.into(),
            right: 0.into(),
        };
        assert!(matches!(
            BoundScan::try_from(Request {
                inputs: &inputs,
                candidates: &invalid,
                mode: ProbeMode::Exhaustive,
                direction: PairDirection::Forward,
                reaches: [reach; 2],
                phase
            }),
            Err(OperatorFault::ShapeMismatch)
        ));
    }
}

#[test]
fn cartesian_hit_only_skips_the_selected_partner_and_keeps_authored_order() {
    let shape = test_dispatch::numeric_shape(1);
    let left = TestTable::from_rows(&shape, &[&[8], &[9]]);
    let right = TestTable::from_rows(&shape, &[&[5], &[6], &[7]]);
    let inputs = [left.reader(), right.reader()];
    let kit = Recorder::default();
    for direction in [PairDirection::Forward, PairDirection::Reversed] {
        for hit in [RowHit::Hit, RowHit::Miss] {
            let bound = BoundScan::try_from(Request {
                inputs: &inputs,
                candidates: &Candidates::All,
                mode: ProbeMode::StopOnFirst,
                direction,
                reaches: [KeyReach::EveryPiece; 2],
                phase: PairPhase::SingleFile,
            })
            .expect("two Cartesian readers");
            let mut cursor = super::factory::new(&kit, bound);
            let expected: &[&[u32]] = match (direction, hit) {
                (PairDirection::Forward, RowHit::Hit) => &[&[0, 0], &[1, 0]],
                (PairDirection::Reversed, RowHit::Hit) => &[&[0, 0], &[0, 1], &[0, 2]],
                (PairDirection::Forward, RowHit::Miss) => {
                    &[&[0, 0], &[0, 1], &[0, 2], &[1, 0], &[1, 1], &[1, 2]]
                }
                (PairDirection::Reversed, RowHit::Miss) => {
                    &[&[0, 0], &[1, 0], &[0, 1], &[1, 1], &[0, 2], &[1, 2]]
                }
            };
            check(&mut cursor, hit, expected);
        }
    }
    let snapshot = kit.snapshot().expect("closed scans");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::operator_catalog::concepts::candidate_cursor::service::open"];
    assert_eq!(point.calls, 4);
}
