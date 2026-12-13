//! Unit tests for parse-memory value types and report calculations.

use super::interface::ParseMemoryMetrics as _;
use super::types::{HeapBytes, ParseMemoryMultiplier, ParseMemoryReport};
use ryo_table::Count;

#[test]
fn heap_bytes_and_multiplier_round_trip_and_display() {
    let bytes = HeapBytes::from(4096_usize);
    assert_eq!(usize::from(bytes), 4096_usize);
    assert_eq!(bytes.to_string(), "4096 bytes");

    let mult = ParseMemoryMultiplier::from(25_u32);
    assert_eq!(u32::from(mult), 25_u32);
    assert_eq!(mult.to_string(), "25x");
}

#[test]
fn report_computes_budget_and_multiplier_hundredths() {
    let report = ParseMemoryReport {
        source_bytes: Count::from(200_000_usize),
        peak_heap_bytes: HeapBytes::from(2_850_000_usize),
        element_count: Count::from(12_345_usize),
        max_multiplier: ParseMemoryMultiplier::from(25_u32),
    };
    assert_eq!(report.budget_bytes(), HeapBytes::from(5_000_000_usize));
    assert_eq!(report.multiplier_hundredths(), Count::from(1425_usize));

    let zero_source = ParseMemoryReport {
        source_bytes: Count::from(0_usize),
        peak_heap_bytes: HeapBytes::from(0_usize),
        element_count: Count::from(0_usize),
        max_multiplier: ParseMemoryMultiplier::from(10_u32),
    };
    assert_eq!(zero_source.multiplier_hundredths(), Count::from(0_usize));
}

#[test]
fn report_saturates_an_overflowing_budget() {
    let report = ParseMemoryReport {
        source_bytes: Count::from(usize::MAX),
        peak_heap_bytes: HeapBytes::from(1_usize),
        element_count: Count::from(1_usize),
        max_multiplier: ParseMemoryMultiplier::from(2_u32),
    };
    assert_eq!(report.budget_bytes(), HeapBytes::from(usize::MAX));
}
