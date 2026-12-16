//! Verify the bound cursor against written row ordinals.
use super::interface::{CandidateCursorServicePort, CandidateRowsServicePort};
use super::schema::{BoundScan, CandidatePlan, CandidateScanPath, CandidateStep};
use super::types::Partner;
use crate::compare::types::LiteralWord;
use crate::kernels::concepts::band::schema::PairPhase;
use crate::operands::types::ProbeMark;
use crate::operator_catalog::collections::operators::select::types::Candidates;
use crate::operator_catalog::concepts::select_execution::schema::PairDirection;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::service_test::{Calls, ScanRecorder};
use crate::test_dispatch;
use crate::test_tables::TestTable;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::types::{KeyReach, RowHit, RowNumber};
use ryo_table::table_read::interface::TableReadServicePort;

/// Open the actual cursor loan chosen by the supplied worker.
pub(crate) fn open_cursor<'a, W, S>(
    worker: &'a W,
    inputs: &'a [S],
    plan: CandidatePlan<'_>,
) -> Result<W::CandidateCursor<'a, S>, OperatorFault>
where
    W: CandidateCursorServicePort,
    S: TableReadServicePort,
{
    let scan = W::Scan::try_from((inputs, plan))?;
    Ok(W::CandidateCursor::from((worker, scan)))
}

fn check_scan(scan: &mut impl CandidateRowsServicePort) {
    let first = [RowNumber::from(0), RowNumber::from(0)];
    let second = [RowNumber::from(0), RowNumber::from(1)];
    let next_driver = [RowNumber::from(1), RowNumber::from(0)];
    assert_eq!(
        scan.next_candidate(RowHit::Miss),
        CandidateStep::Tuple(first.as_slice())
    );
    assert_eq!(
        scan.next_candidate(RowHit::Miss),
        CandidateStep::Tuple(second.as_slice())
    );
    assert_eq!(
        scan.next_candidate(RowHit::Hit),
        CandidateStep::Tuple(next_driver.as_slice())
    );
    assert_eq!(scan.next_candidate(RowHit::Hit), CandidateStep::Exhausted);
    assert_eq!(scan.next_candidate(RowHit::Miss), CandidateStep::Exhausted);
}

#[test]
fn a_hit_after_a_miss_skips_only_the_remaining_partners() {
    let events = Recorder::default();
    check(&super::factory::new(ScanRecorder {
        scope: "candidate",
        events: events.clone(),
    }));
    assert_eq!(
        events,
        Calls(
            "ryo_operators::operator_catalog::concepts::candidate_cursor::service::open",
            4
        )
    );
}

fn check(worker: &impl CandidateCursorServicePort<Kit = ScanRecorder>) {
    assert_eq!(worker.observer().scope, "candidate");
    let shape = test_dispatch::numeric_shape(1);
    let left = TestTable::from_rows(&shape, &[&[7], &[7]]);
    let right = TestTable::from_rows(&shape, &[&[7], &[7], &[7]]);
    let inputs = [left.reader(), right.reader()];
    let pair = Candidates::Pair {
        left: 0.into(),
        right: 0.into(),
    };
    let request = CandidatePlan {
        candidates: &pair,
        probe: &ProbeMark::Probed(1.into()),
        reaches: [KeyReach::EveryPiece; 2],
        phase: PairPhase::CrossFile,
    };
    let all = CandidatePlan {
        candidates: &Candidates::All,
        ..request
    };
    check_scan(&mut open_cursor(worker, &inputs, request).unwrap());
    check_scan(&mut open_cursor(worker, &inputs, all).unwrap());

    // Opening a second cursor must preserve the first cursor's position and probe mode.
    let mut first = open_cursor(worker, &inputs, request).unwrap();
    assert_eq!(
        first.next_candidate(RowHit::Miss),
        CandidateStep::Tuple(&[0.into(), 0.into()])
    );
    let mut exhaustive = open_cursor(
        worker,
        &inputs,
        CandidatePlan {
            probe: &ProbeMark::Unmarked,
            ..request
        },
    )
    .unwrap();
    assert_eq!(
        exhaustive.next_candidate(RowHit::Miss),
        CandidateStep::Tuple(&[0.into(), 0.into()])
    );
    assert_eq!(
        first.next_candidate(RowHit::Hit),
        CandidateStep::Tuple(&[1.into(), 0.into()])
    );
    assert_eq!(
        exhaustive.next_candidate(RowHit::Hit),
        CandidateStep::Tuple(&[0.into(), 1.into()])
    );
    assert_eq!(first.next_candidate(RowHit::Hit), CandidateStep::Exhausted);
    assert_eq!(
        exhaustive.next_candidate(RowHit::Miss),
        CandidateStep::Tuple(&[0.into(), 2.into()])
    );
}

