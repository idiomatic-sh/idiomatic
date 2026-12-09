//! Pure length-prefixed framing and BLAKE3 digest derivation for cached query payloads.

use super::constants::{
    DIGEST_KEY_BYTES, FORMAT_VERSION, TAG_CELL_FILE, TAG_CELL_FLAG, TAG_CELL_NODE, TAG_CELL_NUMBER,
    TAG_CELL_SPAN, TAG_CELL_SYMBOL, TAG_PLACE_AT, TAG_PLACE_MISSING, TAG_SKIP_EXCLUDED,
    TAG_SKIP_OTHER, TAG_SKIP_SYNTAX, TAG_SKIP_UNCLAIMED, TAG_SLOT_NOTHING,
};
use super::errors::AnswerCodecError;
use super::types::{
    ContentDigest, DigestKey, FileKeySeed, ScopeKeySeed, ScopePayload, UnreadRecord,
};
use crate::domain::admit::types::FlagState;
use crate::domain::decode::types::{
    Cell, EmittedColumn, EmittedRow, RowKey, SkipReason, Skipped, Slot, Unknown,
};
use ryo_language::FilePath;
use ryo_plan::{RuleId, WrittenText};
use ryo_relations::NodeId;
use ryo_table::{ByteSpan, ColumnName, Offset};
use ryo_tree::{Line, LineColumn, Place};

/// Appends one length-prefixed byte slice (`u64` little-endian length followed by raw bytes).
fn write_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    let len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(bytes);
}

/// Appends one `u64` little-endian integer.
fn write_u64(out: &mut Vec<u8>, value: u64) {
    out.extend_from_slice(&value.to_le_bytes());
}

/// Appends one `u32` little-endian integer.
fn write_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

/// Appends one `Slot` in tagged length-prefixed form.
fn write_slot(out: &mut Vec<u8>, slot: &Slot) {
    match slot {
        Slot::Nothing => out.push(TAG_SLOT_NOTHING),
        Slot::Value(Cell::File(path)) => {
            out.push(TAG_CELL_FILE);
            write_bytes(out, path.as_ref().as_bytes());
        }
        Slot::Value(Cell::Node(node)) => {
            out.push(TAG_CELL_NODE);
            write_u64(out, u64::from(*node));
        }
        Slot::Value(Cell::Span(span)) => {
            out.push(TAG_CELL_SPAN);
            write_u32(out, u32::from(span.start));
            write_u32(out, u32::from(span.end));
        }
        Slot::Value(Cell::Symbol(text)) => {
            out.push(TAG_CELL_SYMBOL);
            write_bytes(out, text.as_bytes());
        }
        Slot::Value(Cell::Number(number)) => {
            out.push(TAG_CELL_NUMBER);
            write_u64(out, number.cast_unsigned());
        }
        Slot::Value(Cell::Flag(flag)) => {
            out.push(TAG_CELL_FLAG);
            out.push(match flag {
                FlagState::Lowered => 0_u8,
                FlagState::Raised => 1_u8,
            });
        }
    }
}

/// Appends one [`Place`].
fn write_place(out: &mut Vec<u8>, place: Place) {
    match place {
        Place::Missing => out.push(TAG_PLACE_MISSING),
        Place::At { line, column } => {
            out.push(TAG_PLACE_AT);
            write_u32(out, u32::from(line));
            write_u32(out, u32::from(column));
        }
    }
}

