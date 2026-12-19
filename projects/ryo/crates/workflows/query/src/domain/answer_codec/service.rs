//! Pure binary framing for cached scope/file answer payloads and pure SHA-256 key derivation.
use super::constants::{
    CODEC_HEADER, DIGEST_KEY_BYTES, FILE_KEY_DOMAIN, SCOPE_KEY_DOMAIN, SHA256_INIT, SHA256_K,
    TAG_CELL_FILE, TAG_CELL_FLAG, TAG_CELL_NODE, TAG_CELL_NUMBER, TAG_CELL_SPAN, TAG_CELL_SYMBOL,
    TAG_DEP_MISSING, TAG_DEP_PRESENT, TAG_OBSERVED_DIRECTORY, TAG_OBSERVED_FILE,
    TAG_OBSERVED_MISSING, TAG_OBSERVED_OTHER, TAG_OBSERVED_UNKNOWN, TAG_PLACE_AT,
    TAG_PLACE_MISSING, TAG_SKIP_EXCLUDED, TAG_SKIP_OTHER, TAG_SKIP_SYNTAX, TAG_SKIP_UNCLAIMED,
    TAG_SLOT_NOTHING,
};
use super::errors::AnswerCodecError;
use super::interface::AnswerCodecServicePort;
use super::types::{
    ContentDigest, DigestKey, DiscriminantTag, EncodedPayload, EncodedSlice, FileKeySeed, KeyPoint,
    ScopeKeySeed, ScopePayload, SeedText, UnreadRecord,
};
use crate::domain::admit::types::FlagState;
use crate::domain::decode::types::{
    CellNode, CellNumber, CellSymbol, DecodedCell, EmittedColumn, EmittedRow, NodeFile, RowKey,
    SkipDetail, SkipReason, Skipped, Slot, Unknown, UnknownExplanation,
};
use instrumentation::Instruments;
use ryo_language::author::types::{
    DependencyFingerprint, EntryObservation, FilePath, ObservedEntryState, ProjectDependency,
    ProjectDependencyState,
};
use ryo_plan::lower::errors::WrittenText;
use ryo_plan::lower::schema::RuleId;
use ryo_relations::cells::types::NodeId;
use ryo_table::table::types::{ByteSpan, ColumnName, Offset, RowCount};
use ryo_tree::locate::types::{Line, LineColumn, Place};

/// Framed byte cursor tracking the remaining unread slice.
struct FrameCursor<'a> {
    /// Remaining unread payload slice.
    rest: EncodedSlice<'a>,
}

impl<'a> From<EncodedSlice<'a>> for FrameCursor<'a> {
    fn from(bytes: EncodedSlice<'a>) -> Self {
        Self { rest: bytes }
    }
}

impl<'a> FrameCursor<'a> {
    /// Reads one [`DiscriminantTag`] byte.
    fn read_tag(&mut self) -> Result<DiscriminantTag, AnswerCodecError> {
        let Some((&first, tail)) = self.rest.0.split_first() else {
            return Err(AnswerCodecError::Truncated);
        };
        self.rest = EncodedSlice(tail);
        Ok(DiscriminantTag::from(first))
    }

