//! Wire schema round-trip and corruption rejection proofs for the file cache adapter.

use super::constants::{CHECKSUM_BYTES, FILE_MAGIC};
use super::schemas::{
    CacheFileBytesSchema, KeptFileSchema, KeptFileSchemaError, decode_file_schema,
    encode_file_schema,
};
use crate::outbound::cache::constants::MAX_KEPT_SCOPES;
use crate::outbound::cache::types::{
    BuildIdentity, Kept, KeptEntry, KeptKey, KeptRecord, KeptScope,
};
use std::collections::BTreeMap;

/// Builds a synthetic scope entry keyed by `seed`.
fn sample_entry(seed: u8) -> KeptEntry {
    let mut files = BTreeMap::new();
    let _prev = files.insert(
        KeptKey([seed.wrapping_add(1_u8); 16]),
        KeptRecord::from(vec![seed, seed.wrapping_add(2_u8)]),
    );
    KeptEntry {
        key: KeptKey([seed; 16]),
        scope: KeptScope {
            whole: KeptRecord::from(vec![seed; 4]),
            files,
        },
    }
}

#[test]
fn round_trips_empty_and_nonempty_kept_snapshots() {
    let build = BuildIdentity::from("build-alpha");
    let empty_bytes = encode_file_schema(&build, &Kept::default());
    let decoded_empty = decode_file_schema(&empty_bytes, &build).expect("empty snapshot decodes");
    assert_eq!(
        Kept::try_from(decoded_empty).expect("valid empty Kept"),
        Kept::default()
    );

    let populated = Kept {
        scopes: vec![sample_entry(1_u8), sample_entry(2_u8)],
    };
    let encoded = encode_file_schema(&build, &populated);
    let decoded = decode_file_schema(&encoded, &build).expect("populated snapshot decodes");
    assert_eq!(
        Kept::try_from(decoded).expect("valid populated Kept"),
        populated
    );
}

#[test]
fn try_from_caps_scopes_to_most_recent_eight() {
    let build = BuildIdentity::from("build-cap");
    let scopes: Vec<KeptEntry> = (0_u8..10_u8).map(sample_entry).collect();
    let schema = KeptFileSchema { build, scopes };
    let kept = Kept::try_from(schema).expect("cap succeeds");
    assert_eq!(kept.scopes.len(), MAX_KEPT_SCOPES);
    assert_eq!(kept.scopes[0].key, KeptKey([2_u8; 16]));
    assert_eq!(
        kept.scopes[MAX_KEPT_SCOPES - 1_usize].key,
        KeptKey([9_u8; 16])
    );
}

#[test]
fn rejects_corrupt_magic_checksum_version_build_and_truncation() {
    let build = BuildIdentity::from("build-one");
    let other = BuildIdentity::from("build-two");
    let kept = Kept {
        scopes: vec![sample_entry(7_u8)],
    };
    let valid = encode_file_schema(&build, &kept);

    assert_eq!(
        decode_file_schema(&CacheFileBytesSchema(vec![0_u8; 10]), &build),
        Err(KeptFileSchemaError::TooShort)
    );

    let mut bad_checksum = valid.clone();
    bad_checksum.0[0] ^= 0xff_u8;
    assert_eq!(
        decode_file_schema(&bad_checksum, &build),
        Err(KeptFileSchemaError::ChecksumMismatch)
    );

    assert_eq!(
        decode_file_schema(&valid, &other),
        Err(KeptFileSchemaError::BuildMismatch)
    );

    // Re-checksum a payload with bad magic.
    let mut bad_magic_body = valid.0[CHECKSUM_BYTES..].to_vec();
    bad_magic_body[0] ^= 0x01_u8;
    let mut bad_magic = blake3::hash(&bad_magic_body).as_bytes().to_vec();
    bad_magic.extend_from_slice(&bad_magic_body);
    assert_eq!(
        decode_file_schema(&CacheFileBytesSchema(bad_magic), &build),
        Err(KeptFileSchemaError::BadMagic)
    );

    // Re-checksum a payload with unsupported version.
    let mut bad_ver_body = valid.0[CHECKSUM_BYTES..].to_vec();
    let ver_offset = FILE_MAGIC.len();
    bad_ver_body[ver_offset..ver_offset + 4_usize].copy_from_slice(&99_u32.to_le_bytes());
    let mut bad_ver = blake3::hash(&bad_ver_body).as_bytes().to_vec();
    bad_ver.extend_from_slice(&bad_ver_body);
    assert_eq!(
        decode_file_schema(&CacheFileBytesSchema(bad_ver), &build),
        Err(KeptFileSchemaError::UnsupportedVersion)
    );

    // Re-checksum a payload with invalid UTF-8 build identity.
    let mut bad_utf8_body = Vec::new();
    bad_utf8_body.extend_from_slice(FILE_MAGIC);
    bad_utf8_body.extend_from_slice(&1_u32.to_le_bytes());
    bad_utf8_body.extend_from_slice(&2_u64.to_le_bytes());
    bad_utf8_body.extend_from_slice(&[0xff_u8, 0xfe_u8]);
    let mut bad_utf8 = blake3::hash(&bad_utf8_body).as_bytes().to_vec();
    bad_utf8.extend_from_slice(&bad_utf8_body);
    assert_eq!(
        decode_file_schema(&CacheFileBytesSchema(bad_utf8), &build),
        Err(KeptFileSchemaError::InvalidUtf8)
    );

    // Re-checksum a payload with extra trailing byte.
    let mut trailing_body = valid.0[CHECKSUM_BYTES..].to_vec();
    trailing_body.push(0xaa_u8);
    let mut trailing = blake3::hash(&trailing_body).as_bytes().to_vec();
    trailing.extend_from_slice(&trailing_body);
    assert_eq!(
        decode_file_schema(&CacheFileBytesSchema(trailing), &build),
        Err(KeptFileSchemaError::Truncated)
    );
}
