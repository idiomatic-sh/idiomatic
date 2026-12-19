//! Unit tests for pure cached answer framing and deterministic key derivation.
use super::constants::CODEC_HEADER;
use super::errors::AnswerCodecError;
use super::interface::AnswerCodecServicePort;
use super::types::{
    ContentDigest, DiscriminantTag, EncodedSlice, ExecutableFlagTag, FileKeySeed, FileModeBits,
    ReadStateTag, ScopeKeySeed, ScopeLanguageSeed, ScopePayload, SeedText, UnreadRecord,
};
use crate::domain::admit::types::FlagState;
use crate::domain::decode::types::{
    CellNode, CellNumber, CellSymbol, DecodedCell, EmittedColumn, EmittedRow, NodeFile, RowKey,
    SkipReason, Skipped, Slot, Unknown, UnknownExplanation,
};
use instrumentation::Off;
use ryo_language::author::types::{
    DependencyFingerprint, EntryObservation, FilePath, ObservedEntryState, ProjectDependency,
    ProjectDependencyState,
};
use ryo_plan::lower::errors::WrittenText;
use ryo_plan::lower::schema::RuleId;
use ryo_relations::cells::types::NodeId;
use ryo_table::table::types::{ByteSpan, ColumnName, Offset};
use ryo_tree::locate::types::{Line, LineColumn, Place};

/// Builds a valid rule identifier for tests.
fn rule_id(name: &str) -> RuleId {
    RuleId::try_from(WrittenText::from(name.to_owned())).expect("rule id must be valid")
}

/// Builds a comprehensive [`ScopePayload`] covering every cell, skip, observation, and dependency variant.
fn sample_payload() -> ScopePayload {
    ScopePayload {
        emitted_rows: vec![EmittedRow {
            rule: rule_id("rule_a"),
            subject: Slot::Value(DecodedCell::File(FilePath::from("src/a.txt".to_owned()))),
            key: RowKey(vec![
                Slot::Value(DecodedCell::Node(CellNode {
                    id: NodeId::from(99_u64),
                    file: NodeFile::Known(FilePath::from("src/a.txt".to_owned())),
                })),
                Slot::Value(DecodedCell::Node(CellNode {
                    id: NodeId::from(100_u64),
                    file: NodeFile::Unknown,
                })),
                Slot::Nothing,
            ]),
            place: Place::At {
                line: Line::from(12_u32),
                column: LineColumn::from(3_u32),
            },
            columns: vec![
                EmittedColumn {
                    name: ColumnName::from("span".to_owned()),
                    value: Slot::Value(DecodedCell::Span(ByteSpan {
                        start: Offset::from(1_u32),
                        end: Offset::from(8_u32),
                    })),
                },
                EmittedColumn {
                    name: ColumnName::from("flag".to_owned()),
                    value: Slot::Value(DecodedCell::Flag(FlagState::Raised)),
                },
                EmittedColumn {
                    name: ColumnName::from("num".to_owned()),
                    value: Slot::Value(DecodedCell::Number(CellNumber::from(-42_i64))),
                },
                EmittedColumn {
                    name: ColumnName::from("sym".to_owned()),
                    value: Slot::Value(DecodedCell::Symbol(CellSymbol::from("ident"))),
                },
            ],
        }],
        skipped_rules: vec![Skipped {
            rule: rule_id("rule_b"),
            path: FilePath::from("src/b.txt".to_owned()),
            reason: SkipReason::SyntaxError,
        }],
        partial_unknowns: vec![Unknown {
            rule: rule_id("rule_c"),
            path: FilePath::from("src/c.txt".to_owned()),
            explanation: UnknownExplanation::from("incomplete facts"),
        }],
        unread_files: vec![UnreadRecord {
            path: FilePath::from("src/d.txt".to_owned()),
            failure: SeedText::from("permission denied"),
        }],
        observed_entries: vec![
            EntryObservation {
                path: FilePath::from("manifest.txt".to_owned()),
                state: ObservedEntryState::File,
            },
            EntryObservation {
                path: FilePath::from("missing.txt".to_owned()),
                state: ObservedEntryState::Missing,
            },
        ],
        consulted_dependencies: vec![
            ProjectDependency {
                path: FilePath::from("project.marker".to_owned()),
                state: ProjectDependencyState::Present(DependencyFingerprint::from(0x1234_u128)),
            },
            ProjectDependency {
                path: FilePath::from("missing.marker".to_owned()),
                state: ProjectDependencyState::Missing,
            },
        ],
    }
}

