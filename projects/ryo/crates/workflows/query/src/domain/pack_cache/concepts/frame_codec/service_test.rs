//! Round-trip framing and rejection checks for [`FrameCodecServicePort`].

use super::super::super::constants::PACK_FILE_HEADER;
use super::super::super::types::{EncodedPack, PackBuildIdentity, PackFrameFault, PackGroupKey};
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
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::cases_test::pack_cache as fixtures;
use instrumentation::Off;
use ryo_programs::load::types::{ProgramAbsentWordView, ProgramSymbolsView};
use ryo_programs::program_snapshot::interface::ProgramSnapshotServicePort as _;
use ryo_symbols::lookup::types::TextCount;

/// Verify the [`FrameCodecServicePort`] contract against any conforming implementation.
fn check<C>(codec: &C)
where
    C: FrameCodecServicePort,
{
    assert_eq!(C::VERSION.payload.0, *b"PROG3");
    let loaded = fixtures::empty_loaded_rules();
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
        Err(PackFrameFault::InvalidHeader)
    ));
}

#[test]
fn frames_restores_and_rejects_mismatched_packs() {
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
    let snapshots = fixtures::snapshots_for(kit);
    let payload = program_codec_factory::new(wire, operators, calls, plans, snapshots.clone(), kit);
    let codec = factory::new(
        payload,
        move |snapshot| snapshots.restore_programs(snapshot),
        kit,
    );
    check(&codec);
}

/// Input frame and verification identity for one `.ryopack` wire test case.
struct FrameCaseInput {
    /// Raw checksummed `.ryopack` bytes.
    bytes: Vec<u8>,
    /// Expected build identity verified during decode.
    build: PackBuildIdentity,
    /// Expected 32-byte group key verified during decode.
    key: PackGroupKey,
}

/// Summary of a decoded [`ryo_programs::load::types::Programs`] compared by equality in `CASES`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DecodedPackSummary {
    /// Number of interned words in the restored symbol dictionary.
    symbol_count: u64,
    /// Reserved absent word ordinal.
    absent_raw: u32,
}

/// Copies `body` into a raw unchecksummed frame buffer.
fn frame_body(body: &[u8]) -> Vec<u8> {
    body.to_vec()
}

/// Builds a valid encoded `.ryopack` frame for `(build, key)` and returns its frame bytes.
fn valid_frame(build: &PackBuildIdentity, key: PackGroupKey) -> Vec<u8> {
    let loaded = fixtures::empty_loaded_rules();
    fixtures::frame_codec(
        fixtures::shared_catalog(Off),
        fixtures::snapshots_for(Off),
        Off,
    )
    .encode_pack(build, key, &loaded.programs)
    .expect("refusal-free programs encode")
    .0
}

