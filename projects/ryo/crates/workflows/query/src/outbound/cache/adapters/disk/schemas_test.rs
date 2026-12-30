//! Wire codec and schema validation proofs for the packed disk warm-cache adapter.

use super::super::constants::{HEADER_PREFIX, HIT_BYTES, TAG_ACCEPTED};
use super::super::schemas::{
    self, CacheWireSchemaError, DiagSpanSchema, DirectHitSchema, FlagByteSchema,
};
use super::super::types::{OutcomeTag, PendingOutcome, SpillFileRef};
use super::super::writer;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::outbound::cache::constants::{
    DEFAULT_MAX_ENTRIES, DEFAULT_MAX_FILE_BYTES, DEFAULT_MAX_HITS_PER_FILE, DEFAULT_MAX_PATH_BYTES,
};
use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::types::{
    CacheByteCount, CacheDomainBounds, CacheEntryCap, CacheEntryPath, CacheFileByteCap,
    CacheFileHitCap, CacheKey, CacheKindLimit, CacheLimits, CacheModuleId, CachePathByteCap,
    CacheProgramDigest, CacheRuleLimit, CachedOutcome, SourceSha256,
};
use ryo_language::{ByteSpan, Flag, KindBits, Offset};
use ryo_operators::direct_match::schema::{DirectHit, NodeIdentity, RuleOrdinal};
use std::collections::BTreeMap;
use std::io::{Seek as _, SeekFrom, Write as _};
use std::sync::Arc;

/// Input scenario exercised by the disk wire schema contract table.
#[derive(Clone, Debug)]
enum WireCaseInput {
    /// Decode one wire flag byte.
    FlagByte(u8),
    /// Decode one 22-byte wire hit record.
    HitBytes([u8; HIT_BYTES]),
    /// Decode one 8-byte diagnostic span record.
    DiagBytes([u8; 8]),
    /// Roundtrip a packed `.ryocache` payload under the supplied lookup fingerprint.
    PackedRoundtrip {
        /// Fingerprint queried when indexing the written file.
        lookup_fp: CacheProgramDigest,
    },
    /// Index a corrupted prefix file.
    CorruptPrefix,
}

/// Output produced by [`subject`] for wire schema case assertions.
#[derive(Clone, Debug, PartialEq, Eq)]
enum WireCaseOutput {
    /// Decoded flag value.
    Flag(Flag),
    /// Decoded direct hit record.
    Hit(DirectHit),
    /// Decoded diagnostic byte span.
    Diag(ByteSpan),
    /// Indexed packed file entry tag.
    IndexedTag(OutcomeTag),
}

fn default_limits() -> CacheLimits {
    CacheLimits {
        file_bytes: CacheFileByteCap(DEFAULT_MAX_FILE_BYTES),
        entries: CacheEntryCap(DEFAULT_MAX_ENTRIES),
        hits_per_file: CacheFileHitCap(DEFAULT_MAX_HITS_PER_FILE),
        path_bytes: CachePathByteCap(DEFAULT_MAX_PATH_BYTES),
    }
}

fn sample_hit_bytes() -> [u8; HIT_BYTES] {
    let mut raw = [0_u8; HIT_BYTES];
    raw[0..4].copy_from_slice(&2_u32.to_le_bytes());
    raw[4..8].copy_from_slice(&1_u32.to_le_bytes());
    raw[8..12].copy_from_slice(&5_u32.to_le_bytes());
    raw[12..14].copy_from_slice(&3_u16.to_le_bytes());
    raw[14..18].copy_from_slice(&1_u32.to_le_bytes());
    raw[18..22].copy_from_slice(&5_u32.to_le_bytes());
    raw
}

fn sample_diag_bytes() -> [u8; 8] {
    let mut raw = [0_u8; 8];
    raw[0..4].copy_from_slice(&4_u32.to_le_bytes());
    raw[4..8].copy_from_slice(&9_u32.to_le_bytes());
    raw
}

fn roundtrip_packed(lookup_fp: CacheProgramDigest) -> Result<WireCaseOutput, CacheError> {
    let write_fp = CacheProgramDigest([9_u8; 32]);
    let domain = CacheDomainBounds {
        rule_count: CacheRuleLimit(4_usize),
        kind_count: CacheKindLimit(8_usize),
    };
    let limits = default_limits();
    let key = CacheKey {
        path: CacheEntryPath(Arc::from("sample.txt")),
        source_len: CacheByteCount(20_u64),
        source_sha256: SourceSha256([3_u8; 32]),
        executable: Flag::Lowered,
        readable: Flag::Raised,
        module: CacheModuleId(Arc::from("mod.sample")),
    };
    let outcome = CachedOutcome::Accepted {
        hits: Arc::from([DirectHit {
            rule: RuleOrdinal(1_usize),
            id: NodeIdentity {
                start: Offset::from(0_u32),
                end: Offset::from(4_u32),
                kind: KindBits::from(1_u16),
            },
            start: Offset::from(0_u32),
            end: Offset::from(4_u32),
        }]),
        diagnostics: Arc::from([]),
    };
    let mut pending = BTreeMap::new();
    pending.insert(key.clone(), PendingOutcome::InMemory(outcome));
    let file = tempfile::tempfile().map_err(|_| CacheError::WriteIo)?;
    let mut reader = file.try_clone().map_err(|_| CacheError::ReadIo)?;
    writer::write_pending_to_file(file, &pending, SpillFileRef::Absent, write_fp, limits)?;
    let _pos = reader
        .seek(SeekFrom::Start(0_u64))
        .map_err(|_| CacheError::ReadIo)?;
    let indexed = schemas::index_cache_file(&reader, lookup_fp, domain, limits)?;
    let entry = indexed.get(&key).ok_or(CacheError::Corrupt)?;
    Ok(WireCaseOutput::IndexedTag(entry.tag))
}

