//! Table representation contracts for `cargo kani --tests -p idiomatic-sh-ryo-table`.
//! Consumers depend on this crate. Model their wire formats here using only public
//! table types, and run the same checks on boundary values during ordinary tests.
#![cfg(test)]

use ryo_table::table::types::{ByteSpan, CellWord, Half};

mod spans;

fn span(start: u32, end: u32) -> ByteSpan {
    ByteSpan {
        start: start.into(),
        end: end.into(),
    }
}

fn check_half(raw: u32) {
    let half = Half::from(raw);
    assert_eq!(u32::from(half), raw, "half word");
    assert_eq!(
        usize::from(half),
        usize::try_from(raw).expect("half fits usize")
    );
}

#[cfg(kani)]
#[kani::proof]
fn half_widens_losslessly() {
    check_half(kani::any());
}

// CellsService::to_bits places the start in the high half. Use arithmetic
// to specify that layout independently of the masks used by decode.
fn packed(range: ByteSpan) -> CellWord {
    let high = u64::from(u32::from(range.start));
    let low = u64::from(u32::from(range.end));
    CellWord::from(high * (1_u64 << u32::BITS) + low)
}

fn decoded(word: CellWord) -> ByteSpan {
    let raw = u64::from(word);
    let high = u32::try_from(raw >> u32::BITS).expect("high half");
    let low = u32::try_from(raw & u64::from(u32::MAX)).expect("low half");
    span(high, low)
}

fn check_span(start: u32, end: u32) {
    let range = span(start, end);
    assert_eq!(u32::from(range.start), start, "start offset");
    assert_eq!(u32::from(range.end), end, "end offset");
    assert_eq!(
        range == ByteSpan::NO_SPAN,
        start == u32::MAX && end == 0,
        "missing sentinel"
    );
    assert_eq!(decoded(packed(range)), range, "span round trip");
    assert_eq!(
        packed(range) == packed(ByteSpan::NO_SPAN),
        range == ByteSpan::NO_SPAN,
        "only the sentinel encodes absence"
    );
    if start <= end {
        assert_ne!(range, ByteSpan::NO_SPAN, "ordered span is present");
    }
}

#[cfg(kani)]
#[kani::proof]
fn span_words_preserve_endpoints_and_absence() {
    check_span(kani::any(), kani::any());
}

fn check_word(raw: u64) {
    let word = CellWord::from(raw);
    assert_eq!(u64::from(word), raw, "stored word");
    assert_eq!(packed(decoded(word)), word, "all 64 bits round trip");
    assert_eq!(
        u64::from(word).cast_signed().cast_unsigned(),
        raw,
        "signed cell preserves bits"
    );
}

#[cfg(kani)]
#[kani::proof]
fn every_cell_word_survives_decoding() {
    check_word(kani::any());
}

#[test]
fn half_and_cell_boundaries() {
    for raw in [0, 1, 65_535, 65_536, u32::MAX] {
        check_half(raw);
        check_span(raw, 0);
        check_span(0, raw);
        check_span(raw, raw);
    }
    for raw in [
        0,
        1,
        u64::from(u32::MAX),
        1 << 32_u32,
        1 << 63_u32,
        u64::MAX,
    ] {
        check_word(raw);
    }
}
