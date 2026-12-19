//! Check offset addition at both the platform and table limits.
use super::schema::{AbsoluteSpan, MatchRange, RelativeOffsets};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::types::CellWord;

const SPAN: &str =
    "crates/ryo/crates/operators/src/domain/source_matches/service_test/absolute_span/test.rs";
#[test]
fn domain_source_matches_service_test_absolute_span_test_succeeds() {
    for (label, base, range, expected) in [
        (
            "an_occurrence_s_span_is_its_place_past_the_base",
            10,
            3..4,
            0x0000_000d_0000_000e_u64,
        ),
        (
            "an_occurrence_ending_at_the_last_offset_a_span_holds_is_placed",
            4_294_967_293,
            1..2,
            u64::MAX - (1_u64 << u32::BITS),
        ),
    ] {
        crate::cases::check(
            SPAN,
            label,
            &Ok(expected),
            &AbsoluteSpan::try_from(MatchRange(base.into(), RelativeOffsets(range)))
                .map(|span| u64::from(CellWord::from(span))),
        );
    }
}
#[test]
fn domain_source_matches_service_test_absolute_span_test_refuses() {
    for (label, base, range) in [
        (
            "an_occurrence_ending_past_what_a_span_holds_refuses",
            4_294_967_294,
            1..2,
        ),
        (
            "an_occurrence_past_the_platform_s_offsets_refuses",
            usize::MAX,
            0..1,
        ),
    ] {
        crate::cases::check(
            SPAN,
            label,
            &Err(OperatorFault::InvalidSourceMatchSpan),
            &AbsoluteSpan::try_from(MatchRange(base.into(), RelativeOffsets(range))),
        );
    }
}
