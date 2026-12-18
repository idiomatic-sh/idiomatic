//! Unit proofs for [`super::service`] wire encoding, bounds checking, and fail-closed decoding.
use super::interface::PackWireServicePort;
use super::types::{
    WireBytes, WireI64, WireI128, WireLen, WireOwnedBytes, WireStr, WireU16, WireU32, WireU64,
};
use crate::outbound::load::adapters::programs::types::PackDecodeFault;
use instrumentation::Off;
use instrumentation::recording::Recorder;

/// Shared behavioral contract verified for any [`PackWireServicePort`].
fn check(wire: &impl PackWireServicePort) {
    let mut encoded = WireOwnedBytes::default();
    wire.write_u16(&mut encoded, WireU16(0xBEEF_u16));
    wire.write_u32(&mut encoded, WireU32(0x1234_5678_u32));
    wire.write_u64(&mut encoded, WireU64(u64::MAX));
    wire.write_u64_fixed(&mut encoded, WireU64(0xDEAD_BEEF_CAFE_BABE_u64));
    wire.write_i64(&mut encoded, WireI64(i64::MIN));
    wire.write_i64(&mut encoded, WireI64(i64::MAX));
    wire.write_i128(&mut encoded, WireI128(i128::MIN));
    wire.write_bytes(&mut encoded, WireBytes(b"\x00\xff"));
    wire.write_str(&mut encoded, WireStr("hello-wire"));
    let items = [1_u32, 2_u32, 3_u32];
    wire.write_len(&mut encoded, WireLen(items.len()));
    for &val in &items {
        wire.write_u32(&mut encoded, WireU32(val));
    }

    let mut unread = WireBytes(&encoded.0);
    assert_eq!(
        wire.read_u16(&mut unread).expect("u16"),
        WireU16(0xBEEF_u16)
    );
    assert_eq!(
        wire.read_u32(&mut unread).expect("u32"),
        WireU32(0x1234_5678_u32)
    );
    assert_eq!(wire.read_u64(&mut unread).expect("u64"), WireU64(u64::MAX));
    assert_eq!(
        wire.read_u64_fixed(&mut unread).expect("u64_fixed"),
        WireU64(0xDEAD_BEEF_CAFE_BABE_u64)
    );
    assert_eq!(
        wire.read_i64(&mut unread).expect("i64 min"),
        WireI64(i64::MIN)
    );
    assert_eq!(
        wire.read_i64(&mut unread).expect("i64 max"),
        WireI64(i64::MAX)
    );
    assert_eq!(
        wire.read_i128(&mut unread).expect("i128 min"),
        WireI128(i128::MIN)
    );
    assert_eq!(wire.read_bytes(&mut unread).expect("bytes").0, b"\x00\xff");
    assert_eq!(
        wire.read_string(&mut unread).expect("string").0,
        "hello-wire"
    );
    let header = wire.read_vec_header(&mut unread).expect("vec header");
    let mut list = Vec::with_capacity(header.prealloc.0);
    for _ in 0..header.count.0 {
        list.push(wire.read_u32(&mut unread).expect("u32 item").0);
    }
    assert_eq!(list, vec![1_u32, 2_u32, 3_u32]);
    wire.check_exhausted(unread).expect("no trailing bytes");

    // Trailing byte must fail.
    let mut extra = encoded.0;
    extra.push(0_u8);
    let mut trailing = WireBytes(&extra);
    let _first = wire.read_u16(&mut trailing).expect("u16");
    assert_eq!(
        wire.check_exhausted(trailing).unwrap_err(),
        PackDecodeFault::InvalidPayload
    );

    // Forged huge length prefix must fail without OOM.
    let mut forged = WireOwnedBytes::default();
    wire.write_u64(&mut forged, WireU64(u64::MAX));
    let mut oversized = WireBytes(&forged.0);
    assert_eq!(
        wire.read_vec_header(&mut oversized).unwrap_err(),
        PackDecodeFault::InvalidPayload
    );

    // Invalid UTF-8 bytes must fail.
    let mut bad_utf8 = WireOwnedBytes::default();
    wire.write_bytes(&mut bad_utf8, WireBytes(&[0xFF_u8, 0xFE_u8]));
    let mut invalid_text = WireBytes(&bad_utf8.0);
    assert_eq!(
        wire.read_string(&mut invalid_text).unwrap_err(),
        PackDecodeFault::InvalidPayload
    );

    // Non-canonical varint (redundant trailing zero byte) must fail.
    let mut non_canonical = WireBytes(&[0x80_u8, 0x00_u8]);
    assert_eq!(
        wire.read_u64(&mut non_canonical).unwrap_err(),
        PackDecodeFault::InvalidPayload
    );

    // Forged multi-byte element count caps eager preallocation and fails cleanly on decode.
    let mut amplified = WireOwnedBytes::default();
    wire.write_u64(&mut amplified, WireU64(2_000_u64));
    amplified.0.resize(2_048_usize, 0_u8);
    let mut truncated = WireBytes(&amplified.0);
    let amp_header = wire.read_vec_header(&mut truncated).expect("capped header");
    assert!(amp_header.prealloc.0 <= 1_024_usize);
    let mut decoded_err = None;
    for _ in 0..amp_header.count.0 {
        if let Err(err) = wire.read_i128(&mut truncated) {
            decoded_err = Some(err);
            break;
        }
    }
    assert_eq!(decoded_err, Some(PackDecodeFault::InvalidPayload));
}

#[test]
fn wire_primitives_round_trip_and_reject_truncation_overflow_and_trailing_bytes() {
    let wire = super::factory::new(Off);
    check(&wire);
}

#[test]
fn starts_a_payload_with_the_complete_length_prefixed_pool() {
    let kit = Recorder::default();
    let codec = super::factory::new(kit.clone());
    let pool = [0xA5_u8; 128];
    let encoded = codec.writer_with_bytes(WireBytes(&pool));
    assert_eq!(encoded.0.split_at(2), (&[0x80_u8, 1][..], pool.as_slice()));
    let snapshot = kit.snapshot().expect("completed byte pool span");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_query::outbound::load::adapters::programs::concepts::pack_wire::service::writer_with_bytes"];
    assert_eq!(point.calls, 1_u64);
}

#[test]
fn fixed_fields_consume_exactly_their_width_or_leave_truncated_bytes_intact() {
    let wire = super::factory::new(Off);
    let mut unread = WireBytes(&[1, 2, 3, 4, 5, 6, 7, 8, 0xab, 0xcd]);
    assert_eq!(
        wire.read_u64_fixed(&mut unread),
        Ok(WireU64(0x0807_0605_0403_0201))
    );
    assert_eq!(unread, WireBytes(&[0xab, 0xcd]));
    assert_eq!(
        wire.read_u64_fixed(&mut unread),
        Err(PackDecodeFault::InvalidPayload)
    );
    assert_eq!(unread, WireBytes(&[0xab, 0xcd]));
}

#[test]
fn truncated_string_consumes_only_its_length_prefix() {
    let wire = super::factory::new(Off);
    let mut unread = WireBytes(&[0x80, 0x01, b'a', b'b']);
    assert_eq!(
        wire.read_string(&mut unread),
        Err(PackDecodeFault::InvalidPayload)
    );
    assert_eq!(unread, WireBytes(b"ab"));
}
