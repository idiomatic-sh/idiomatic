//! Candidate cell typing, subject admission, lexicographic deduplication, and answer packing.

use super::types::{
    AbsentWord, AdmittedFiles, AnswerPlace, AnswerText, AnswerWordsInner, NodeOrigin, PathOrdinal,
    RowKeeping,
};
use crate::scan::constants::{NODE_NO_SOURCE_ORIGIN, NULL_WORD};
use crate::scan::errors::FileRefusal;
use core::cmp::Ordering;
use ryo_language::{SourcePath, ToolMessage};
use ryo_operators::FileBuffers;
use ryo_relations::{FileId, Flag, Integer};
use ryo_symbols::{Lookup, TextId};
use ryo_table::{
    AnswerLocation, AnswerWrite as _, ByteSpan, CellKind, CellWord, ColumnNumber, Half, Offset,
    Position, RowCount, RowNumber, Shape, ShapeColumn, Tables,
};
use std::collections::BTreeMap;

/// Packed 64-bit typed cell value staged prior to writing into `S::Answers`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TypedWord(u64);

impl From<u64> for TypedWord {
    #[inline]
    fn from(raw: u64) -> Self {
        Self(raw)
    }
}

impl From<TypedWord> for u64 {
    #[inline]
    fn from(value: TypedWord) -> Self {
        value.0
    }
}

/// Typed candidate row retained in compact word form prior to final store emission.
pub(crate) struct TypedCandidate {
    /// Original row ordinal in the source table for location lookup.
    pub row: RowNumber,
    /// Typed words in schema column order.
    pub words: Box<[TypedWord]>,
}

/// Whether one candidate row passes the admitted-file filter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RowAdmission {
    /// Row passes admission and is typed.
    Admitted,
    /// Row is excluded by the admitted-file filter.
    Skipped,
}

/// Comparable decoded cell value used for `OnePerKey` key matching and lexicographic tie-breaking.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum ComparableCell {
    /// Null sentinel sorts before every non-null value.
    Null,
    /// Node ordered by resolved path spelling then local position.
    Node {
        /// Resolved file path spelling.
        path: AnswerText,
        /// Node position in the file tree.
        pos: Position,
    },
    /// Symbol ordered by UTF-8 spelling.
    Symbol(AnswerText),
    /// File ordered by path spelling.
    File(AnswerText),
    /// Span ordered by start offset then end offset.
    Span {
        /// Start byte offset.
        start: Offset,
        /// End byte offset.
        end: Offset,
    },
    /// Signed 64-bit integer.
    Number(Integer),
    /// Boolean flag.
    Flag(Flag),
}

/// Decodes one typed word into a comparable value under the active answer dictionary.
fn comparable_cell(kind: CellKind, word: TypedWord, dict: &AnswerWordsInner) -> ComparableCell {
    let raw = u64::from(word);
    if raw == NULL_WORD {
        return ComparableCell::Null;
    }
    let low = u32::try_from(raw & u64::from(u32::MAX)).unwrap_or(u32::MAX);
    let high = u32::try_from(raw >> 32_u32).unwrap_or(u32::MAX);
    match kind {
        CellKind::Node => {
            let path = match dict.path_text(PathOrdinal::from(high)) {
                Some(text) => text.to_answer_text(),
                None => AnswerText::from(String::new()),
            };
            ComparableCell::Node {
                path,
                pos: Position::from(low),
            }
        }
        CellKind::Symbol => {
            let text = match dict.symbol_text(TextId::from(low)) {
                Some(spelling) => spelling.to_answer_text(),
                None => AnswerText::from(String::new()),
            };
            ComparableCell::Symbol(text)
        }
        CellKind::File => {
            let path = match dict.path_text(PathOrdinal::from(low)) {
                Some(text) => text.to_answer_text(),
                None => AnswerText::from(String::new()),
            };
            ComparableCell::File(path)
        }
        CellKind::Span => ComparableCell::Span {
            start: Offset::from(high),
            end: Offset::from(low),
        },
        CellKind::Number => ComparableCell::Number(Integer::from(raw.cast_signed())),
        CellKind::Flag => ComparableCell::Flag(if raw == 0_u64 {
            Flag::Lowered
        } else {
            Flag::Raised
        }),
    }
}

