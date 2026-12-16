//! Check source binding and strategy selection before opening the cursor.
use super::schema::{BoundScan, CandidatePlan, CandidateScanPath};
use super::types::Partner;
use crate::compare::types::LiteralWord;
use crate::kernels::concepts::band::schema::PairPhase;
use crate::operands::types::ProbeMark;
use crate::operator_catalog::collections::operators::select::types::Candidates;
use crate::operator_catalog::concepts::select_execution::schema::{PairDirection, ProbeMode};
use crate::operator_catalog::errors::OperatorFault;
use crate::test_dispatch;
use crate::test_tables::TestTable;
#[cfg(target_pointer_width = "64")]
use crate::test_tables::TestWriter;
#[cfg(target_pointer_width = "64")]
use ryo_table::table::types::CellWord;
use ryo_table::table::types::KeyReach;
#[cfg(target_pointer_width = "64")]
use ryo_table::table_write::interface::TableWriteServicePort as _;
#[cfg(target_pointer_width = "64")]
use std::iter::{self, Empty};

fn pair() -> Candidates {
    Candidates::Pair {
        left: 0.into(),
        right: 0.into(),
    }
}

fn request(candidates: &Candidates) -> CandidatePlan<'_> {
    CandidatePlan {
        candidates,
        probe: &ProbeMark::Unmarked,
        reaches: [KeyReach::EveryPiece; 2],
        phase: PairPhase::CrossFile,
    }
}

#[test]
fn probe_pins_the_driver_at_both_linear_scan_limits() {
    let shape = test_dispatch::numeric_shape(1);
    let predicate = pair();
    // 17 × 4 exceeds the product limit. 8 × 8 reaches it with a larger partner.
    for (driver_count, partner_count) in [(17, 4), (8, 8)] {
        let driver = TestTable::from_rows(&shape, &vec![&[1][..]; driver_count]);
        let other = TestTable::from_rows(&shape, &vec![&[2][..]; partner_count]);
        let inputs = [driver.reader(), other.reader()];
        let probe = ProbeMark::Probed(1.into());
        let scan = BoundScan::try_from((
            inputs.as_slice(),
            CandidatePlan {
                probe: &probe,
                ..request(&predicate)
            },
        ))
        .unwrap();
        assert!(scan.mode == ProbeMode::StopOnFirst);
        let CandidateScanPath::Pair {
            source,
            driving,
            partner: Partner::Linear { rows, .. },
            ..
        } = scan.path
        else {
            panic!("expected a linear partner")
        };
        assert!(std::ptr::eq(source, &raw const inputs[0]));
        assert_eq!(driving, PairDirection::Forward);
        assert_eq!(usize::from(rows.len), partner_count);
        // The partner starts exhausted until the first driver opens a scan.
        assert_eq!(usize::try_from(u32::from(rows.row)).unwrap(), partner_count);
    }
}

#[test]
fn beyond_both_limits_the_probed_side_selects_the_index_scope() {
    let shape = test_dispatch::numeric_shape(1);
    let predicate = pair();
    // One extra partner row, then the smallest product above 64.
    for (driver_count, partner_count) in [(17, 5), (5, 13)] {
        let driver = TestTable::from_rows(&shape, &vec![&[1][..]; driver_count]);
        let other = TestTable::from_rows(&shape, &vec![&[2][..]; partner_count]);
        let inputs = [other.reader(), driver.reader()];
        let probe = ProbeMark::Probed(0.into());
        let scan = BoundScan::try_from((
            inputs.as_slice(),
            CandidatePlan {
                probe: &probe,
                reaches: [KeyReach::FilePieces, KeyReach::EveryPiece],
                ..request(&predicate)
            },
        ))
        .unwrap();
        assert!(scan.mode == ProbeMode::StopOnFirst);
        let CandidateScanPath::Pair {
            source,
            driving,
            partner: Partner::Pieces { reader, .. },
            ..
        } = scan.path
        else {
            panic!("expected piece-local lookups")
        };
        assert!(std::ptr::eq(source, &raw const inputs[1]));
        assert!(std::ptr::eq(reader, &raw const inputs[0]));
        assert_eq!(driving, PairDirection::Reversed);
    }
}

#[test]
fn missing_and_extra_readers_are_shape_faults_before_lookup() {
    let table = TestTable::from_rows(&test_dispatch::numeric_shape(1), &[&[1]]);
    let inputs = [table.reader(), table.reader(), table.reader()];
    let literal = Candidates::Literal {
        column: 0.into(),
        key: 1.into(),
    };
    let member = Candidates::Member {
        column: 0.into(),
        keys: [LiteralWord(1)].into(),
    };
    for (predicate, arity) in [(&literal, 1), (&member, 1), (&pair(), 2)] {
        for count in [arity - 1, arity + 1] {
            assert!(matches!(
                BoundScan::try_from((&inputs[..count], request(predicate))),
                Err(OperatorFault::ShapeMismatch)
            ));
        }
    }
}

#[test]
#[cfg(target_pointer_width = "64")]
fn rejects_a_driver_wider_than_the_row_ordinal_before_opening_its_key() {
    // A zero-column table represents a large cardinality without allocating rows.
    let mut writer = TestWriter::new(&test_dispatch::numeric_shape(0));
    writer.append(
        iter::empty::<Empty<CellWord>>(),
        (1_usize << u32::BITS).into(),
    );
    let oversized = writer.finish();
    let small = TestTable::from_rows(&test_dispatch::numeric_shape(1), &[&[1]]);
    let inputs = [oversized.reader(), small.reader()];
    assert!(matches!(
        BoundScan::try_from((
            inputs.as_slice(),
            CandidatePlan {
                probe: &ProbeMark::Probed(1.into()),
                ..request(&pair())
            }
        )),
        Err(OperatorFault::ShapeMismatch)
    ));
}

#[cfg(target_pointer_width = "64")]
#[test]
fn cartesian_scan_rejects_an_unrepresentable_last_row_before_yielding() {
    let zero_width = |count: usize| {
        let mut writer = TestWriter::new(&test_dispatch::numeric_shape(0));
        writer.append(iter::empty::<Empty<CellWord>>(), count.into());
        writer.finish()
    };
    let limit = 1_usize << u32::BITS;
    let largest = zero_width(limit);
    let too_large = zero_width(limit + 1);
    let maximum_input = [largest.reader()];
    let bound = BoundScan::try_from((maximum_input.as_slice(), request(&Candidates::All))).unwrap();
    assert!(matches!(
        bound.path,
        CandidateScanPath::All(_, PairDirection::Forward)
    ));
    assert!(matches!(
        BoundScan::try_from((
            [largest.reader(), too_large.reader()].as_slice(),
            request(&Candidates::All)
        )),
        Err(OperatorFault::ShapeMismatch)
    ));
    let empty = zero_width(0);
    for sources in [
        [empty.reader(), too_large.reader()],
        [too_large.reader(), empty.reader()],
    ] {
        let scan = BoundScan::try_from((sources.as_slice(), request(&Candidates::All))).unwrap();
        assert!(matches!(scan.path, CandidateScanPath::Empty));
    }
}
