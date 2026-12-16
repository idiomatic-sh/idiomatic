//! Validate the full representable range independently of file allocation.
use super::schema::SpanInterval;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::types::CellWord;

const ORIGIN: &str = "crates/ryo/crates/operators/src/domain/span_between/service_test.rs";

#[test]
fn largest_representable_offsets_fit_a_sufficiently_large_source() {
    crate::cases::check(
        ORIGIN,
        "largest_offsets_never_wrap_when_the_source_holds_them",
        &Ok(u64::MAX),
        &CellWord::try_from(SpanInterval {
            left: u64::MAX.into(),
            right: u64::MAX.into(),
            source_len: usize::MAX.into(),
        })
        .map(u64::from),
    );
}

#[test]
fn an_inverted_interval_is_rejected_even_with_two_well_formed_spans() {
    let composed = CellWord::try_from(SpanInterval {
        left: ((5_u64 << u32::BITS) | 7).into(),
        right: ((2_u64 << u32::BITS) | 4).into(),
        source_len: 7.into(),
    });
    assert_eq!(composed, Err(OperatorFault::InvalidSpan));
}