    /// Reads an exact slice of `len` bytes.
    fn read_exact(&mut self, len: RowCount) -> Result<EncodedSlice<'a>, AnswerCodecError> {
        let Some((head, tail)) = self.rest.0.split_at_checked(usize::from(len)) else {
            return Err(AnswerCodecError::Truncated);
        };
        self.rest = EncodedSlice(tail);
        Ok(EncodedSlice(head))
    }

    /// Reads a little-endian 32-bit [`Offset`].
    fn read_offset(&mut self) -> Result<Offset, AnswerCodecError> {
        let slice = self.read_exact(RowCount::from(4_usize))?;
        let array: [u8; 4] = slice
            .0
            .try_into()
            .map_err(|_len| AnswerCodecError::Truncated)?;
        Ok(Offset::from(u32::from_le_bytes(array)))
    }

    /// Reads a little-endian 64-bit [`NodeId`].
    fn read_node_id(&mut self) -> Result<NodeId, AnswerCodecError> {
        let slice = self.read_exact(RowCount::from(8_usize))?;
        let array: [u8; 8] = slice
            .0
            .try_into()
            .map_err(|_len| AnswerCodecError::Truncated)?;
        Ok(NodeId::from(u64::from_le_bytes(array)))
    }

    /// Reads a little-endian 64-bit [`CellNumber`].
    fn read_number(&mut self) -> Result<CellNumber, AnswerCodecError> {
        let slice = self.read_exact(RowCount::from(8_usize))?;
        let array: [u8; 8] = slice
            .0
            .try_into()
            .map_err(|_len| AnswerCodecError::Truncated)?;
        Ok(CellNumber::from(i64::from_le_bytes(array)))
    }

    /// Reads a length-prefixed [`RowCount`].
    fn read_count(&mut self) -> Result<RowCount, AnswerCodecError> {
        let slice = self.read_exact(RowCount::from(8_usize))?;
        let array: [u8; 8] = slice
            .0
            .try_into()
            .map_err(|_len| AnswerCodecError::Truncated)?;
        let raw = usize::try_from(u64::from_le_bytes(array))
            .map_err(|_overflow| AnswerCodecError::Truncated)?;
        Ok(RowCount::from(raw))
    }

    /// Reads a length-prefixed UTF-8 [`SeedText`].
    fn read_text(&mut self) -> Result<SeedText, AnswerCodecError> {
        let len = self.read_count()?;
        let slice = self.read_exact(len)?;
        let text = std::str::from_utf8(slice.0).map_err(|_utf8| AnswerCodecError::InvalidUtf8)?;
        Ok(SeedText::from(text))
    }
}

/// Framed byte writer wrapping an owned [`EncodedPayload`].
#[derive(Default)]
struct FrameWriter {
    /// Accumulated framed bytes.
    buf: EncodedPayload,
}

impl FrameWriter {
    /// Writes a single tag byte.
    fn write_tag(&mut self, tag: DiscriminantTag) {
        self.buf.0.push(tag.0);
    }

    /// Writes a little-endian 32-bit [`Offset`].
    fn write_offset(&mut self, value: Offset) {
        self.buf
            .0
            .extend_from_slice(&u32::from(value).to_le_bytes());
    }

    /// Writes a little-endian 64-bit [`NodeId`].
    fn write_node_id(&mut self, value: NodeId) {
        self.buf
            .0
            .extend_from_slice(&u64::from(value).to_le_bytes());
    }

    /// Writes a little-endian 64-bit [`CellNumber`].
    fn write_number(&mut self, value: CellNumber) {
        self.buf.0.extend_from_slice(&value.0.to_le_bytes());
    }

    /// Writes a little-endian 64-bit [`RowCount`].
    fn write_count(&mut self, count: RowCount) {
        let raw = u64::try_from(usize::from(count)).unwrap_or(u64::MAX);
        self.buf.0.extend_from_slice(&raw.to_le_bytes());
    }

    /// Writes a length-prefixed UTF-8 byte slice.
    fn write_bytes(&mut self, bytes: EncodedSlice<'_>) {
        self.write_count(RowCount::from(bytes.0.len()));
        self.buf.0.extend_from_slice(bytes.0);
    }

    /// Encodes one [`Slot`].
    fn write_slot(&mut self, slot: &Slot) {
        match slot {
            Slot::Nothing => self.write_tag(DiscriminantTag(TAG_SLOT_NOTHING)),
            Slot::Value(cell) => match cell {
                DecodedCell::File(path) => {
                    self.write_tag(DiscriminantTag(TAG_CELL_FILE));
                    self.write_bytes(EncodedSlice(path.as_ref().as_bytes()));
                }
                DecodedCell::Node(node) => {
                    self.write_tag(DiscriminantTag(TAG_CELL_NODE));
                    self.write_node_id(node.id);
                    match &node.file {
                        NodeFile::Unknown => self.write_tag(DiscriminantTag(0_u8)),
                        NodeFile::Known(path) => {
                            self.write_tag(DiscriminantTag(1_u8));
                            self.write_bytes(EncodedSlice(path.as_ref().as_bytes()));
                        }
                    }
                }
                DecodedCell::Span(span) => {
                    self.write_tag(DiscriminantTag(TAG_CELL_SPAN));
                    self.write_offset(span.start);
                    self.write_offset(span.end);
                }
                DecodedCell::Symbol(text) => {
                    self.write_tag(DiscriminantTag(TAG_CELL_SYMBOL));
                    self.write_bytes(EncodedSlice(text.as_ref().as_bytes()));
                }
                DecodedCell::Number(number) => {
                    self.write_tag(DiscriminantTag(TAG_CELL_NUMBER));
                    self.write_number(*number);
                }
                DecodedCell::Flag(flag) => {
                    self.write_tag(DiscriminantTag(TAG_CELL_FLAG));
                    self.write_tag(DiscriminantTag(u8::from(*flag == FlagState::Raised)));
                }
            },
        }
    }

