//! Unit tests for pure cached answer framing and deterministic key derivation.

use super::errors::AnswerCodecError;
use super::service::{
    decode_payload, derive_file_key, derive_scope_key, digest_bytes, encode_payload,
};
use super::types::{
    DiscriminantTag, EncodedSlice, ExecutableFlagTag, FileKeySeed, FileModeBits, ScopeKeySeed,
    ScopeLanguageSeed, ScopePayload, SeedText, UnreadRecord,
};
use crate::domain::admit::types::FlagState;
use crate::domain::decode::types::{
    Cell, CellNumber, CellSymbol, EmittedColumn, EmittedRow, RowKey, SkipReason, Skipped, Slot,
    Unknown, UnknownExplanation,
};
use ryo_language::FilePath;
use ryo_plan::{RuleId, WrittenText};
use ryo_relations::NodeId;
use ryo_table::{ByteSpan, ColumnName, Offset};
use ryo_tree::{Line, LineColumn, Place};

/// Builds a valid rule identifier for tests.
fn rule_id(name: &str) -> RuleId {
    RuleId::try_from(WrittenText::from(name.to_owned())).expect("rule id must be valid")
}

#[test]
fn round_trips_complete_scope_payload() {
    let payload = ScopePayload {
        emitted_rows: vec![EmittedRow {
            rule: rule_id("rule_a"),
            subject: Slot::Value(Cell::File(FilePath::from("src/a.txt".to_owned()))),
            key: RowKey(vec![
                Slot::Value(Cell::Node(NodeId::from(99_u64))),
                Slot::Nothing,
            ]),
            place: Place::At {
                line: Line::from(12_u32),
                column: LineColumn::from(3_u32),
            },
            columns: vec![
                EmittedColumn {
                    name: ColumnName::from("span".to_owned()),
                    value: Slot::Value(Cell::Span(ByteSpan {
                        start: Offset::from(1_u32),
                        end: Offset::from(8_u32),
                    })),
                },
                EmittedColumn {
                    name: ColumnName::from("flag".to_owned()),
                    value: Slot::Value(Cell::Flag(FlagState::Raised)),
                },
                EmittedColumn {
                    name: ColumnName::from("num".to_owned()),
                    value: Slot::Value(Cell::Number(CellNumber::from(-42_i64))),
                },
                EmittedColumn {
                    name: ColumnName::from("sym".to_owned()),
                    value: Slot::Value(Cell::Symbol(CellSymbol::from("ident"))),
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
    };

    let bytes = encode_payload(&payload);
    let decoded = decode_payload(EncodedSlice(&bytes.0));
    assert_eq!(decoded, Ok(payload), "payload must round-trip identically");
}

#[test]
fn rejects_truncated_invalid_tag_invalid_utf8_and_invalid_rule_id() {
    assert_eq!(
        decode_payload(EncodedSlice(&[])),
        Err(AnswerCodecError::Truncated),
        "empty buffer is truncated"
    );

    // 1 row, valid rule id "r1", followed by invalid slot tag 99.
    let mut bad_tag = Vec::new();
    bad_tag.extend_from_slice(&1_u64.to_le_bytes());
    bad_tag.extend_from_slice(&2_u64.to_le_bytes());
    bad_tag.extend_from_slice(b"r1");
    bad_tag.push(99_u8);
    assert!(
        matches!(
            decode_payload(EncodedSlice(&bad_tag)),
            Err(AnswerCodecError::InvalidTag {
                tag: DiscriminantTag(99_u8)
            })
        ),
        "unknown discriminant tag must return AnswerCodecError::InvalidTag"
    );

    // 1 row with invalid UTF-8 bytes in the rule identifier.
    let mut bad_utf8 = Vec::new();
    bad_utf8.extend_from_slice(&1_u64.to_le_bytes());
    bad_utf8.extend_from_slice(&2_u64.to_le_bytes());
    bad_utf8.extend_from_slice(&[0xff_u8, 0xfe_u8]);
    assert!(
        matches!(
            decode_payload(EncodedSlice(&bad_utf8)),
            Err(AnswerCodecError::InvalidUtf8)
        ),
        "invalid UTF-8 must return AnswerCodecError::InvalidUtf8"
    );

    // 1 row with an empty rule identifier string (rejected by RuleId::try_from).
    let mut bad_rule = Vec::new();
    bad_rule.extend_from_slice(&1_u64.to_le_bytes());
    bad_rule.extend_from_slice(&0_u64.to_le_bytes());
    assert!(
        matches!(
            decode_payload(EncodedSlice(&bad_rule)),
            Err(AnswerCodecError::InvalidRuleId)
        ),
        "blank rule id must return AnswerCodecError::InvalidRuleId"
    );
}

#[test]
fn scope_and_file_keys_change_on_single_byte_or_mode_edit() {
    let base_file = FileKeySeed {
        path: FilePath::from("a.txt".to_owned()),
        mode: FileModeBits::from(0o644_u32),
        executable: ExecutableFlagTag::from(0_u8),
        content: digest_bytes(EncodedSlice(b"hello")),
    };
    let edited_file = FileKeySeed {
        content: digest_bytes(EncodedSlice(b"hello!")),
        ..base_file.clone()
    };
    let mode_file = FileKeySeed {
        mode: FileModeBits::from(0o755_u32),
        executable: ExecutableFlagTag::from(1_u8),
        ..base_file.clone()
    };

    assert_ne!(
        derive_file_key(&base_file),
        derive_file_key(&edited_file),
        "content edit must change file key"
    );
    assert_ne!(
        derive_file_key(&base_file),
        derive_file_key(&mode_file),
        "permission edit must change file key"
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
        files: vec![base_file],
    };
    let seed_b = ScopeKeySeed {
        files: vec![edited_file],
        ..seed_a.clone()
    };
    assert_eq!(
        derive_scope_key(&seed_a),
        derive_scope_key(&seed_a),
        "scope key is deterministic"
    );
    assert_ne!(
        derive_scope_key(&seed_a),
        derive_scope_key(&seed_b),
        "single-file content edit invalidates scope key"
    );
}