/// Encodes a [`ScopePayload`] into an owned length-prefixed byte buffer.
#[must_use]
pub fn encode_payload(payload: &ScopePayload) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(FORMAT_VERSION);

    write_u64(
        &mut out,
        u64::try_from(payload.rows.len()).unwrap_or(u64::MAX),
    );
    for row in &payload.rows {
        let rule_text = row.rule.to_string();
        write_bytes(&mut out, rule_text.as_bytes());
        write_slot(&mut out, &row.subject);
        write_u64(&mut out, u64::try_from(row.key.0.len()).unwrap_or(u64::MAX));
        for key_slot in &row.key.0 {
            write_slot(&mut out, key_slot);
        }
        write_place(&mut out, row.place);
        write_u64(
            &mut out,
            u64::try_from(row.columns.len()).unwrap_or(u64::MAX),
        );
        for col in &row.columns {
            write_bytes(&mut out, col.name.as_ref().as_bytes());
            write_slot(&mut out, &col.value);
        }
    }

    write_u64(
        &mut out,
        u64::try_from(payload.skipped.len()).unwrap_or(u64::MAX),
    );
    for skip in &payload.skipped {
        let rule_text = skip.rule.to_string();
        write_bytes(&mut out, rule_text.as_bytes());
        write_bytes(&mut out, skip.path.as_ref().as_bytes());
        match &skip.reason {
            SkipReason::SyntaxError => out.push(TAG_SKIP_SYNTAX),
            SkipReason::UnclaimedLanguage => out.push(TAG_SKIP_UNCLAIMED),
            SkipReason::ExcludedByGlob => out.push(TAG_SKIP_EXCLUDED),
            SkipReason::Other(text) => {
                out.push(TAG_SKIP_OTHER);
                write_bytes(&mut out, text.as_bytes());
            }
        }
    }

    write_u64(
        &mut out,
        u64::try_from(payload.unknowns.len()).unwrap_or(u64::MAX),
    );
    for unknown in &payload.unknowns {
        let rule_text = unknown.rule.to_string();
        write_bytes(&mut out, rule_text.as_bytes());
        write_bytes(&mut out, unknown.path.as_ref().as_bytes());
        write_bytes(&mut out, unknown.reason.as_bytes());
    }

    write_u64(
        &mut out,
        u64::try_from(payload.unread.len()).unwrap_or(u64::MAX),
    );
    for unread in &payload.unread {
        write_bytes(&mut out, unread.path.as_ref().as_bytes());
        write_bytes(&mut out, unread.reason.as_bytes());
    }

    out
}

/// Reads one byte from `bytes` starting at `*offset`.
fn read_u8(bytes: &[u8], offset: &mut usize) -> Result<u8, AnswerCodecError> {
    let value = bytes
        .get(*offset)
        .copied()
        .ok_or(AnswerCodecError::Truncated)?;
    *offset = offset.saturating_add(1_usize);
    Ok(value)
}

/// Reads a `u32` little-endian integer.
fn read_u32(bytes: &[u8], offset: &mut usize) -> Result<u32, AnswerCodecError> {
    let end = offset
        .checked_add(4_usize)
        .ok_or(AnswerCodecError::Truncated)?;
    let slice = bytes.get(*offset..end).ok_or(AnswerCodecError::Truncated)?;
    let Ok(fixed): Result<[u8; 4], _> = slice.try_into() else {
        return Err(AnswerCodecError::Truncated);
    };
    *offset = end;
    Ok(u32::from_le_bytes(fixed))
}

/// Reads a `u64` little-endian integer.
fn read_u64(bytes: &[u8], offset: &mut usize) -> Result<u64, AnswerCodecError> {
    let end = offset
        .checked_add(8_usize)
        .ok_or(AnswerCodecError::Truncated)?;
    let slice = bytes.get(*offset..end).ok_or(AnswerCodecError::Truncated)?;
    let Ok(fixed): Result<[u8; 8], _> = slice.try_into() else {
        return Err(AnswerCodecError::Truncated);
    };
    *offset = end;
    Ok(u64::from_le_bytes(fixed))
}

/// Reads a `usize` count encoded as a `u64` little-endian integer.
fn read_count(bytes: &[u8], offset: &mut usize) -> Result<usize, AnswerCodecError> {
    let raw = read_u64(bytes, offset)?;
    let Ok(count) = usize::try_from(raw) else {
        return Err(AnswerCodecError::Truncated);
    };
    Ok(count)
}

/// Reads a length-prefixed UTF-8 string.
fn read_string(bytes: &[u8], offset: &mut usize) -> Result<String, AnswerCodecError> {
    let len = read_count(bytes, offset)?;
    let end = offset.checked_add(len).ok_or(AnswerCodecError::Truncated)?;
    let slice = bytes.get(*offset..end).ok_or(AnswerCodecError::Truncated)?;
    *offset = end;
    let Ok(text) = core::str::from_utf8(slice) else {
        return Err(AnswerCodecError::InvalidUtf8);
    };
    Ok(text.to_owned())
}

/// Reads a length-prefixed rule identifier.
fn read_rule_id(bytes: &[u8], offset: &mut usize) -> Result<RuleId, AnswerCodecError> {
    let raw = read_string(bytes, offset)?;
    let Ok(rule) = RuleId::try_from(WrittenText::from(raw)) else {
        return Err(AnswerCodecError::InvalidRuleId);
    };
    Ok(rule)
}