    /// Encodes one [`Place`].
    fn write_place(&mut self, place: Place) {
        match place {
            Place::Missing => self.write_tag(DiscriminantTag(TAG_PLACE_MISSING)),
            Place::At { line, column } => {
                self.write_tag(DiscriminantTag(TAG_PLACE_AT));
                self.write_offset(Offset::from(u32::from(line)));
                self.write_offset(Offset::from(u32::from(column)));
            }
        }
    }

    /// Encodes one [`SkipReason`].
    fn write_skip_reason(&mut self, reason: &SkipReason) {
        match reason {
            SkipReason::SyntaxError => self.write_tag(DiscriminantTag(TAG_SKIP_SYNTAX)),
            SkipReason::UnclaimedLanguage => self.write_tag(DiscriminantTag(TAG_SKIP_UNCLAIMED)),
            SkipReason::ExcludedByGlob => self.write_tag(DiscriminantTag(TAG_SKIP_EXCLUDED)),
            SkipReason::Other(text) => {
                self.write_tag(DiscriminantTag(TAG_SKIP_OTHER));
                self.write_bytes(EncodedSlice(text.as_ref().as_bytes()));
            }
        }
    }

    /// Encodes one [`ObservedEntryState`].
    fn write_observed_state(&mut self, state: ObservedEntryState) {
        let tag = match state {
            ObservedEntryState::File => TAG_OBSERVED_FILE,
            ObservedEntryState::Directory => TAG_OBSERVED_DIRECTORY,
            ObservedEntryState::Other => TAG_OBSERVED_OTHER,
            ObservedEntryState::Missing => TAG_OBSERVED_MISSING,
            ObservedEntryState::Unknown => TAG_OBSERVED_UNKNOWN,
        };
        self.write_tag(DiscriminantTag(tag));
    }
}

/// Decodes one [`Slot`] from `cursor`.
fn decode_slot(cursor: &mut FrameCursor<'_>) -> Result<Slot, AnswerCodecError> {
    let tag = cursor.read_tag()?;
    match tag.0 {
        TAG_SLOT_NOTHING => Ok(Slot::Nothing),
        TAG_CELL_FILE => Ok(Slot::Value(DecodedCell::File(FilePath::from(
            String::from(cursor.read_text()?),
        )))),
        TAG_CELL_NODE => {
            let id = cursor.read_node_id()?;
            let has_file = cursor.read_tag()?;
            let file = match has_file.0 {
                0_u8 => NodeFile::Unknown,
                1_u8 => NodeFile::Known(FilePath::from(String::from(cursor.read_text()?))),
                _ => return Err(AnswerCodecError::InvalidTag { tag: has_file }),
            };
            Ok(Slot::Value(DecodedCell::Node(CellNode { id, file })))
        }
        TAG_CELL_SPAN => {
            let start = cursor.read_offset()?;
            let end = cursor.read_offset()?;
            Ok(Slot::Value(DecodedCell::Span(ByteSpan { start, end })))
        }
        TAG_CELL_SYMBOL => Ok(Slot::Value(DecodedCell::Symbol(CellSymbol::from(
            String::from(cursor.read_text()?),
        )))),
        TAG_CELL_NUMBER => Ok(Slot::Value(DecodedCell::Number(cursor.read_number()?))),
        TAG_CELL_FLAG => {
            let flag_tag = cursor.read_tag()?;
            match flag_tag.0 {
                0_u8 => Ok(Slot::Value(DecodedCell::Flag(FlagState::Lowered))),
                1_u8 => Ok(Slot::Value(DecodedCell::Flag(FlagState::Raised))),
                _ => Err(AnswerCodecError::InvalidTag { tag: flag_tag }),
            }
        }
        _ => Err(AnswerCodecError::InvalidTag { tag }),
    }
}

/// Decodes one [`Place`] from `cursor`.
fn decode_place(cursor: &mut FrameCursor<'_>) -> Result<Place, AnswerCodecError> {
    let tag = cursor.read_tag()?;
    match tag.0 {
        TAG_PLACE_MISSING => Ok(Place::Missing),
        TAG_PLACE_AT => {
            let line = Line::from(u32::from(cursor.read_offset()?));
            let column = LineColumn::from(u32::from(cursor.read_offset()?));
            Ok(Place::At { line, column })
        }
        _ => Err(AnswerCodecError::InvalidTag { tag }),
    }
}

