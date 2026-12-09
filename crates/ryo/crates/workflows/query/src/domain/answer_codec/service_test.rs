//! Unit tests for pure cached answer framing and deterministic key derivation.

use super::errors::AnswerCodecError;
use super::service::{
    decode_payload, derive_file_key, derive_scope_key, digest_bytes, encode_payload,
};
use super::types::{FileKeySeed, ScopeKeySeed, ScopePayload, UnreadRecord};
use crate::domain::admit::types::FlagState;
use crate::domain::decode::types::{
    Cell, EmittedColumn, EmittedRow, RowKey, SkipReason, Skipped, Slot, Unknown,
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
        rows: vec![EmittedRow {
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
                    value: Slot::Value(Cell::Number(-42_i64)),
                },
                EmittedColumn {
                    name: ColumnName::from("sym".to_owned()),
                    value: Slot::Value(Cell::Symbol("ident".to_owned())),
                },
            ],
        }],
        skipped: vec![Skipped {
            rule: rule_id("rule_b"),
            path: FilePath::from("src/b.txt".to_owned()),
            reason: SkipReason::SyntaxError,
        }],
        unknowns: vec![Unknown {
            rule: rule_id("rule_c"),
            path: FilePath::from("src/c.txt".to_owned()),
            reason: "incomplete facts".to_owned(),
        }],
        unread: vec![UnreadRecord {
            path: FilePath::from("src/d.txt".to_owned()),
            reason: "permission denied".to_owned(),
        }],
    };

    let bytes = encode_payload(&payload);
    let decoded = decode_payload(&bytes);
    assert_eq!(decoded, Ok(payload), "payload must round-trip identically");
}

#[test]
fn rejects_truncated_and_wrong_version_payloads() {
    assert_eq!(
        decode_payload(&[]),
        Err(AnswerCodecError::Truncated),
        "empty buffer is truncated"
    );
    assert_eq!(
        decode_payload(&[99_u8]),
        Err(AnswerCodecError::UnsupportedVersion { version: 99_u8 }),
        "unknown format version is rejected"
    );
}

#[test]
fn scope_and_file_keys_change_on_single_byte_or_mode_edit() {
    let base_file = FileKeySeed {
        path: FilePath::from("a.txt".to_owned()),
        mode_bits: 0o644_u32,
        executable_tag: 0_u8,
        content: digest_bytes(b"hello"),
    };
    let edited_file = FileKeySeed {
        content: digest_bytes(b"hello!"),
        ..base_file.clone()
    };
    let mode_file = FileKeySeed {
        mode_bits: 0o755_u32,
        executable_tag: 1_u8,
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
        languages: vec![("lang".to_owned(), "v1".to_owned(), "cfg".to_owned())],
        source_language: "recognized".to_owned(),
        root: "/repo".to_owned(),
        rules: Vec::new(),
        globs: vec!["**/*".to_owned()],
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