/// Valid and corrupted wire frames proving fail-closed framing invariants.
const CASES: &[Case<FrameCaseInput, DecodedPackSummary, PackFrameFault>] = &[
    Case {
        name: CaseName("valid_pack_round_trips"),
        word: Word::Succeeds,
        input: || {
            let build = PackBuildIdentity::from("build-alpha");
            let key = PackGroupKey([7_u8; 32]);
            FrameCaseInput {
                bytes: valid_frame(&build, key),
                build,
                key,
            }
        },
        expect: Expect::Value(|| DecodedPackSummary {
            symbol_count: 2_u64,
            absent_raw: 1_u32,
        }),
    },
    Case {
        name: CaseName("short_header_frame_refused"),
        word: Word::Refuses,
        input: || FrameCaseInput {
            bytes: vec![0_u8; 3],
            build: PackBuildIdentity::from("build-alpha"),
            key: PackGroupKey([7_u8; 32]),
        },
        expect: Expect::Error(|| PackFrameFault::InvalidHeader),
    },
    Case {
        name: CaseName("wrong_magic_header_refused"),
        word: Word::Refuses,
        input: || FrameCaseInput {
            bytes: frame_body(b"NOPE\x01rest"),
            build: PackBuildIdentity::from("build-alpha"),
            key: PackGroupKey([7_u8; 32]),
        },
        expect: Expect::Error(|| PackFrameFault::InvalidHeader),
    },
    Case {
        name: CaseName("truncated_header_refused"),
        word: Word::Refuses,
        input: || FrameCaseInput {
            bytes: frame_body(&PACK_FILE_HEADER),
            build: PackBuildIdentity::from("build-alpha"),
            key: PackGroupKey([7_u8; 32]),
        },
        expect: Expect::Error(|| PackFrameFault::Truncated),
    },
    Case {
        name: CaseName("invalid_utf8_build_refused"),
        word: Word::Refuses,
        input: || {
            let mut body = PACK_FILE_HEADER.to_vec();
            body.extend_from_slice(&2_u64.to_le_bytes());
            body.extend_from_slice(&[0xFF_u8, 0xFE_u8]);
            FrameCaseInput {
                bytes: frame_body(&body),
                build: PackBuildIdentity::from("build-alpha"),
                key: PackGroupKey([7_u8; 32]),
            }
        },
        expect: Expect::Error(|| PackFrameFault::InvalidUtf8),
    },
    Case {
        name: CaseName("mismatched_build_identity_refused"),
        word: Word::Refuses,
        input: || {
            let build = PackBuildIdentity::from("build-alpha");
            let key = PackGroupKey([7_u8; 32]);
            FrameCaseInput {
                bytes: valid_frame(&build, key),
                build: PackBuildIdentity::from("build-beta"),
                key,
            }
        },
        expect: Expect::Error(|| PackFrameFault::BuildMismatch),
    },
    Case {
        name: CaseName("mismatched_group_key_refused"),
        word: Word::Refuses,
        input: || {
            let build = PackBuildIdentity::from("build-alpha");
            let key = PackGroupKey([7_u8; 32]);
            FrameCaseInput {
                bytes: valid_frame(&build, key),
                build,
                key: PackGroupKey([9_u8; 32]),
            }
        },
        expect: Expect::Error(|| PackFrameFault::KeyMismatch),
    },
    Case {
        name: CaseName("trailing_bytes_after_payload_refused"),
        word: Word::Refuses,
        input: || {
            let build = PackBuildIdentity::from("build-alpha");
            let key = PackGroupKey([7_u8; 32]);
            let mut body = valid_frame(&build, key);
            body.push(0xAA_u8);
            FrameCaseInput {
                bytes: frame_body(&body),
                build,
                key,
            }
        },
        expect: Expect::Error(|| PackFrameFault::InvalidPayload),
    },
    Case {
        name: CaseName("corrupt_varint_payload_refused"),
        word: Word::Refuses,
        input: || {
            let build = PackBuildIdentity::from("build-alpha");
            let key = PackGroupKey([7_u8; 32]);
            let mut body = PACK_FILE_HEADER.to_vec();
            let build_bytes = build.as_ref().as_bytes();
            let build_len = u64::try_from(build_bytes.len()).expect("build len fits u64");
            body.extend_from_slice(&build_len.to_le_bytes());
            body.extend_from_slice(build_bytes);
            body.extend_from_slice(&key.0);
            body.extend_from_slice(&[0xFF_u8, 0xFF_u8]);
            FrameCaseInput {
                bytes: frame_body(&body),
                build,
                key,
            }
        },
        expect: Expect::Error(|| PackFrameFault::InvalidPayload),
    },
];

/// Runs `decode_pack` on one case input and projects its summary.
fn subject(input: FrameCaseInput) -> Result<DecodedPackSummary, PackFrameFault> {
    let FrameCaseInput { bytes, build, key } = input;
    let programs = fixtures::frame_codec(
        fixtures::shared_catalog(Off),
        fixtures::snapshots_for(Off),
        Off,
    )
    .decode_pack(EncodedPack(bytes), &build, key)?;
    Ok(DecodedPackSummary {
        symbol_count: u64::from(TextCount::from(ProgramSymbolsView::from(&programs).0)),
        absent_raw: u32::from(ProgramAbsentWordView::from(&programs).0),
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}