/// Decodes one [`SkipReason`] from `cursor`.
fn decode_skip_reason(cursor: &mut FrameCursor<'_>) -> Result<SkipReason, AnswerCodecError> {
    let tag = cursor.read_tag()?;
    match tag.0 {
        TAG_SKIP_SYNTAX => Ok(SkipReason::SyntaxError),
        TAG_SKIP_UNCLAIMED => Ok(SkipReason::UnclaimedLanguage),
        TAG_SKIP_EXCLUDED => Ok(SkipReason::ExcludedByGlob),
        TAG_SKIP_OTHER => Ok(SkipReason::Other(SkipDetail::from(String::from(
            cursor.read_text()?,
        )))),
        _ => Err(AnswerCodecError::InvalidTag { tag }),
    }
}

/// Decodes one [`ObservedEntryState`] from `cursor`.
fn decode_observed_state(
    cursor: &mut FrameCursor<'_>,
) -> Result<ObservedEntryState, AnswerCodecError> {
    let tag = cursor.read_tag()?;
    match tag.0 {
        TAG_OBSERVED_FILE => Ok(ObservedEntryState::File),
        TAG_OBSERVED_DIRECTORY => Ok(ObservedEntryState::Directory),
        TAG_OBSERVED_OTHER => Ok(ObservedEntryState::Other),
        TAG_OBSERVED_MISSING => Ok(ObservedEntryState::Missing),
        TAG_OBSERVED_UNKNOWN => Ok(ObservedEntryState::Unknown),
        _ => Err(AnswerCodecError::InvalidTag { tag }),
    }
}

/// Decodes one [`RuleId`] from `cursor`.
fn decode_rule_id(cursor: &mut FrameCursor<'_>) -> Result<RuleId, AnswerCodecError> {
    let raw = String::from(cursor.read_text()?);
    RuleId::try_from(WrittenText::from(raw)).map_err(|_rule_err| AnswerCodecError::InvalidRuleId)
}

/// Encodes a complete [`ScopePayload`] into a self-contained deterministic byte payload.
#[must_use = "store or transmit the encoded scope payload bytes"]
fn encode_payload_bytes(payload: &ScopePayload) -> EncodedPayload {
    let mut writer = FrameWriter::default();
    writer.buf.0.extend_from_slice(&CODEC_HEADER);

    writer.write_count(RowCount::from(payload.emitted_rows.len()));
    for row in &payload.emitted_rows {
        writer.write_bytes(EncodedSlice(row.rule.to_string().as_bytes()));
        writer.write_slot(&row.subject);
        writer.write_count(RowCount::from(row.key.0.len()));
        for key_slot in &row.key.0 {
            writer.write_slot(key_slot);
        }
        writer.write_place(row.place);
        writer.write_count(RowCount::from(row.columns.len()));
        for col in &row.columns {
            writer.write_bytes(EncodedSlice(col.name.as_ref().as_bytes()));
            writer.write_slot(&col.value);
        }
    }

    writer.write_count(RowCount::from(payload.skipped_rules.len()));
    for skipped in &payload.skipped_rules {
        writer.write_bytes(EncodedSlice(skipped.rule.to_string().as_bytes()));
        writer.write_bytes(EncodedSlice(skipped.path.as_ref().as_bytes()));
        writer.write_skip_reason(&skipped.reason);
    }

    writer.write_count(RowCount::from(payload.partial_unknowns.len()));
    for unknown in &payload.partial_unknowns {
        writer.write_bytes(EncodedSlice(unknown.rule.to_string().as_bytes()));
        writer.write_bytes(EncodedSlice(unknown.path.as_ref().as_bytes()));
        writer.write_bytes(EncodedSlice(unknown.explanation.as_ref().as_bytes()));
    }

    writer.write_count(RowCount::from(payload.unread_files.len()));
    for unread in &payload.unread_files {
        writer.write_bytes(EncodedSlice(unread.path.as_ref().as_bytes()));
        writer.write_bytes(EncodedSlice(unread.failure.as_ref().as_bytes()));
    }

    writer.write_count(RowCount::from(payload.observed_entries.len()));
    for obs in &payload.observed_entries {
        writer.write_bytes(EncodedSlice(obs.path.as_ref().as_bytes()));
        writer.write_observed_state(obs.state);
    }

    writer.write_count(RowCount::from(payload.consulted_dependencies.len()));
    for dep in &payload.consulted_dependencies {
        writer.write_bytes(EncodedSlice(dep.path.as_ref().as_bytes()));
        match dep.state {
            ProjectDependencyState::Missing => {
                writer.write_tag(DiscriminantTag::from(TAG_DEP_MISSING));
            }
            ProjectDependencyState::Present(fp) => {
                writer.write_tag(DiscriminantTag::from(TAG_DEP_PRESENT));
                writer
                    .buf
                    .0
                    .extend_from_slice(&u128::from(fp).to_le_bytes());
            }
        }
    }

    writer.buf
}