/// Compares two typed rows lexicographically by decoded value across all columns.
fn compare_typed_rows(
    left: &[TypedWord],
    right: &[TypedWord],
    columns: &[ShapeColumn],
    dict: &AnswerWordsInner,
) -> Ordering {
    for ((&lhs, &rhs), col) in left.iter().zip(right.iter()).zip(columns.iter()) {
        let ord = comparable_cell(col.kind, lhs, dict).cmp(&comparable_cell(col.kind, rhs, dict));
        if ord != Ordering::Equal {
            return ord;
        }
    }
    left.len().cmp(&right.len())
}

/// Tests whether one row's subject satisfies the admitted-file policy.
#[must_use = "Skip candidate rows that return RowAdmission::Skipped."]
pub(crate) fn subject_admitted(
    admitted: AdmittedFiles<'_>,
    subject_kind: CellKind,
    subject_word: CellWord,
    origin: NodeOrigin,
) -> RowAdmission {
    let AdmittedFiles::Listed(files) = admitted else {
        return RowAdmission::Admitted;
    };
    let raw = u64::from(subject_word);
    let kept = match subject_kind {
        CellKind::File => {
            if raw == NULL_WORD {
                false
            } else {
                match u32::try_from(raw) {
                    Ok(id) => files.contains(&FileId::from(id)),
                    Err(_) => false,
                }
            }
        }
        CellKind::Node => {
            if raw == NULL_WORD {
                false
            } else {
                let file_num = match origin {
                    NodeOrigin::File(file_id) => u32::from(file_id),
                    NodeOrigin::InCell => u32::try_from(raw >> 32_u32).unwrap_or(u32::MAX),
                };
                files.contains(&FileId::from(file_num))
            }
        }
        CellKind::Symbol | CellKind::Span | CellKind::Number | CellKind::Flag => true,
    };
    if kept {
        RowAdmission::Admitted
    } else {
        RowAdmission::Skipped
    }
}

