//! Round-trip framing and rejection checks for [`FrameCodecServicePort`].

use super::super::call_args_codec::factory as call_args_codec_factory;
use super::super::call_codec::factory as call_codec_factory;
use super::super::operator_codec::factory as operator_codec_factory;
use super::super::pack_wire::factory as pack_wire_factory;
use super::super::prefix_codec::factory as prefix_codec_factory;
use super::super::prefix_pattern_codec::factory as prefix_pattern_codec_factory;
use super::super::prepared_codec::factory as prepared_codec_factory;
use super::super::program_codec::factory as program_codec_factory;
use super::super::step_codec::factory as step_codec_factory;
use super::factory;
use super::interface::FrameCodecServicePort;
use crate::outbound::load::fixtures::fake;
use crate::outbound::load::types::{EncodedPack, PackBuildIdentity, PackFrameFault, PackGroupKey};
use instrumentation::Off;
use ryo_programs::load::types::{ProgramAbsentWordView, ProgramSymbolsView};
use ryo_programs::program_snapshot::interface::ProgramSnapshotServicePort as _;
use ryo_symbols::lookup::types::TextCount;

/// Verify the [`FrameCodecServicePort`] contract against any conforming implementation.
fn check(codec: &impl FrameCodecServicePort) {
    let loaded = fake::empty_loaded_rules();
    let build = PackBuildIdentity::from("frame-test-build");
    let key = PackGroupKey([3_u8; 32]);

    let encoded = codec
        .encode_pack(&build, key, &loaded.programs)
        .expect("encode refusal-free programs");
    let restored = codec
        .decode_pack(encoded.clone(), &build, key)
        .expect("valid frame restores cleanly");
    assert_eq!(
        u64::from(TextCount::from(ProgramSymbolsView::from(&restored).0)),
        u64::from(TextCount::from(
            ProgramSymbolsView::from(&loaded.programs).0
        ))
    );
    assert_eq!(
        u32::from(ProgramAbsentWordView::from(&restored).0),
        u32::from(ProgramAbsentWordView::from(&loaded.programs).0)
    );
    assert!(matches!(
        codec.decode_pack(
            encoded.clone(),
            &PackBuildIdentity::from("other-build"),
            key
        ),
        Err(PackFrameFault::BuildMismatch)
    ));
    assert!(matches!(
        codec.decode_pack(encoded, &build, PackGroupKey([4_u8; 32])),
        Err(PackFrameFault::KeyMismatch)
    ));
    assert!(matches!(
        codec.decode_pack(EncodedPack(vec![0_u8; 4]), &build, key),
        Err(PackFrameFault::TooShort)
    ));
}

#[test]
fn frames_restores_and_rejects_mismatched_packs() {
    let kit = Off;
    let wire = pack_wire_factory::new(kit);
    let operators = operator_codec_factory::new(wire.clone(), fake::shared_catalog(kit), kit);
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
    let snapshots = fake::snapshots_for(kit);
    let payload = program_codec_factory::new(wire, operators, calls, plans, snapshots.clone(), kit);
    let codec = factory::new(
        payload,
        move |snapshot| snapshots.restore_programs(snapshot),
        kit,
    );
    check(&codec);
}