/// Decodes a [`ScopePayload`] previously produced by [`encode_payload_bytes`].
fn decode_payload_bytes(bytes: EncodedSlice<'_>) -> Result<ScopePayload, AnswerCodecError> {
    let mut cursor = FrameCursor::from(bytes);
    let header = cursor.read_exact(RowCount::from(CODEC_HEADER.len()))?;
    if header.0 != CODEC_HEADER {
        return Err(AnswerCodecError::InvalidHeader);
    }

    let row_count = usize::from(cursor.read_count()?);
    let mut emitted_rows = Vec::with_capacity(row_count.min(1024_usize));
    for _ in 0_usize..row_count {
        let rule = decode_rule_id(&mut cursor)?;
        let subject = decode_slot(&mut cursor)?;
        let key_len = usize::from(cursor.read_count()?);
        let mut key_slots = Vec::with_capacity(key_len.min(64_usize));
        for _ in 0_usize..key_len {
            key_slots.push(decode_slot(&mut cursor)?);
        }
        let place = decode_place(&mut cursor)?;
        let col_len = usize::from(cursor.read_count()?);
        let mut columns = Vec::with_capacity(col_len.min(64_usize));
        for _ in 0_usize..col_len {
            let name = ColumnName::from(String::from(cursor.read_text()?));
            let value = decode_slot(&mut cursor)?;
            columns.push(EmittedColumn { name, value });
        }
        emitted_rows.push(EmittedRow {
            rule,
            subject,
            key: RowKey(key_slots),
            place,
            columns,
        });
    }

    let skip_count = usize::from(cursor.read_count()?);
    let mut skipped_rules = Vec::with_capacity(skip_count.min(1024_usize));
    for _ in 0_usize..skip_count {
        let rule = decode_rule_id(&mut cursor)?;
        let path = FilePath::from(String::from(cursor.read_text()?));
        let reason = decode_skip_reason(&mut cursor)?;
        skipped_rules.push(Skipped { rule, path, reason });
    }

    let unknown_count = usize::from(cursor.read_count()?);
    let mut partial_unknowns = Vec::with_capacity(unknown_count.min(1024_usize));
    for _ in 0_usize..unknown_count {
        let rule = decode_rule_id(&mut cursor)?;
        let path = FilePath::from(String::from(cursor.read_text()?));
        let explanation = UnknownExplanation::from(String::from(cursor.read_text()?));
        partial_unknowns.push(Unknown {
            rule,
            path,
            explanation,
        });
    }

    let unread_count = usize::from(cursor.read_count()?);
    let mut unread_files = Vec::with_capacity(unread_count.min(1024_usize));
    for _ in 0_usize..unread_count {
        let path = FilePath::from(String::from(cursor.read_text()?));
        let failure = cursor.read_text()?;
        unread_files.push(UnreadRecord { path, failure });
    }

    let observed_count = usize::from(cursor.read_count()?);
    let mut observed_entries = Vec::with_capacity(observed_count.min(1024_usize));
    for _ in 0_usize..observed_count {
        let path = FilePath::from(String::from(cursor.read_text()?));
        let state = decode_observed_state(&mut cursor)?;
        observed_entries.push(EntryObservation { path, state });
    }

    let dep_count = usize::from(cursor.read_count()?);
    let mut consulted_dependencies = Vec::with_capacity(dep_count.min(1024_usize));
    for _ in 0_usize..dep_count {
        let path = FilePath::from(String::from(cursor.read_text()?));
        let state_tag = cursor.read_tag()?;
        let state = match state_tag.0 {
            TAG_DEP_MISSING => ProjectDependencyState::Missing,
            TAG_DEP_PRESENT => {
                let raw = cursor.read_exact(RowCount::from(16_usize))?;
                let fp_bytes: [u8; 16] = raw
                    .0
                    .try_into()
                    .map_err(|_len| AnswerCodecError::Truncated)?;
                ProjectDependencyState::Present(DependencyFingerprint::from(u128::from_le_bytes(
                    fp_bytes,
                )))
            }
            _ => return Err(AnswerCodecError::InvalidTag { tag: state_tag }),
        };
        consulted_dependencies.push(ProjectDependency { path, state });
    }

    if !cursor.rest.0.is_empty() {
        return Err(AnswerCodecError::TrailingBytes);
    }

    Ok(ScopePayload {
        emitted_rows,
        skipped_rules,
        partial_unknowns,
        unread_files,
        observed_entries,
        consulted_dependencies,
    })
}