/// Shared contract checker exercising payload framing and validation.
fn check(codec: &impl AnswerCodecServicePort) {
    let payload = sample_payload();

    let bytes = codec.encode_payload(&payload);
    let decoded = codec.decode_payload(EncodedSlice(&bytes.0));
    assert_eq!(decoded, Ok(payload), "payload must round-trip identically");

    // Trailing leftover bytes must be rejected.
    let mut with_trailing = bytes.0.clone();
    with_trailing.push(0_u8);
    assert_eq!(
        codec.decode_payload(EncodedSlice(&with_trailing)),
        Err(AnswerCodecError::TrailingBytes),
        "trailing bytes after final field must be rejected"
    );

    // Wrong magic must be rejected.
    let mut bad_magic = bytes.0.clone();
    bad_magic[0] = b'X';
    assert_eq!(
        codec.decode_payload(EncodedSlice(&bad_magic)),
        Err(AnswerCodecError::InvalidHeader),
        "wrong magic header must be rejected"
    );

    // Altered revision byte in header must be rejected.
    let mut bad_revision = bytes.0;
    bad_revision[CODEC_HEADER.len() - 1_usize] =
        CODEC_HEADER[CODEC_HEADER.len() - 1_usize].wrapping_add(1_u8);
    assert_eq!(
        codec.decode_payload(EncodedSlice(&bad_revision)),
        Err(AnswerCodecError::InvalidHeader),
        "mismatched header revision byte must be rejected"
    );
}

#[test]
fn round_trips_complete_scope_payload() {
    let codec = super::factory::new(Off);
    check(&codec);
}

#[test]
fn rejects_truncated_invalid_tag_invalid_utf8_and_invalid_rule_id() {
    let codec = super::factory::new(Off);
    assert_eq!(
        codec.decode_payload(EncodedSlice(&[])),
        Err(AnswerCodecError::Truncated),
        "empty buffer is truncated"
    );

    let header = || Vec::from(CODEC_HEADER);

    // 1 row, valid rule id "r1", followed by invalid slot tag 99.
    let mut bad_tag = header();
    bad_tag.extend_from_slice(&1_u64.to_le_bytes());
    bad_tag.extend_from_slice(&2_u64.to_le_bytes());
    bad_tag.extend_from_slice(b"r1");
    bad_tag.push(99_u8);
    assert!(
        matches!(
            codec.decode_payload(EncodedSlice(&bad_tag)),
            Err(AnswerCodecError::InvalidTag {
                tag: DiscriminantTag(99_u8)
            })
        ),
        "unknown discriminant tag must return AnswerCodecError::InvalidTag"
    );

    // 1 row with invalid UTF-8 bytes in the rule identifier.
    let mut bad_utf8 = header();
    bad_utf8.extend_from_slice(&1_u64.to_le_bytes());
    bad_utf8.extend_from_slice(&2_u64.to_le_bytes());
    bad_utf8.extend_from_slice(&[0xff_u8, 0xfe_u8]);
    assert!(
        matches!(
            codec.decode_payload(EncodedSlice(&bad_utf8)),
            Err(AnswerCodecError::InvalidUtf8)
        ),
        "invalid UTF-8 must return AnswerCodecError::InvalidUtf8"
    );

    // 1 row with an empty rule identifier string (rejected by RuleId::try_from).
    let mut bad_rule = header();
    bad_rule.extend_from_slice(&1_u64.to_le_bytes());
    bad_rule.extend_from_slice(&0_u64.to_le_bytes());
    assert!(
        matches!(
            codec.decode_payload(EncodedSlice(&bad_rule)),
            Err(AnswerCodecError::InvalidRuleId)
        ),
        "blank rule id must return AnswerCodecError::InvalidRuleId"
    );
}