#[test]
fn piece_lookup_restarts_for_the_next_driver_after_a_hit() {
    let worker = super::factory::new(Off);
    let shape = test_dispatch::numeric_shape(1);
    // The last driver has no partner. A stale piece cursor must not emit a third row.
    let left = TestTable::from_rows(&shape, &[&[7], &[7], &[8]]);
    let right = TestTable::from_rows(&shape, &[&[7][..]; 65]);
    let inputs = [left.reader(), right.reader()];
    let pair = Candidates::Pair {
        left: 0.into(),
        right: 0.into(),
    };
    let scan = CandidatePlan {
        candidates: &pair,
        probe: &ProbeMark::Probed(1.into()),
        reaches: [KeyReach::EveryPiece, KeyReach::FilePieces],
        phase: PairPhase::CrossFile,
    };
    assert!(matches!(
        BoundScan::try_from((inputs.as_slice(), scan)).unwrap().path,
        CandidateScanPath::Pair {
            partner: Partner::Pieces { .. },
            ..
        }
    ));
    check_scan(&mut open_cursor(&worker, &inputs, scan).unwrap());
}

fn check_rows(scan: &mut impl CandidateRowsServicePort, hit: RowHit, expected: &[&[u32]]) {
    let mut previous = RowHit::Miss;
    for &row in expected {
        let ordinals = row.iter().copied().map(RowNumber::from).collect::<Vec<_>>();
        assert_eq!(
            scan.next_candidate(previous),
            CandidateStep::Tuple(ordinals.as_slice())
        );
        previous = hit;
    }
    assert_eq!(scan.next_candidate(previous), CandidateStep::Exhausted);
    assert_eq!(scan.next_candidate(RowHit::Miss), CandidateStep::Exhausted);
}