/// Eight 32-bit SHA-256 digest state words.
struct DigestWords([u32; 8]);

/// One 64-byte SHA-256 message block buffer.
struct MessageBlock([u8; 64]);

/// Self-contained streaming SHA-256 hasher for deterministic domain key derivation without client crates.
struct Sha256Hasher {
    /// Eight 32-bit state words.
    state: DigestWords,
    /// Pending partial 64-byte message block.
    block: MessageBlock,
    /// Number of bytes buffered in `block`.
    buffered: RowCount,
    /// Total message length in bytes.
    total_len: NodeId,
}

impl Default for Sha256Hasher {
    fn default() -> Self {
        Self {
            state: DigestWords(SHA256_INIT),
            block: MessageBlock([0_u8; 64]),
            buffered: RowCount::from(0_usize),
            total_len: NodeId::from(0_u64),
        }
    }
}

impl Sha256Hasher {
    /// Compresses the current 64-byte `self.block` into `self.state`.
    fn compress_current(&mut self) {
        let mut schedule = [0_u32; 64];
        let (chunks, _remainder) = self.block.0.as_chunks::<4_usize>();
        for (slot, &bytes) in schedule.iter_mut().zip(chunks.iter()) {
            *slot = u32::from_be_bytes(bytes);
        }
        for idx in 16_usize..64_usize {
            let prev15 = schedule.get(idx - 15_usize).copied().unwrap_or(0_u32);
            let prev2 = schedule.get(idx - 2_usize).copied().unwrap_or(0_u32);
            let prev16 = schedule.get(idx - 16_usize).copied().unwrap_or(0_u32);
            let prev7 = schedule.get(idx - 7_usize).copied().unwrap_or(0_u32);
            let s0 = prev15.rotate_right(7_u32) ^ prev15.rotate_right(18_u32) ^ (prev15 >> 3_u32);
            let s1 = prev2.rotate_right(17_u32) ^ prev2.rotate_right(19_u32) ^ (prev2 >> 10_u32);
            if let Some(target) = schedule.get_mut(idx) {
                *target = prev16.wrapping_add(s0).wrapping_add(prev7).wrapping_add(s1);
            }
        }

        let [
            mut w0,
            mut w1,
            mut w2,
            mut w3,
            mut w4,
            mut w5,
            mut w6,
            mut w7,
        ] = self.state.0;
        for (&round_k, &word) in SHA256_K.iter().zip(schedule.iter()) {
            let s1 = w4.rotate_right(6_u32) ^ w4.rotate_right(11_u32) ^ w4.rotate_right(25_u32);
            let ch = (w4 & w5) ^ ((!w4) & w6);
            let temp1 = w7
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(round_k)
                .wrapping_add(word);
            let s0 = w0.rotate_right(2_u32) ^ w0.rotate_right(13_u32) ^ w0.rotate_right(22_u32);
            let maj = (w0 & w1) ^ (w0 & w2) ^ (w1 & w2);
            let temp2 = s0.wrapping_add(maj);

            w7 = w6;
            w6 = w5;
            w5 = w4;
            w4 = w3.wrapping_add(temp1);
            w3 = w2;
            w2 = w1;
            w1 = w0;
            w0 = temp1.wrapping_add(temp2);
        }

        self.state.0[0] = self.state.0[0].wrapping_add(w0);
        self.state.0[1] = self.state.0[1].wrapping_add(w1);
        self.state.0[2] = self.state.0[2].wrapping_add(w2);
        self.state.0[3] = self.state.0[3].wrapping_add(w3);
        self.state.0[4] = self.state.0[4].wrapping_add(w4);
        self.state.0[5] = self.state.0[5].wrapping_add(w5);
        self.state.0[6] = self.state.0[6].wrapping_add(w6);
        self.state.0[7] = self.state.0[7].wrapping_add(w7);
    }