#[test]
fn scope_and_file_keys_change_on_single_byte_mode_state_hosted_or_project_edit() {
    let codec = super::factory::new(Off);
    let base_file = FileKeySeed {
        path: FilePath::from("a.txt".to_owned()),
        mode: FileModeBits::from(0o644_u32),
        executable: ExecutableFlagTag::from(0_u8),
        read_state: ReadStateTag::from(0_u8),
        content: codec.digest_bytes(EncodedSlice(b"hello")),
    };
    let edited_file = FileKeySeed {
        content: codec.digest_bytes(EncodedSlice(b"hello!")),
        ..base_file.clone()
    };
    let mode_file = FileKeySeed {
        mode: FileModeBits::from(0o755_u32),
        executable: ExecutableFlagTag::from(1_u8),
        ..base_file.clone()
    };
    let missing_file = FileKeySeed {
        read_state: ReadStateTag::from(1_u8),
        ..base_file.clone()
    };
    let too_large_file = FileKeySeed {
        read_state: ReadStateTag::from(4_u8),
        ..base_file.clone()
    };

    assert_ne!(
        codec.derive_file_key(&base_file),
        codec.derive_file_key(&edited_file),
        "content edit must change file key"
    );
    assert_ne!(
        codec.derive_file_key(&base_file),
        codec.derive_file_key(&mode_file),
        "permission edit must change file key"
    );
    assert_ne!(
        codec.derive_file_key(&missing_file),
        codec.derive_file_key(&too_large_file),
        "distinct read-failure kinds must produce distinct file keys"
    );

    let seed_a = ScopeKeySeed {
        languages: vec![ScopeLanguageSeed {
            name: SeedText::from("lang"),
            build: SeedText::from("v1"),
            configuration: SeedText::from("cfg"),
        }],
        source_language: SeedText::from("recognized"),
        root: SeedText::from("/repo"),
        rules: Vec::new(),
        globs: vec![SeedText::from("**/*")],
        hosted: vec![codec.digest_bytes(EncodedSlice(b"owners:alice"))],
        project_digest: codec.digest_bytes(EncodedSlice(b"project-a")),
        row_keeping: DiscriminantTag::from(0_u8),
        unclaimed: DiscriminantTag::from(0_u8),
        files: vec![base_file],
    };
    let seed_every_row = ScopeKeySeed {
        row_keeping: DiscriminantTag::from(1_u8),
        ..seed_a.clone()
    };
    let seed_report_unclaimed = ScopeKeySeed {
        unclaimed: DiscriminantTag::from(1_u8),
        ..seed_a.clone()
    };
    let seed_b = ScopeKeySeed {
        files: vec![edited_file],
        ..seed_a.clone()
    };
    let seed_hosted = ScopeKeySeed {
        hosted: vec![codec.digest_bytes(EncodedSlice(b"owners:bob"))],
        ..seed_a.clone()
    };
    let seed_project = ScopeKeySeed {
        project_digest: ContentDigest([0xAA_u8; 32]),
        ..seed_a.clone()
    };
    let key_a = codec.derive_scope_key(&seed_a);
    assert_eq!(
        key_a,
        codec.hash_scope_seed(&seed_a),
        "measured and unmeasured scope seed hashing must produce identical keys"
    );
    let file_key_a = codec.derive_file_key(&seed_a.files[0]);
    assert_eq!(
        file_key_a.0,
        [
            0x5e, 0x2c, 0x42, 0xbb, 0x90, 0xbf, 0xab, 0xb0, 0x7e, 0xaa, 0x30, 0xa7, 0xe0, 0x40,
            0x9a, 0x67,
        ],
        "golden file key digest must stay stable across builds"
    );
    assert_eq!(
        key_a.0,
        [
            0x8b, 0xbe, 0x6b, 0x82, 0x72, 0x59, 0x51, 0x6e, 0x41, 0x54, 0x71, 0x0b, 0xe1, 0x13,
            0x05, 0x69,
        ],
        "golden scope key digest must stay stable across builds"
    );
    assert_ne!(
        key_a,
        codec.derive_scope_key(&seed_b),
        "single-file content edit invalidates scope key"
    );
    assert_ne!(
        key_a,
        codec.derive_scope_key(&seed_hosted),
        "hosted relation row edit invalidates scope key"
    );
    assert_ne!(
        key_a,
        codec.derive_scope_key(&seed_project),
        "project authority edit invalidates scope key"
    );
    assert_ne!(
        key_a,
        codec.derive_scope_key(&seed_every_row),
        "row_keeping policy change invalidates scope key"
    );
    assert_ne!(
        key_a,
        codec.derive_scope_key(&seed_report_unclaimed),
        "unclaimed policy change invalidates scope key"
    );
}