fn subject(input: Input) -> Result<Value, Failure> {
    match input {
        WireCaseInput::FlagByte(byte) => Flag::try_from(FlagByteSchema(byte))
            .map(WireCaseOutput::Flag)
            .map_err(schemas::map_wire_error),
        WireCaseInput::HitBytes(raw) => DirectHit::try_from(DirectHitSchema(raw))
            .map(WireCaseOutput::Hit)
            .map_err(schemas::map_wire_error),
        WireCaseInput::DiagBytes(raw) => ByteSpan::try_from(DiagSpanSchema(raw))
            .map(WireCaseOutput::Diag)
            .map_err(schemas::map_wire_error),
        WireCaseInput::PackedRoundtrip { lookup_fp } => roundtrip_packed(lookup_fp),
        WireCaseInput::CorruptPrefix => {
            let mut bad = tempfile::tempfile().map_err(|_| CacheError::WriteIo)?;
            bad.write_all(&[0_u8; HEADER_PREFIX.len() + 40_usize])
                .map_err(|_| CacheError::WriteIo)?;
            let _pos = bad
                .seek(SeekFrom::Start(0_u64))
                .map_err(|_| CacheError::WriteIo)?;
            let domain = CacheDomainBounds {
                rule_count: CacheRuleLimit(4_usize),
                kind_count: CacheKindLimit(8_usize),
            };
            let _indexed = schemas::index_cache_file(
                &bad,
                CacheProgramDigest([9_u8; 32]),
                domain,
                default_limits(),
            )?;
            Ok(WireCaseOutput::IndexedTag(OutcomeTag(TAG_ACCEPTED)))
        }
    }
}

type Input = WireCaseInput;
type Value = WireCaseOutput;
type Failure = CacheError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("flag_lowered"),
        word: Word::Succeeds,
        input: || WireCaseInput::FlagByte(0_u8),
        expect: Expect::Value(|| WireCaseOutput::Flag(Flag::Lowered)),
    },
    Case {
        name: CaseName("flag_raised"),
        word: Word::Succeeds,
        input: || WireCaseInput::FlagByte(1_u8),
        expect: Expect::Value(|| WireCaseOutput::Flag(Flag::Raised)),
    },
    Case {
        name: CaseName("direct_hit_schema"),
        word: Word::Succeeds,
        input: || WireCaseInput::HitBytes(sample_hit_bytes()),
        expect: Expect::Value(|| {
            WireCaseOutput::Hit(DirectHit {
                rule: RuleOrdinal(2_usize),
                id: NodeIdentity {
                    start: Offset::from(1_u32),
                    end: Offset::from(5_u32),
                    kind: KindBits::from(3_u16),
                },
                start: Offset::from(1_u32),
                end: Offset::from(5_u32),
            })
        }),
    },
    Case {
        name: CaseName("diag_span_schema"),
        word: Word::Succeeds,
        input: || WireCaseInput::DiagBytes(sample_diag_bytes()),
        expect: Expect::Value(|| {
            WireCaseOutput::Diag(ByteSpan {
                start: Offset::from(4_u32),
                end: Offset::from(9_u32),
            })
        }),
    },
    Case {
        name: CaseName("packed_roundtrip"),
        word: Word::Succeeds,
        input: || WireCaseInput::PackedRoundtrip {
            lookup_fp: CacheProgramDigest([9_u8; 32]),
        },
        expect: Expect::Value(|| WireCaseOutput::IndexedTag(OutcomeTag(TAG_ACCEPTED))),
    },
    Case {
        name: CaseName("invalid_flag_byte"),
        word: Word::Refuses,
        input: || WireCaseInput::FlagByte(2_u8),
        expect: Expect::Error(|| schemas::map_wire_error(CacheWireSchemaError::Corrupt)),
    },
    Case {
        name: CaseName("mismatched_fingerprint"),
        word: Word::Refuses,
        input: || WireCaseInput::PackedRoundtrip {
            lookup_fp: CacheProgramDigest([0_u8; 32]),
        },
        expect: Expect::Error(|| CacheError::Corrupt),
    },
    Case {
        name: CaseName("corrupt_prefix"),
        word: Word::Refuses,
        input: || WireCaseInput::CorruptPrefix,
        expect: Expect::Error(|| CacheError::Corrupt),
    },
];

#[test]
fn succeeds() {
    crate::cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    crate::cases::run(CASES, Word::Refuses, subject);
}