#[test]
fn pair_access_paths_preserve_order_and_only_stop_after_a_probe_hit() {
    let worker = super::factory::new(Off);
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
        let scan = CandidatePlan {
            candidates: &pair,
            probe: &ProbeMark::Unmarked,
            reaches,
            phase,
        };
        match (phase, reaches[1]) {
            (PairPhase::CrossFile, _) => assert!(matches!(
                BoundScan::try_from((inputs.as_slice(), scan)).unwrap().path,
                CandidateScanPath::Pair {
                    partner: Partner::Linear { .. },
                    ..
                }
            )),
            (_, KeyReach::EveryPiece) => assert!(matches!(
                BoundScan::try_from((inputs.as_slice(), scan)).unwrap().path,
                CandidateScanPath::Pair {
                    partner: Partner::Indexed { .. },
                    ..
                }
            )),
            (_, KeyReach::FilePieces) => assert!(matches!(
                BoundScan::try_from((inputs.as_slice(), scan)).unwrap().path,
                CandidateScanPath::Pair {
                    partner: Partner::Pieces { .. },
                    ..
                }
            )),
        }
        let mut cursor = open_cursor(&worker, &inputs, scan).unwrap();
        check_rows(
            &mut cursor,
            RowHit::Hit,
            &[&[0, 0], &[0, 2], &[2, 3], &[3, 0], &[3, 2]],
        );
        for hit in [RowHit::Hit, RowHit::Miss] {
            let probe = CandidatePlan {
                candidates: &pair,
                probe: &ProbeMark::Probed(0.into()),
                reaches: [reaches[1], reaches[0]],
                phase,
            };
            if reaches[1] == KeyReach::FilePieces {
                assert!(matches!(
                    BoundScan::try_from((reversed.as_slice(), probe))
                        .unwrap()
                        .path,
                    CandidateScanPath::Pair {
                        partner: Partner::Pieces { .. },
                        ..
                    }
                ));
            }
            let mut probed_cursor = open_cursor(&worker, &reversed, probe).unwrap();
            match hit {
                RowHit::Hit => check_rows(&mut probed_cursor, hit, &[&[0, 0], &[3, 2], &[0, 3]]),
                RowHit::Miss => check_rows(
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
    let worker = super::factory::new(Off);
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
            open_cursor(
                &worker,
                &inputs,
                CandidatePlan {
                    candidates: plan,
                    probe: &ProbeMark::Unmarked,
                    reaches: [reach; 2],
                    phase,
                },
            )
            .unwrap()
        };
        check_rows(&mut open(&literal), RowHit::Hit, &[&[0], &[2]]);
        check_rows(&mut open(&member), RowHit::Hit, &[&[0], &[1], &[2]]);
        let invalid = Candidates::Pair {
            left: 0.into(),
            right: 0.into(),
        };
        assert!(matches!(
            open_cursor(
                &worker,
                &inputs,
                CandidatePlan {
                    candidates: &invalid,
                    probe: &ProbeMark::Unmarked,
                    reaches: [reach; 2],
                    phase
                }
            ),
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
    for (direction, source) in [(PairDirection::Forward, 1), (PairDirection::Reversed, 0)] {
        for hit in [RowHit::Hit, RowHit::Miss] {
            let bound = CandidatePlan {
                candidates: &Candidates::All,
                probe: &ProbeMark::Probed(source.into()),
                reaches: [KeyReach::EveryPiece; 2],
                phase: PairPhase::SingleFile,
            };
            let recorded = super::factory::new(kit.clone());
            let mut cursor = open_cursor(&recorded, &inputs, bound).expect("two Cartesian readers");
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
            check_rows(&mut cursor, hit, expected);
        }
    }
    let snapshot = kit.snapshot().expect("closed scans");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::operator_catalog::concepts::candidate_cursor::service::open"];
    assert_eq!(point.calls, 4);
}

#[test]
fn cartesian_scan_with_an_empty_input_never_yields_a_phantom_row() {
    let worker = super::factory::new(Off);
    let shape = test_dispatch::numeric_shape(1);
    let empty = TestTable::from_rows(&shape, &[]);
    let filled = TestTable::from_rows(&shape, &[&[5], &[7]]);
    let empty = empty.reader();
    let filled = filled.reader();
    for inputs in [
        &[empty][..],
        &[empty, filled],
        &[filled, empty],
        &[filled, empty, filled],
    ] {
        let scan = CandidatePlan {
            candidates: &Candidates::All,
            probe: &ProbeMark::Unmarked,
            reaches: [KeyReach::EveryPiece; 2],
            phase: PairPhase::CrossFile,
        };
        check_rows(
            &mut open_cursor(&worker, inputs, scan).unwrap(),
            RowHit::Miss,
            &[],
        );
    }
}

#[test]
fn cartesian_scan_without_sources_yields_one_empty_tuple() {
    let worker = super::factory::new(Off);
    let shape = test_dispatch::numeric_shape(1);
    let fixture = TestTable::from_rows(&shape, &[]);
    let tables = [fixture.reader()];
    let scan = CandidatePlan {
        candidates: &Candidates::All,
        probe: &ProbeMark::Unmarked,
        reaches: [KeyReach::EveryPiece; 2],
        phase: PairPhase::CrossFile,
    };
    check_rows(
        &mut open_cursor(&worker, &tables[..0], scan).unwrap(),
        RowHit::Miss,
        &[&[]],
    );
}

#[test]
fn cartesian_hit_cannot_skip_or_reverse_a_non_pair() {
    let worker = super::factory::new(Off);
    let table = TestTable::from_rows(&test_dispatch::numeric_shape(1), &[&[5], &[7]]);
    let sources = [table.reader(); 3];
    for inputs in [&sources[..1], &sources[..]] {
        let scan = CandidatePlan {
            candidates: &Candidates::All,
            probe: &ProbeMark::Probed(0.into()),
            reaches: [KeyReach::EveryPiece; 2],
            phase: PairPhase::CrossFile,
        };
        let expected: &[&[u32]] = if inputs.len() == 1 {
            &[&[0], &[1]]
        } else {
            &[
                &[0, 0, 0],
                &[0, 0, 1],
                &[0, 1, 0],
                &[0, 1, 1],
                &[1, 0, 0],
                &[1, 0, 1],
                &[1, 1, 0],
                &[1, 1, 1],
            ]
        };
        check_rows(
            &mut open_cursor(&worker, inputs, scan).unwrap(),
            RowHit::Hit,
            expected,
        );
    }
}
