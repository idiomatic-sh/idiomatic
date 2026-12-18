//! What the schemas of this adapter accept and refuse, one row of `CASES` for each input.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::outbound::load::types::{LoadPackBytes, LoadPackFault};

/// Input wire payload passed through the `.ryopack` envelope schema.
type Input = LoadPackBytes;

/// Decoded inner frame bytes returned on accepted inputs.
type Value = LoadPackBytes;

/// Schema rejection error returned on refused inputs.
type Failure = LoadPackFault;

/// The rows of this adapter's cases: valid sealed frames and corrupted wire inputs.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("sealed_frame_round_trips"),
        word: Word::Succeeds,
        input: || {
            super::seal_pack(&LoadPackBytes(b"RYPK\x01payload-bytes".to_vec()))
                .expect("seal succeeds")
        },
        expect: Expect::Value(|| LoadPackBytes(b"RYPK\x01payload-bytes".to_vec())),
    },
    Case {
        name: CaseName("short_input_refused"),
        word: Word::Refuses,
        input: || LoadPackBytes(vec![0_u8; 10]),
        expect: Expect::Error(|| LoadPackFault::TooShort),
    },
    Case {
        name: CaseName("corrupt_checksum_refused"),
        word: Word::Refuses,
        input: || {
            let mut flipped =
                super::seal_pack(&LoadPackBytes(b"abc".to_vec())).expect("seal succeeds");
            let last = flipped.0.len() - 1_usize;
            flipped.0[last] ^= 0xFF_u8;
            flipped
        },
        expect: Expect::Error(|| LoadPackFault::ChecksumMismatch),
    },
    Case {
        name: CaseName("invalid_postcard_envelope_refused"),
        word: Word::Refuses,
        input: || {
            let bad_envelope = vec![0xFF_u8; 4];
            let mut bad_checksummed = blake3::hash(&bad_envelope).as_bytes().to_vec();
            bad_checksummed.extend_from_slice(&bad_envelope);
            LoadPackBytes(bad_checksummed)
        },
        expect: Expect::Error(|| LoadPackFault::InvalidPayload),
    },
    Case {
        name: CaseName("trailing_bytes_after_envelope_refused"),
        word: Word::Refuses,
        input: || {
            let valid = super::seal_pack(&LoadPackBytes(b"abc".to_vec())).expect("seal succeeds");
            let mut with_trailing_env = valid.0[32..].to_vec();
            with_trailing_env.push(0xAA_u8);
            let mut with_trailing = blake3::hash(&with_trailing_env).as_bytes().to_vec();
            with_trailing.extend_from_slice(&with_trailing_env);
            LoadPackBytes(with_trailing)
        },
        expect: Expect::Error(|| LoadPackFault::InvalidPayload),
    },
];

/// Converts one sealed wire input through the `.ryopack` schema.
fn subject(input: Input) -> Result<Value, Failure> {
    super::open_pack(input)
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
fn hash_canonical_key_matches_direct_blake3_digest() {
    let key = super::hash_canonical_key(b"canonical-group-bytes");
    assert_eq!(key.0, *blake3::hash(b"canonical-group-bytes").as_bytes());
}