/// Reads one tagged [`Slot`].
fn read_slot(bytes: &[u8], offset: &mut usize) -> Result<Slot, AnswerCodecError> {
    let tag = read_u8(bytes, offset)?;
    match tag {
        TAG_SLOT_NOTHING => Ok(Slot::Nothing),
        TAG_CELL_FILE => Ok(Slot::Value(Cell::File(FilePath::from(read_string(
            bytes, offset,
        )?)))),
        TAG_CELL_NODE => Ok(Slot::Value(Cell::Node(NodeId::from(read_u64(
            bytes, offset,
        )?)))),
        TAG_CELL_SPAN => {
            let start = Offset::from(read_u32(bytes, offset)?);
            let end = Offset::from(read_u32(bytes, offset)?);
            Ok(Slot::Value(Cell::Span(ByteSpan { start, end })))
        }
        TAG_CELL_SYMBOL => Ok(Slot::Value(Cell::Symbol(read_string(bytes, offset)?))),
        TAG_CELL_NUMBER => Ok(Slot::Value(Cell::Number(
            read_u64(bytes, offset)?.cast_signed(),
        ))),
        TAG_CELL_FLAG => {
            let raw = read_u8(bytes, offset)?;
            let flag = match raw {
                0_u8 => FlagState::Lowered,
                1_u8 => FlagState::Raised,
                other => return Err(AnswerCodecError::InvalidTag { tag: other }),
            };
            Ok(Slot::Value(Cell::Flag(flag)))
        }
        other => Err(AnswerCodecError::InvalidTag { tag: other }),
    }
}

/// Reads one [`Place`].
fn read_place(bytes: &[u8], offset: &mut usize) -> Result<Place, AnswerCodecError> {
    let tag = read_u8(bytes, offset)?;
    match tag {
        TAG_PLACE_MISSING => Ok(Place::Missing),
        TAG_PLACE_AT => {
            let line = Line::from(read_u32(bytes, offset)?);
            let column = LineColumn::from(read_u32(bytes, offset)?);
            Ok(Place::At { line, column })
        }
        other => Err(AnswerCodecError::InvalidTag { tag: other }),
    }
}

/// Decodes a [`ScopePayload`] from framed bytes written by [`encode_payload`].
///
/// # Errors
///
/// Returns [`AnswerCodecError`] if the buffer is truncated, has an unsupported version, invalid
/// discriminant tag, invalid UTF-8, or invalid rule identifier.
pub fn decode_payload(bytes: &[u8]) -> Result<ScopePayload, AnswerCodecError> {
    let mut offset = 0_usize;
    let version = read_u8(bytes, &mut offset)?;
    if version != FORMAT_VERSION {
        return Err(AnswerCodecError::UnsupportedVersion { version });
    }

    let row_count = read_count(bytes, &mut offset)?;
    let mut rows = Vec::with_capacity(row_count.min(1024_usize));
    for _ in 0_usize..row_count {
        let rule = read_rule_id(bytes, &mut offset)?;
        let subject = read_slot(bytes, &mut offset)?;
        let key_len = read_count(bytes, &mut offset)?;
        let mut key_slots = Vec::with_capacity(key_len.min(64_usize));
        for _ in 0_usize..key_len {
            key_slots.push(read_slot(bytes, &mut offset)?);
        }
        let place = read_place(bytes, &mut offset)?;
        let col_count = read_count(bytes, &mut offset)?;
        let mut columns = Vec::with_capacity(col_count.min(64_usize));
        for _ in 0_usize..col_count {
            let name = ColumnName::from(read_string(bytes, &mut offset)?);
            let value = read_slot(bytes, &mut offset)?;
            columns.push(EmittedColumn { name, value });
        }
        rows.push(EmittedRow {
            rule,
            subject,
            key: RowKey(key_slots),
            place,
            columns,
        });
    }

    let skip_count = read_count(bytes, &mut offset)?;
    let mut skipped = Vec::with_capacity(skip_count.min(1024_usize));
    for _ in 0_usize..skip_count {
        let rule = read_rule_id(bytes, &mut offset)?;
        let path = FilePath::from(read_string(bytes, &mut offset)?);
        let reason_tag = read_u8(bytes, &mut offset)?;
        let reason = match reason_tag {
            TAG_SKIP_SYNTAX => SkipReason::SyntaxError,
            TAG_SKIP_UNCLAIMED => SkipReason::UnclaimedLanguage,
            TAG_SKIP_EXCLUDED => SkipReason::ExcludedByGlob,
            TAG_SKIP_OTHER => SkipReason::Other(read_string(bytes, &mut offset)?),
            other => return Err(AnswerCodecError::InvalidTag { tag: other }),
        };
        skipped.push(Skipped { rule, path, reason });
    }

    let unknown_count = read_count(bytes, &mut offset)?;
    let mut unknowns = Vec::with_capacity(unknown_count.min(1024_usize));
    for _ in 0_usize..unknown_count {
        let rule = read_rule_id(bytes, &mut offset)?;
        let path = FilePath::from(read_string(bytes, &mut offset)?);
        let reason = read_string(bytes, &mut offset)?;
        unknowns.push(Unknown { rule, path, reason });
    }

    let unread_count = read_count(bytes, &mut offset)?;
    let mut unread = Vec::with_capacity(unread_count.min(1024_usize));
    for _ in 0_usize..unread_count {
        let path = FilePath::from(read_string(bytes, &mut offset)?);
        let reason = read_string(bytes, &mut offset)?;
        unread.push(UnreadRecord { path, reason });
    }

    Ok(ScopePayload {
        rows,
        skipped,
        unknowns,
        unread,
    })
}

