//! What the schemas of this adapter accept and refuse, one row of `CASES` for each input.
use super::super::constants::{CACHE_FILE_HEADER, CHECKSUM_BYTES};
use super::KeptFileSchemaError;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::outbound::cache::constants::MAX_KEPT_SCOPES;
use crate::outbound::cache::types::{
    BuildIdentity, Kept, KeptEntry, KeptKey, KeptRecord, KeptScope, RecordBytes,
};

/// Input payload and expected build identity for one schema round-trip or corruption case.
struct SchemaCaseInput {
    /// Raw checksummed wire bytes.
    bytes: KeptRecord,
    /// Expected build identity verified during decode.
    build: BuildIdentity,
}

/// Input type alias required by the `schemas-test` template.
type Input = SchemaCaseInput;

/// Summary of a decoded [`Kept`] snapshot compared by equality in `CASES`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DecodedSnapshot {
    /// Number of retained scopes.
    count: usize,
    /// First scope key when present.
    first_key: Option<KeptKey>,
    /// Last scope key when present.
    last_key: Option<KeptKey>,
}

/// Decoded snapshot summary returned on accepted inputs.
type Value = DecodedSnapshot;

/// Schema rejection error returned on refused inputs.
type Failure = KeptFileSchemaError;

/// Builds a synthetic scope entry keyed by `seed`.
fn sample_entry(seed: u8) -> KeptEntry {
    KeptEntry {
        key: KeptKey([seed; 16]),
        scope: KeptScope {
            whole: KeptRecord::from(vec![seed; 4]),
        },
    }
}

/// Builds a checksummed wire frame from `body`.
fn frame_body(body: &[u8]) -> KeptRecord {
    let mut framed = blake3::hash(body).as_bytes().to_vec();
    framed.extend_from_slice(body);
    KeptRecord::from(framed)
}

