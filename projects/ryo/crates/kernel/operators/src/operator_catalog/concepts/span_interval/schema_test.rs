//! Validate the full representable range independently of file allocation.
use super::schema::{CheckedSpan, SpanInterval};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::types::CellWord;

const ORIGIN: &str = "crates/ryo/crates/operators/src/domain/span_between/service_test.rs";

#[test]
fn largest_representable_offsets_fit_a_sufficiently_large_source() {
    crate::cases::check(
        ORIGIN,
        "largest_offsets_never_wrap_when_the_source_holds_them",
        &Ok(u64::MAX),
        &CheckedSpan::try_from(SpanInterval {
            left: u64::MAX.into(),
            right: u64::MAX.into(),
            source_len: usize::MAX.into(),
        })
        .map(|span| u64::from(CellWord::from(span))),
    );
}

#[test]
fn an_inverted_interval_is_rejected_even_with_two_well_formed_spans() {
    let composed = CheckedSpan::try_from(SpanInterval {
        left: ((5_u64 << u32::BITS) | 7).into(),
        right: ((2_u64 << u32::BITS) | 4).into(),
        source_len: 7.into(),
    });
    assert_eq!(composed, Err(OperatorFault::InvalidSpan));
}

#[test]
fn the_last_byte_must_belong_to_the_active_source() {
    let last = u64::from(u32::MAX);
    let right = ((last - 1) << u32::BITS) | last;
    let interval = |length| SpanInterval {
        left: 0_u64.into(),
        right: right.into(),
        source_len: usize::try_from(length).unwrap().into(),
    };
    assert_eq!(
        CheckedSpan::try_from(interval(last)).map(|span| u64::from(CellWord::from(span))),
        Ok(last)
    );
    assert_eq!(
        CheckedSpan::try_from(interval(last - 1)),
        Err(OperatorFault::InvalidSpan)
    );
}