/// Computes a full 32-byte BLAKE3 digest of `bytes`.
#[must_use]
pub fn digest_bytes(bytes: &[u8]) -> ContentDigest {
    ContentDigest(*blake3::hash(bytes).as_bytes())
}

/// Updates a BLAKE3 hasher with one length-prefixed byte field.
fn hash_field(hasher: &mut blake3::Hasher, bytes: &[u8]) {
    let len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    let _len_hash = hasher.update(&len.to_le_bytes());
    let _body_hash = hasher.update(bytes);
}

/// Truncates a BLAKE3 hash output to [`DIGEST_KEY_BYTES`].
fn finalize_key(hasher: &blake3::Hasher) -> DigestKey {
    let digest = hasher.finalize();
    let mut out = [0_u8; DIGEST_KEY_BYTES];
    if let Some(prefix) = digest.as_bytes().get(..DIGEST_KEY_BYTES) {
        out.copy_from_slice(prefix);
    }
    DigestKey(out)
}

/// Derives a deterministic 16-byte file key from a [`FileKeySeed`].
#[must_use]
pub fn derive_file_key(seed: &FileKeySeed) -> DigestKey {
    let mut hasher = blake3::Hasher::new();
    hash_field(&mut hasher, b"file-key-v1");
    hash_field(&mut hasher, seed.path.as_ref().as_bytes());
    hash_field(&mut hasher, &seed.mode_bits.to_le_bytes());
    hash_field(&mut hasher, &[seed.executable_tag]);
    hash_field(&mut hasher, &seed.content.0);
    finalize_key(&hasher)
}

/// Derives a deterministic 16-byte scope key from a [`ScopeKeySeed`].
#[must_use]
pub fn derive_scope_key(seed: &ScopeKeySeed) -> DigestKey {
    let mut hasher = blake3::Hasher::new();
    hash_field(&mut hasher, b"scope-key-v1");

    let lang_count = u64::try_from(seed.languages.len()).unwrap_or(u64::MAX);
    hash_field(&mut hasher, &lang_count.to_le_bytes());
    for (name, build, config) in &seed.languages {
        hash_field(&mut hasher, name.as_bytes());
        hash_field(&mut hasher, build.as_bytes());
        hash_field(&mut hasher, config.as_bytes());
    }

    hash_field(&mut hasher, seed.source_language.as_bytes());
    hash_field(&mut hasher, seed.root.as_bytes());

    let rule_count = u64::try_from(seed.rules.len()).unwrap_or(u64::MAX);
    hash_field(&mut hasher, &rule_count.to_le_bytes());
    for (id, root_id, root_text, mod_digest, param_digest) in &seed.rules {
        hash_field(&mut hasher, id.as_bytes());
        hash_field(&mut hasher, root_id.as_bytes());
        hash_field(&mut hasher, root_text.as_bytes());
        hash_field(&mut hasher, &mod_digest.0);
        hash_field(&mut hasher, &param_digest.0);
    }

    let glob_count = u64::try_from(seed.globs.len()).unwrap_or(u64::MAX);
    hash_field(&mut hasher, &glob_count.to_le_bytes());
    for glob in &seed.globs {
        hash_field(&mut hasher, glob.as_bytes());
    }

    let file_count = u64::try_from(seed.files.len()).unwrap_or(u64::MAX);
    hash_field(&mut hasher, &file_count.to_le_bytes());
    for file in &seed.files {
        hash_field(&mut hasher, file.path.as_ref().as_bytes());
        hash_field(&mut hasher, &file.mode_bits.to_le_bytes());
        hash_field(&mut hasher, &[file.executable_tag]);
        hash_field(&mut hasher, &file.content.0);
    }

    finalize_key(&hasher)
}
