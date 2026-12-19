//! Round-trip payload encoding and decoding for [`ProgramCodecServicePort`].

use super::super::call_args_codec::factory as call_args_codec_factory;
use super::super::call_codec::factory as call_codec_factory;
use super::super::operator_codec::factory as operator_codec_factory;
use super::super::pack_wire::factory as pack_wire_factory;
use super::super::pack_wire::types::WireBytes;
use super::super::prefix_codec::factory as prefix_codec_factory;
use super::super::prefix_pattern_codec::factory as prefix_pattern_codec_factory;
use super::super::prepared_codec::factory as prepared_codec_factory;
use super::super::step_codec::factory as step_codec_factory;
use super::factory;
use super::interface::ProgramCodecServicePort;
use crate::cases_test::pack_cache as fixtures;
use crate::domain::pack_cache::types::PackDecodeFault;
use instrumentation::Off;

/// Verify the [`ProgramCodecServicePort`] contract against any conforming implementation.
fn check(codec: &impl ProgramCodecServicePort) {
    let loaded = fixtures::empty_loaded_rules();
    let encoded = codec
        .encode_programs_payload(&loaded.programs)
        .expect("encode empty programs");
    let decoded = codec
        .decode_programs_payload(WireBytes(&encoded.0))
        .expect("decode empty programs");
    assert!(decoded.plans.is_empty());
    assert!(decoded.catalogs.is_empty());
    assert!(decoded.admitted.is_empty());

    let mut trailing = encoded.0;
    trailing.push(0_u8);
    assert_eq!(
        codec.decode_programs_payload(WireBytes(&trailing)).err(),
        Some(PackDecodeFault::InvalidPayload)
    );
}

#[test]
fn round_trips_and_rejects_trailing_program_payload_bytes() {
    let kit = Off;
    let wire = pack_wire_factory::new(kit);
    let operators = operator_codec_factory::new(wire.clone(), fixtures::shared_catalog(kit), kit);
    let arguments = call_args_codec_factory::new(wire.clone(), operators.clone(), kit);
    let calls = call_codec_factory::new(wire.clone(), operators.clone(), arguments, kit);
    let steps = step_codec_factory::new(wire.clone(), operators.clone(), kit);
    let patterns = prefix_pattern_codec_factory::new(wire.clone(), operators.clone(), kit);
    let prefixes = prefix_codec_factory::new(wire.clone(), operators.clone(), patterns, kit);
    let plans = prepared_codec_factory::new(
        wire.clone(),
        operators.clone(),
        calls.clone(),
        steps,
        prefixes,
        kit,
    );
    let codec = factory::new(
        wire,
        operators,
        calls,
        plans,
        fixtures::snapshots_for(kit),
        kit,
    );
    check(&codec);
}