    /// Feeds `input` bytes into the hasher.
    fn update(&mut self, bytes: EncodedSlice<'_>) {
        let mut input = bytes.0;
        let added = u64::try_from(input.len()).unwrap_or(u64::MAX);
        self.total_len = NodeId::from(u64::from(self.total_len).wrapping_add(added));

        let mut buffered = usize::from(self.buffered);
        if buffered > 0_usize {
            let need = 64_usize - buffered;
            let take = input.len().min(need);
            if let (Some(dst), Some(src)) = (
                self.block.0.get_mut(buffered..buffered + take),
                input.get(..take),
            ) {
                dst.copy_from_slice(src);
            }
            buffered += take;
            input = input.get(take..).unwrap_or_default();
            if buffered == 64_usize {
                self.compress_current();
                buffered = 0_usize;
            }
        }

        while let Some((chunk, rest)) = input.split_at_checked(64_usize) {
            self.block.0.copy_from_slice(chunk);
            self.compress_current();
            input = rest;
        }

        if !input.is_empty() {
            if let Some(dst) = self.block.0.get_mut(..input.len()) {
                dst.copy_from_slice(input);
            }
            buffered = input.len();
        }
        self.buffered = RowCount::from(buffered);
    }

    /// Feeds one length-prefixed field into the hasher.
    fn update_field(&mut self, bytes: EncodedSlice<'_>) {
        let len = u64::try_from(bytes.0.len()).unwrap_or(u64::MAX);
        self.update(EncodedSlice(&len.to_le_bytes()));
        self.update(bytes);
    }

    /// Finalizes the SHA-256 digest into 32 bytes.
    fn finalize(mut self) -> ContentDigest {
        let bit_len = u64::from(self.total_len).wrapping_mul(8_u64);
        self.update(EncodedSlice(&[0x80_u8]));
        let mut buffered = usize::from(self.buffered);
        if buffered > 56_usize {
            if let Some(tail) = self.block.0.get_mut(buffered..) {
                tail.fill(0_u8);
            }
            self.compress_current();
            buffered = 0_usize;
        }
        if let Some(pad) = self.block.0.get_mut(buffered..56_usize) {
            pad.fill(0_u8);
        }
        if let Some(len_slot) = self.block.0.get_mut(56_usize..64_usize) {
            len_slot.copy_from_slice(&bit_len.to_be_bytes());
        }
        self.compress_current();

        let mut out = [0_u8; 32];
        for (idx, word) in self.state.0.iter().enumerate() {
            let start = idx * 4_usize;
            if let Some(slot) = out.get_mut(start..start + 4_usize) {
                slot.copy_from_slice(&word.to_be_bytes());
            }
        }
        ContentDigest(out)
    }

    /// Finalizes and truncates to [`DIGEST_KEY_BYTES`].
    fn finalize_key(self) -> DigestKey {
        let digest = self.finalize();
        let mut out = [0_u8; DIGEST_KEY_BYTES];
        if let Some(prefix) = digest.0.get(..DIGEST_KEY_BYTES) {
            out.copy_from_slice(prefix);
        }
        DigestKey(out)
    }
}

/// Computes a full 32-byte deterministic content digest of `bytes`.
#[must_use = "store or compare the computed 32-byte content digest"]
fn digest_slice(bytes: EncodedSlice<'_>) -> ContentDigest {
    let mut hasher = Sha256Hasher::default();
    hasher.update(bytes);
    hasher.finalize()
}

/// Derives a deterministic 16-byte file key from a [`FileKeySeed`].
#[must_use = "use the derived file digest key for per-file cache lookups"]
fn derive_file_key_digest(seed: &FileKeySeed) -> DigestKey {
    let mut hasher = Sha256Hasher::default();
    hasher.update_field(EncodedSlice(FILE_KEY_DOMAIN));
    hasher.update_field(EncodedSlice(seed.path.as_ref().as_bytes()));
    hasher.update_field(EncodedSlice(&seed.mode.0.to_le_bytes()));
    hasher.update_field(EncodedSlice(&[seed.executable.0]));
    hasher.update_field(EncodedSlice(&[seed.read_state.0]));
    hasher.update_field(EncodedSlice(&seed.content.0));
    hasher.finalize_key()
}