/// The rows of this adapter's cases: valid snapshots and corrupted or mismatched wire inputs.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("empty_snapshot_round_trips"),
        word: Word::Succeeds,
        input: || {
            let build = BuildIdentity::from("build-alpha");
            Input {
                bytes: super::encode_file_bytes(&build, &Kept::default()),
                build,
            }
        },
        expect: Expect::Value(|| DecodedSnapshot {
            count: 0_usize,
            first_key: None,
            last_key: None,
        }),
    },
    Case {
        name: CaseName("populated_snapshot_round_trips"),
        word: Word::Succeeds,
        input: || {
            let build = BuildIdentity::from("build-alpha");
            let populated = Kept {
                scopes: vec![sample_entry(1_u8), sample_entry(2_u8)],
            };
            Input {
                bytes: super::encode_file_bytes(&build, &populated),
                build,
            }
        },
        expect: Expect::Value(|| DecodedSnapshot {
            count: 2_usize,
            first_key: Some(KeptKey([1_u8; 16])),
            last_key: Some(KeptKey([2_u8; 16])),
        }),
    },
    Case {
        name: CaseName("ten_scopes_cap_at_most_recent_eight"),
        word: Word::Succeeds,
        input: || {
            let build = BuildIdentity::from("build-cap");
            let ten = Kept {
                scopes: (0_u8..10_u8).map(sample_entry).collect(),
            };
            Input {
                bytes: super::encode_file_bytes(&build, &ten),
                build,
            }
        },
        expect: Expect::Value(|| DecodedSnapshot {
            count: MAX_KEPT_SCOPES,
            first_key: Some(KeptKey([2_u8; 16])),
            last_key: Some(KeptKey([9_u8; 16])),
        }),
    },
    Case {
        name: CaseName("too_short_payload_refused"),
        word: Word::Refuses,
        input: || Input {
            bytes: KeptRecord::from(vec![0_u8; 10]),
            build: BuildIdentity::from("build-one"),
        },
        expect: Expect::Error(|| KeptFileSchemaError::TooShort),
    },
    Case {
        name: CaseName("corrupted_checksum_refused"),
        word: Word::Refuses,
        input: || {
            let build = BuildIdentity::from("build-one");
            let mut bytes = super::encode_file_bytes(
                &build,
                &Kept {
                    scopes: vec![sample_entry(7_u8)],
                },
            )
            .as_ref()
            .to_vec();
            bytes[0] ^= 0xff_u8;
            Input {
                bytes: KeptRecord::from(bytes),
                build,
            }
        },
        expect: Expect::Error(|| KeptFileSchemaError::ChecksumMismatch),
    },
    Case {
        name: CaseName("different_build_refused"),
        word: Word::Refuses,
        input: || {
            let build = BuildIdentity::from("build-one");
            let bytes = super::encode_file_bytes(
                &build,
                &Kept {
                    scopes: vec![sample_entry(7_u8)],
                },
            );
            Input {
                bytes,
                build: BuildIdentity::from("build-two"),
            }
        },
        expect: Expect::Error(|| KeptFileSchemaError::BuildMismatch),
    },
    Case {
        name: CaseName("invalid_magic_header_refused"),
        word: Word::Refuses,
        input: || {
            let body = Vec::from(*b"NOPE\x01");
            Input {
                bytes: frame_body(&body),
                build: BuildIdentity::from("build-one"),
            }
        },
        expect: Expect::Error(|| KeptFileSchemaError::InvalidHeader),
    },
    Case {
        name: CaseName("altered_header_revision_refused"),
        word: Word::Refuses,
        input: || {
            let mut body = Vec::from(CACHE_FILE_HEADER);
            let last = body.len() - 1_usize;
            body[last] = body[last].wrapping_add(1_u8);
            Input {
                bytes: frame_body(&body),
                build: BuildIdentity::from("build-one"),
            }
        },
        expect: Expect::Error(|| KeptFileSchemaError::InvalidHeader),
    },
    Case {
        name: CaseName("invalid_utf8_build_refused"),
        word: Word::Refuses,
        input: || {
            let mut body = Vec::from(CACHE_FILE_HEADER);
            body.extend_from_slice(&2_u64.to_le_bytes());
            body.extend_from_slice(&[0xff_u8, 0xfe_u8]);
            Input {
                bytes: frame_body(&body),
                build: BuildIdentity::from("build-one"),
            }
        },
        expect: Expect::Error(|| KeptFileSchemaError::InvalidUtf8),
    },
    Case {
        name: CaseName("trailing_bytes_refused"),
        word: Word::Refuses,
        input: || {
            let build = BuildIdentity::from("build-one");
            let valid = super::encode_file_bytes(
                &build,
                &Kept {
                    scopes: vec![sample_entry(7_u8)],
                },
            );
            let mut trailing_body = valid.as_ref()[CHECKSUM_BYTES..].to_vec();
            trailing_body.push(0xaa_u8);
            Input {
                bytes: frame_body(&trailing_body),
                build,
            }
        },
        expect: Expect::Error(|| KeptFileSchemaError::Truncated),
    },
];

/// Converts one wire input through the file cache schema.
fn subject(input: Input) -> Result<Value, Failure> {
    let SchemaCaseInput { bytes, build } = input;
    let kept = super::decode_file_bytes(RecordBytes(bytes.as_ref()), &build)?;
    Ok(DecodedSnapshot {
        count: kept.scopes.len(),
        first_key: kept.scopes.first().map(|entry| entry.key),
        last_key: kept.scopes.last().map(|entry| entry.key),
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

#[test]
fn foreign_build_requires_a_complete_frame_before_replacement() {
    let expected = BuildIdentity::from("current");
    let foreign = BuildIdentity::from("foreign");
    let encoded = super::encode_file_bytes(
        &foreign,
        &Kept {
            scopes: vec![sample_entry(1), sample_entry(2)],
        },
    );
    let body = &encoded.as_ref()[CHECKSUM_BYTES..];
    let decode = |bytes: &[u8]| super::decode_file_bytes(RecordBytes(bytes), &expected);
    assert_eq!(
        decode(encoded.as_ref()),
        Err(KeptFileSchemaError::BuildMismatch)
    );
    for end in CACHE_FILE_HEADER.len()..body.len() {
        assert_eq!(
            decode(frame_body(&body[..end]).as_ref()),
            Err(KeptFileSchemaError::Truncated),
            "cut at byte {end}"
        );
    }
    let mut trailing = body.to_vec();
    trailing.push(0);
    assert_eq!(
        decode(frame_body(&trailing).as_ref()),
        Err(KeptFileSchemaError::Truncated)
    );
}
