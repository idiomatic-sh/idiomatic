//! Unit proofs for [`super::service`] wire encoding, bounds checking, and fail-closed decoding.
use super::service::{PackWire as _, PackWireService};

use super::types::{WireBytes, WireI64, WireI128, WireStr, WireU16, WireU32, WireU64, WireWriter};
use crate::outbound::load::adapters::programs::types::PackDecodeFault;

#[test]
fn wire_primitives_round_trip_and_reject_truncation_overflow_and_trailing_bytes() {
    let wire = PackWireService::new(instrumentation::Off);
    let mut writer = WireWriter::default();
    wire.write_u16(&mut writer, WireU16(0xBEEF_u16));
    wire.write_u32(&mut writer, WireU32(0x1234_5678_u32));
    wire.write_u64(&mut writer, WireU64(u64::MAX));
    wire.write_u64_fixed(&mut writer, WireU64(0xDEAD_BEEF_CAFE_BABE_u64));
    wire.write_i64(&mut writer, WireI64(i64::MIN));
    wire.write_i64(&mut writer, WireI64(i64::MAX));
    wire.write_i128(&mut writer, WireI128(i128::MIN));
    wire.write_bytes(&mut writer, WireBytes(b"\x00\xff"));
    wire.write_str(&mut writer, WireStr("hello-wire"));
    wire.write_slice(&mut writer, &[1_u32, 2_u32, 3_u32], |buf, &val| {
        wire.write_u32(buf, WireU32(val));
    });

    let mut reader = wire.reader_new(WireBytes(&writer.bytes.0));
    assert_eq!(
        wire.read_u16(&mut reader).expect("u16"),
        WireU16(0xBEEF_u16)
    );
    assert_eq!(
        wire.read_u32(&mut reader).expect("u32"),
        WireU32(0x1234_5678_u32)
    );
    assert_eq!(wire.read_u64(&mut reader).expect("u64"), WireU64(u64::MAX));
    assert_eq!(
        wire.read_u64_fixed(&mut reader).expect("u64_fixed"),
        WireU64(0xDEAD_BEEF_CAFE_BABE_u64)
    );
    assert_eq!(
        wire.read_i64(&mut reader).expect("i64 min"),
        WireI64(i64::MIN)
    );
    assert_eq!(
        wire.read_i64(&mut reader).expect("i64 max"),
        WireI64(i64::MAX)
    );
    assert_eq!(
        wire.read_i128(&mut reader).expect("i128 min"),
        WireI128(i128::MIN)
    );
    assert_eq!(wire.read_bytes(&mut reader).expect("bytes").0, b"\x00\xff");
    assert_eq!(
        wire.read_string(&mut reader).expect("string").0,
        "hello-wire"
    );
    let list = wire
        .read_vec(&mut reader, |cur| wire.read_u32(cur).map(|val| val.0))
        .expect("vec");
    assert_eq!(list, vec![1_u32, 2_u32, 3_u32]);
    wire.finish_reader(&reader).expect("no trailing bytes");

    // Trailing byte must fail.
    let mut extra = writer.bytes.0;
    extra.push(0_u8);
    let mut extra_reader = wire.reader_new(WireBytes(&extra));
    let _first = wire.read_u16(&mut extra_reader).expect("u16");
    assert_eq!(
        wire.finish_reader(&extra_reader).unwrap_err(),
        PackDecodeFault::InvalidPayload
    );

    // Forged huge length prefix must fail without OOM.
    let mut forged = WireWriter::default();
    wire.write_u64(&mut forged, WireU64(u64::MAX));
    let mut forged_reader = wire.reader_new(WireBytes(&forged.bytes.0));
    assert_eq!(
        wire.read_vec(&mut forged_reader, |cur| wire.read_u32(cur))
            .unwrap_err(),
        PackDecodeFault::InvalidPayload
    );

    // Invalid UTF-8 bytes must fail.
    let mut bad_utf8 = WireWriter::default();
    wire.write_bytes(&mut bad_utf8, WireBytes(&[0xFF_u8, 0xFE_u8]));
    let mut utf8_reader = wire.reader_new(WireBytes(&bad_utf8.bytes.0));
    assert_eq!(
        wire.read_string(&mut utf8_reader).unwrap_err(),
        PackDecodeFault::InvalidPayload
    );

    // Non-canonical varint (redundant trailing zero byte) must fail.
    let mut non_canonical = wire.reader_new(WireBytes(&[0x80_u8, 0x00_u8]));
    assert_eq!(
        wire.read_u64(&mut non_canonical).unwrap_err(),
        PackDecodeFault::InvalidPayload
    );

    // Forged multi-byte element count exceeding actual payload fails cleanly without OOM.
    let mut amplified = WireWriter::default();
    wire.write_u64(&mut amplified, WireU64(2_000_u64));
    amplified.bytes.0.resize(2_048_usize, 0_u8);
    let mut amp_reader = wire.reader_new(WireBytes(&amplified.bytes.0));
    assert_eq!(
        wire.read_vec(&mut amp_reader, |cur| wire.read_i128(cur))
            .unwrap_err(),
        PackDecodeFault::InvalidPayload
    );
}

#[test]
fn starts_a_payload_with_the_complete_length_prefixed_pool() {
    let kit = instrumentation::recording::Recorder::default();
    let encoder = PackWireService::new(kit.clone());
    let pool = [0xA5_u8; 128];
    let writer = encoder.writer_with_bytes(WireBytes(&pool));
    assert_eq!(
        writer.bytes.0.split_at(2),
        (&[0x80_u8, 1][..], pool.as_slice())
    );
    let snapshot = kit.snapshot().expect("completed byte pool span");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_query::outbound::load::adapters::programs::concepts::pack_wire::service::writer_with_bytes"];
    assert_eq!(point.calls, 1_u64);
}