/// Derives a deterministic 16-byte scope key from a [`ScopeKeySeed`].
#[must_use = "use the derived scope digest key for scope cache lookups"]
fn hash_scope_seed_digest(seed: &ScopeKeySeed) -> DigestKey {
    let ScopeKeySeed {
        languages,
        source_language,
        root,
        rules,
        globs,
        hosted,
        project_digest,
        row_keeping,
        unclaimed,
        files,
    } = seed;

    let mut hasher = Sha256Hasher::default();
    hasher.update_field(EncodedSlice(SCOPE_KEY_DOMAIN));

    let lang_count = u64::try_from(languages.len()).unwrap_or(u64::MAX);
    hasher.update_field(EncodedSlice(&lang_count.to_le_bytes()));
    for language in languages {
        hasher.update_field(EncodedSlice(language.name.as_ref().as_bytes()));
        hasher.update_field(EncodedSlice(language.build.as_ref().as_bytes()));
        hasher.update_field(EncodedSlice(language.configuration.as_ref().as_bytes()));
    }

    hasher.update_field(EncodedSlice(source_language.as_ref().as_bytes()));
    hasher.update_field(EncodedSlice(root.as_ref().as_bytes()));

    let rule_count = u64::try_from(rules.len()).unwrap_or(u64::MAX);
    hasher.update_field(EncodedSlice(&rule_count.to_le_bytes()));
    for rule in rules {
        hasher.update_field(EncodedSlice(rule.id.as_ref().as_bytes()));
        hasher.update_field(EncodedSlice(rule.root_id.as_ref().as_bytes()));
        hasher.update_field(EncodedSlice(rule.root_text.as_ref().as_bytes()));
        hasher.update_field(EncodedSlice(&rule.module_digest.0));
        hasher.update_field(EncodedSlice(&rule.params_digest.0));
    }

    let glob_count = u64::try_from(globs.len()).unwrap_or(u64::MAX);
    hasher.update_field(EncodedSlice(&glob_count.to_le_bytes()));
    for glob in globs {
        hasher.update_field(EncodedSlice(glob.as_ref().as_bytes()));
    }
    let hosted_count = u64::try_from(hosted.len()).unwrap_or(u64::MAX);
    hasher.update_field(EncodedSlice(&hosted_count.to_le_bytes()));
    for relation_digest in hosted {
        hasher.update_field(EncodedSlice(&relation_digest.0));
    }
    hasher.update_field(EncodedSlice(&project_digest.0));
    hasher.update_field(EncodedSlice(&[row_keeping.0]));
    hasher.update_field(EncodedSlice(&[unclaimed.0]));
    let file_count = u64::try_from(files.len()).unwrap_or(u64::MAX);
    hasher.update_field(EncodedSlice(&file_count.to_le_bytes()));
    for file in files {
        hasher.update_field(EncodedSlice(&derive_file_key_digest(file).0));
    }
    hasher.finalize_key()
}

/// Pure answer framing and deterministic key derivation service.
#[derive(Clone, Debug)]
pub(super) struct AnswerCodecService<I> {
    /// Recorder injected by the composing root.
    instruments: I,
}

impl<I: Instruments> AnswerCodecService<I> {
    /// Bind the recorder at construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> AnswerCodecServicePort for AnswerCodecService<I> {
    fn encode_payload(&self, payload: &ScopePayload) -> EncodedPayload {
        encode_payload_bytes(payload)
    }
    fn decode_payload(&self, bytes: EncodedSlice<'_>) -> Result<ScopePayload, AnswerCodecError> {
        decode_payload_bytes(bytes)
    }
    fn digest_bytes(&self, bytes: EncodedSlice<'_>) -> ContentDigest {
        digest_slice(bytes)
    }
    #[cfg(test)]
    fn derive_file_key(&self, seed: &FileKeySeed) -> DigestKey {
        derive_file_key_digest(seed)
    }
    fn hash_scope_seed(&self, seed: &ScopeKeySeed) -> DigestKey {
        hash_scope_seed_digest(seed)
    }
    fn derive_scope_key(&self, seed: &ScopeKeySeed) -> DigestKey {
        self.instruments
            .measure(KeyPoint::ScopeKey.into(), || hash_scope_seed_digest(seed))
    }
}