/// Resolves and interns one cell word during candidate typing.
///
/// # Errors
///
/// Returns [`FileRefusal::Answer`] if symbol UTF-8 or file-origin resolution fails.
pub(crate) fn type_cell<L>(
    kind: CellKind,
    cell: CellWord,
    origin: NodeOrigin,
    absent: AbsentWord,
    source: &L,
    paths: &[SourcePath<'_>],
    dict: &mut AnswerWordsInner,
) -> Result<TypedWord, FileRefusal>
where
    L: Lookup,
{
    let raw = u64::from(cell);
    if raw == NULL_WORD {
        return Ok(TypedWord::from(NULL_WORD));
    }
    match kind {
        CellKind::Node => {
            let file_id = match origin {
                NodeOrigin::File(id) => u32::from(id),
                NodeOrigin::InCell => u32::try_from(raw >> 32_u32).unwrap_or(u32::MAX),
            };
            let file_idx = usize::try_from(file_id).unwrap_or(usize::MAX);
            let Some(&path) = paths.get(file_idx) else {
                return Err(FileRefusal::Answer(ToolMessage::from(
                    NODE_NO_SOURCE_ORIGIN.to_owned(),
                )));
            };
            let origin_id = dict.intern_path(path).map_err(FileRefusal::Answer)?;
            let pos = raw & u64::from(u32::MAX);
            Ok(TypedWord::from(
                (u64::from(u32::from(origin_id)) << 32_u32) | pos,
            ))
        }
        CellKind::File => {
            let file_idx = usize::try_from(raw)
                .map_err(|err| FileRefusal::Answer(ToolMessage::from(err.to_string())))?;
            let Some(&path) = paths.get(file_idx) else {
                return Err(FileRefusal::Answer(ToolMessage::from(format!(
                    "file outside the run: {raw}"
                ))));
            };
            let origin_id = dict.intern_path(path).map_err(FileRefusal::Answer)?;
            Ok(TypedWord::from(u64::from(u32::from(origin_id))))
        }
        CellKind::Symbol => {
            let sym_id = TextId::from(u32::try_from(raw).unwrap_or(u32::MAX));
            if absent == AbsentWord::Known(sym_id) {
                return Ok(TypedWord::from(NULL_WORD));
            }
            let bytes: &[u8] = source.text(sym_id).into();
            let text = core::str::from_utf8(bytes)
                .map_err(|err| FileRefusal::Answer(ToolMessage::from(err.to_string())))?;
            dict.insert_symbol(sym_id, &AnswerText::from(text.to_owned()));
            Ok(TypedWord::from(u64::from(u32::from(sym_id))))
        }
        CellKind::Number | CellKind::Span | CellKind::Flag => Ok(TypedWord::from(raw)),
    }
}

/// Deduplicates typed candidates according to `rows`, keeping lexicographically first payloads.
#[must_use = "Emit the retained TypedCandidate rows into S::Answers."]
pub(crate) fn retain_candidates(
    candidates: Vec<TypedCandidate>,
    rows: RowKeeping,
    subject: ColumnNumber,
    keys: &[ColumnNumber],
    columns: &[ShapeColumn],
    dict: &AnswerWordsInner,
) -> Vec<TypedCandidate> {
    if rows == RowKeeping::EveryRow {
        return candidates;
    }
    let mut best: BTreeMap<Vec<ComparableCell>, TypedCandidate> = BTreeMap::new();
    for candidate in candidates {
        let mut identity = Vec::with_capacity(1_usize + keys.len());
        let subj_idx = usize::try_from(u32::from(subject)).unwrap_or(usize::MAX);
        if let (Some(&raw), Some(col)) = (candidate.words.get(subj_idx), columns.get(subj_idx)) {
            identity.push(comparable_cell(col.kind, raw, dict));
        }
        for &key_col in keys {
            let idx = usize::try_from(u32::from(key_col)).unwrap_or(usize::MAX);
            if let (Some(&raw), Some(col)) = (candidate.words.get(idx), columns.get(idx)) {
                identity.push(comparable_cell(col.kind, raw, dict));
            }
        }
        match best.entry(identity) {
            std::collections::btree_map::Entry::Vacant(slot) => {
                let _inserted = slot.insert(candidate);
            }
            std::collections::btree_map::Entry::Occupied(mut slot) => {
                if compare_typed_rows(&candidate.words, &slot.get().words, columns, dict)
                    == Ordering::Less
                {
                    let _old = slot.insert(candidate);
                }
            }
        }
    }
    best.into_values().collect()
}

/// Writes retained typed candidates into a store-backed `AnswerWriter`.
///
/// # Errors
///
/// Propagates any [`FileRefusal`] returned by `place`.
pub(crate) fn emit_candidates<S>(
    buffers: &mut FileBuffers<S>,
    shape: &Shape,
    retained: Vec<TypedCandidate>,
    mut place: impl FnMut(RowNumber) -> Result<AnswerPlace, FileRefusal>,
) -> Result<S::Answers, FileRefusal>
where
    S: Tables,
{
    let prepared = ryo_operators::run::service::prepare(buffers, shape);
    let mut writer = ryo_operators::run::service::write_answers(
        buffers,
        &prepared,
        RowCount::from(retained.len()),
    );
    for candidate in retained {
        let pos = place(candidate.row)?;
        let location = AnswerLocation {
            line: Half::from(u32::from(pos.line)),
            column: Half::from(u32::from(pos.column)),
        };
        let packed = candidate
            .words
            .iter()
            .map(|word| CellWord::from(u64::from(*word)))
            .collect();
        writer.answer(packed, location);
    }
    Ok(writer.finish())
}

/// Batch of typed candidates and their corresponding byte spans for certified location emission.
pub(crate) struct LocatedBatch {
    /// Retained candidates after deduplication.
    pub candidates: Vec<TypedCandidate>,
    /// Original byte spans indexed by candidate row ordinal.
    pub spans: Vec<ByteSpan>,
}
