//! Unit tests for the measured table primitives service.

use super::interface::TableServicePort;
use super::types::{ByteSpan, Offset};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use std::thread;

/// Verify byte-span construction through the public contract.
fn check(service: &impl TableServicePort) {
    let start = Offset::from(4_u32);
    let end = Offset::from(10_u32);
    assert_eq!(service.byte_span(start, end), ByteSpan { start, end });
}

#[test]
fn constructs_byte_span_through_contract() {
    let service = super::factory::new(Off);
    check(&service);
}

#[test]
fn records_table_measurement_points() {
    let recorder = Recorder::default();
    let service = super::factory::new(recorder.clone());
    check(&service);

    let snapshot = match recorder.snapshot() {
        Ok(snapshot) => snapshot,
        Err(err) => panic!("recorder snapshot failed: {err:?}"),
    };
    let points = &snapshot.threads[&thread::current().id()].points;
    assert_eq!(points["table.byte_span"].calls, 1);
}
