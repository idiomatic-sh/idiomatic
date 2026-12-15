//! Answer dictionary operations, candidate typing, lexicographic deduplication,
//! [`AnswerTable::publish`], and certified location emission (`publish_locations`).

use super::types::{
    AbsentWord, AdmittedFiles, AnswerPlace, AnswerTable, AnswerText, AnswerWord, AnswerWords,
    AnswerWordsRead, AnswerWordsStorage, LocatedBatch, NodeOrigin, PathOrdinal, PublishAnswers,
    RowAdmission, RowKeeping, StoredText, TypedCandidate, TypedWord,
};
use crate::scan::constants::{
    FINDING_NO_SOURCE_ORIGIN, LOCATION_FILE_COLUMN, LOCATION_NODE_COLUMN, LOCATION_SPAN_COLUMN,
    NODE_NO_SOURCE_ORIGIN, NULL_WORD,
};
use crate::scan::errors::FileRefusal;
use crate::screen::concepts::exact::types::LocationColumn;
use crate::screen::concepts::proved_nodes::interface::ProvedNodes as _;
use crate::screen::types::LocatedNodes;
use core::cmp::Ordering;
use ryo_language::{SourcePath, ToolMessage};
use ryo_operators::{FileBuffers, NodeTable};
use ryo_relations::cells::types::{FileId, Flag, Integer};
use ryo_symbols::lookup::types::{TextBytes, TextId};
use ryo_table::{table::{types::{AnswerLocation, ByteSpan, CellKind, CellWord, ColumnName, Half, Offset, Position, RowCount, RowNumber, ShapeColumn}, schema::{ColumnNumber, Shape}}, answer_write::interface::AnswerWriteServicePort as _, column_read::interface::ColumnReadServicePort as _, stored_read::interface::StoredReadServicePort as _, table_columns::interface::TableColumnsServicePort as _, worker_tables::interface::WorkerTablesServicePort as Tables};
use ryo_tree::{tree_read::types::FileColumns, locate::types::{Line, LineColumn}, tree_read::interface::TreeReadServicePort as _};
use std::collections::BTreeMap;
use std::sync::PoisonError;

impl StoredText {
    /// Clones the text into an owned [`AnswerText`].
    #[must_use = "Return or compare the owned AnswerText."]
    pub(crate) fn to_answer_text(&self) -> AnswerText {
        AnswerText::from(self.0.as_ref().to_owned())
    }
}

impl AnswerWordsStorage {
    /// Interns a repository path and returns its compact origin ordinal.
    ///
    /// # Errors
    ///
    /// Returns [`ToolMessage`] if the path table overflows `u32`.
    pub(crate) fn intern_path(&mut self, path: SourcePath<'_>) -> Result<PathOrdinal, ToolMessage> {
        let path_str = path.as_ref();
        if let Some(&existing) = self.path_ids.get(path_str) {
            return Ok(existing);
        }
        let raw =
            u32::try_from(self.paths.len()).map_err(|err| ToolMessage::from(err.to_string()))?;
        let ordinal = PathOrdinal::from(raw);
        let key = StoredText::from(path_str);
        self.paths.push(key.clone());
        let _old = self.path_ids.insert(key, ordinal);
        Ok(ordinal)
    }

    /// Validates UTF-8 and interns a symbol spelling by content, returning its answer `TextId`.
    ///
    /// # Errors
    ///
    /// Returns [`ToolMessage`] if `bytes` is not valid UTF-8 or the symbol table overflows `u32`.
    pub(crate) fn intern_symbol_bytes(
        &mut self,
        bytes: TextBytes<'_>,
    ) -> Result<TextId, ToolMessage> {
        let raw: &[u8] = bytes.into();
        let text = core::str::from_utf8(raw).map_err(|err| ToolMessage::from(err.to_string()))?;
        if let Some(&existing) = self.symbol_ids.get(text) {
            return Ok(existing);
        }
        let raw_id =
            u32::try_from(self.symbols.len()).map_err(|err| ToolMessage::from(err.to_string()))?;
        let id = TextId::from(raw_id);
        let key = StoredText::from(text);
        self.symbols.push(key.clone());
        let _old = self.symbol_ids.insert(key, id);
        Ok(id)
    }

    /// Borrows a previously interned symbol text by answer `TextId`.
    #[must_use = "Inspect the resolved symbol text for row comparison or decoding."]
    pub(crate) fn symbol_text(&self, id: TextId) -> Option<&StoredText> {
        match usize::try_from(u32::from(id)) {
            Ok(idx) => self.symbols.get(idx),
            Err(_) => None,
        }
    }

    /// Borrows a previously interned path text by [`PathOrdinal`].
    #[must_use = "Inspect the resolved path text for row comparison or decoding."]
    pub(crate) fn path_text(&self, id: PathOrdinal) -> Option<&StoredText> {
        match usize::try_from(u32::from(id)) {
            Ok(idx) => self.paths.get(idx),
            Err(_) => None,
        }
    }
}

impl AnswerWords {
    /// Creates an empty shared answer dictionary for one run.
    #[must_use = "Pass AnswerWords to AnswerTable::publish and attach it to RuleAnswer::Rows."]
    pub fn new() -> Self {
        Self::default()
    }

    /// Acquires a read guard held across a full decoding loop rather than per cell.
    #[must_use = "Decode answer cells through the returned read guard."]
    pub fn read(&self) -> AnswerWordsRead<'_> {
        let guard = self.storage.read().unwrap_or_else(PoisonError::into_inner);
        AnswerWordsRead { guard }
    }

    /// Executes a write closure under the exclusive dictionary lock.
    pub(crate) fn with_write<R>(&self, action: impl FnOnce(&mut AnswerWordsStorage) -> R) -> R {
        let mut guard = self.storage.write().unwrap_or_else(PoisonError::into_inner);
        action(&mut guard)
    }
}

impl AnswerWordsRead<'_> {
    /// Decodes a `Symbol` cell word to its UTF-8 text.
    #[must_use = "Inspect the decoded AnswerWord when formatting findings."]
    pub fn text(&self, cell: CellWord) -> AnswerWord {
        let raw = u64::from(cell);
        match u32::try_from(raw) {
            Ok(id) => match self.guard.symbol_text(TextId::from(id)) {
                Some(text) => AnswerWord::Known(text.to_answer_text()),
                None => AnswerWord::Unknown,
            },
            Err(_) => AnswerWord::Unknown,
        }
    }

    /// Decodes a `File` cell word to its repository-relative path.
    #[must_use = "Inspect the decoded AnswerWord when formatting finding paths."]
    pub fn path(&self, cell: CellWord) -> AnswerWord {
        let raw = u64::from(cell);
        match u32::try_from(raw) {
            Ok(id) => match self.guard.path_text(PathOrdinal::from(id)) {
                Some(path) => AnswerWord::Known(path.to_answer_text()),
                None => AnswerWord::Unknown,
            },
            Err(_) => AnswerWord::Unknown,
        }
    }
}

/// Comparable decoded cell value used for `OnePerKey` key matching and lexicographic tie-breaking.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum ComparableCell<'a> {
    /// Null sentinel sorts before every non-null value.
    Null,
    /// Node ordered by resolved path spelling then local position.
    Node {
        /// Resolved file path spelling.
        path: Option<&'a StoredText>,
        /// Node position in the file tree.
        pos: Position,
    },
    /// Symbol ordered by UTF-8 spelling.
    Symbol(Option<&'a StoredText>),
    /// File ordered by path spelling.
    File(Option<&'a StoredText>),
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
fn comparable_cell(
    kind: CellKind,
    word: TypedWord,
    dict: &AnswerWordsStorage,
) -> ComparableCell<'_> {
    let raw = u64::from(word);
    if raw == NULL_WORD {
        return ComparableCell::Null;
    }
    let low = u32::try_from(raw & u64::from(u32::MAX)).unwrap_or(u32::MAX);
    let high = u32::try_from(raw >> 32_u32).unwrap_or(u32::MAX);
    match kind {
        CellKind::Node => ComparableCell::Node {
            path: dict.path_text(PathOrdinal::from(high)),
            pos: Position::from(low),
        },
        CellKind::Symbol => ComparableCell::Symbol(dict.symbol_text(TextId::from(low))),
        CellKind::File => ComparableCell::File(dict.path_text(PathOrdinal::from(low))),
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
    dict: &AnswerWordsStorage,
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
    dict: &mut AnswerWordsStorage,
) -> Result<TypedWord, FileRefusal>
where
    L: core::ops::Index<TextId, Output = [u8]>,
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
            let answer_id = dict
                .intern_symbol_bytes(TextBytes::from(&source[sym_id]))
                .map_err(FileRefusal::Answer)?;
            Ok(TypedWord::from(u64::from(u32::from(answer_id))))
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
    dict: &AnswerWordsStorage,
) -> Vec<TypedCandidate> {
    if rows == RowKeeping::EveryRow {
        return candidates;
    }
    let mut index_by_key: BTreeMap<Vec<ComparableCell<'_>>, usize> = BTreeMap::new();
    let mut kept: Vec<TypedCandidate> = Vec::with_capacity(candidates.len());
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
        match index_by_key.entry(identity) {
            std::collections::btree_map::Entry::Vacant(slot) => {
                let pos = kept.len();
                let _inserted = slot.insert(pos);
                kept.push(candidate);
            }
            std::collections::btree_map::Entry::Occupied(slot) => {
                let pos = *slot.get();
                if let Some(existing) = kept.get_mut(pos)
                    && compare_typed_rows(&candidate.words, &existing.words, columns, dict)
                        == Ordering::Less
                {
                    *existing = candidate;
                }
            }
        }
    }
    kept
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

/// Context for direct publication of screen-certified [`LocatedNodes`].
pub(crate) struct CertifiedLocationContext<'a> {
    /// Proved tree positions and emitted location columns.
    pub located: LocatedNodes<'a>,
    /// Subject column ordinal in the emitted location shape.
    pub subject: ColumnNumber,
    /// Deduplication key column ordinals in the emitted location shape.
    pub keys: &'a [ColumnNumber],
    /// Row retention policy.
    pub rows: RowKeeping,
    /// Visited file identifier.
    pub file: FileId,
    /// Run-wide repository paths.
    pub paths: &'a [SourcePath<'a>],
    /// Lent file syntax tree.
    pub tree: &'a FileColumns,
}

impl<S> AnswerTable<S>
where
    S: Tables,
{
    /// Resolves the bound emit node, types every admitted candidate, deduplicates, locates, and packs answers.
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal::Answer`] if symbol UTF-8 or file-origin resolution fails, or
    /// propagates any refusal returned by `place`.
    pub fn publish<L>(
        request: PublishAnswers<'_, S, L>,
        place: impl FnMut(RowNumber) -> Result<AnswerPlace, FileRefusal>,
    ) -> Result<S::Answers, FileRefusal>
    where
        L: core::ops::Index<TextId, Output = [u8]>,
    {
        let PublishAnswers {
            words,
            buffers,
            plan,
            emit,
            absent,
            source,
            paths,
        } = request;
        let shape = ryo_operators::prepare::service::shape(plan, emit.bound.node);
        let columns = ryo_table::table::schema::Shape::as_ref(shape);
        let handle = match ryo_operators::run::service::table(buffers, emit.bound.node) {
            NodeTable::Absent | NodeTable::Empty => {
                return emit_candidates(buffers, shape, Vec::new(), place);
            }
            NodeTable::Materialized(table) => table,
        };
        let candidates = {
            let reader = ryo_operators::run::service::read(buffers, &handle);
            let row_count = usize::from(reader.rows());
            let width = columns.len();
            let subj_idx = usize::try_from(u32::from(emit.bound.subject)).unwrap_or(usize::MAX);
            let subj_kind = match columns.get(subj_idx) {
                Some(col) => col.kind,
                None => CellKind::Number,
            };
            let subj_cursor = reader.column(emit.bound.subject);
            words.with_write(|dict| -> Result<Vec<TypedCandidate>, FileRefusal> {
                let mut typed_rows = Vec::with_capacity(row_count);
                for row_idx in 0_usize..row_count {
                    let row_num = RowNumber::from(u32::try_from(row_idx).unwrap_or(u32::MAX));
                    let subj_cell = subj_cursor.at(row_num);
                    if subject_admitted(emit.admitted, subj_kind, subj_cell, emit.origin)
                        == RowAdmission::Skipped
                    {
                        continue;
                    }
                    let mut values = Vec::with_capacity(width);
                    for (col_idx, col) in columns.iter().enumerate() {
                        let col_num =
                            ColumnNumber::from(u32::try_from(col_idx).unwrap_or(u32::MAX));
                        let cell = reader.column(col_num).at(row_num);
                        let typed =
                            type_cell(col.kind, cell, emit.origin, absent, source, paths, dict)?;
                        values.push(typed);
                    }
                    typed_rows.push(TypedCandidate {
                        row: row_num,
                        words: values.into_boxed_slice(),
                    });
                }
                let mut retained = retain_candidates(
                    typed_rows,
                    emit.rows,
                    emit.bound.subject,
                    &emit.bound.key,
                    columns,
                    dict,
                );
                if emit.rows == RowKeeping::EveryRow && emit.origin == NodeOrigin::InCell {
                    retained.sort_by(|left, right| {
                        compare_typed_rows(&left.words, &right.words, columns, dict)
                    });
                }
                Ok(retained)
            })?
        };
        emit_candidates(buffers, shape, candidates, place)
    }
}

/// Builds the answer schema for a certified [`LocatedNodes`] emit.
fn location_shape(columns: &[LocationColumn]) -> Shape {
    let shape_cols: Vec<ShapeColumn> = columns
        .iter()
        .map(|col| match col {
            LocationColumn::File => ShapeColumn {
                name: ColumnName::from(LOCATION_FILE_COLUMN.to_owned()),
                kind: CellKind::File,
            },
            LocationColumn::Span => ShapeColumn {
                name: ColumnName::from(LOCATION_SPAN_COLUMN.to_owned()),
                kind: CellKind::Span,
            },
            LocationColumn::Node => ShapeColumn {
                name: ColumnName::from(LOCATION_NODE_COLUMN.to_owned()),
                kind: CellKind::Node,
            },
        })
        .collect();
    Shape::from(shape_cols)
}

/// Publishes answers certified by the screening pass.
pub(crate) struct LocationPublisher<I> {
    /// Recorder chosen by the rule dispatcher.
    instruments: I,
}

impl<I> LocationPublisher<I>
where
    I: instrumentation::Instruments,
{
    /// Bind the measurement adapter once per dispatcher.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Publishes a screen-certified `ExactCandidate` directly from proved tree positions.
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal::Answer`] if `ctx.file` has no source path in `ctx.paths`.
    pub(crate) fn publish<S>(
        &self,
        words: &AnswerWords,
        buffers: &mut FileBuffers<S>,
        ctx: &CertifiedLocationContext<'_>,
        locate_span: impl FnMut(ByteSpan) -> AnswerPlace,
    ) -> Result<S::Answers, FileRefusal>
    where
        S: Tables,
    {
        let point = crate::scan::types::ScanPoint::ScanPublish.into();
        let result = self.instruments.measure(point, || {
            publish_locations(words, buffers, ctx, locate_span)
        });
        if result.is_ok() {
            self.instruments
                .outcome(point, crate::scan::types::ScanOutcome::Certified.into());
        }
        result
    }
}

/// Publishes a screen-certified `ExactCandidate` directly from proved tree positions.
///
/// # Errors
///
/// Returns [`FileRefusal::Answer`] if `ctx.file` has no source path in `ctx.paths`.
fn publish_locations<S, I>(
    words: &AnswerWords,
    buffers: &mut FileBuffers<S>,
    ctx: &CertifiedLocationContext<'_>,
    mut locate_span: impl FnMut(ByteSpan) -> AnswerPlace,
) -> Result<S::Answers, FileRefusal>
where
    I: instrumentation::Instruments,
    S: Tables,
{
    let shape = location_shape(ctx.located.columns);
    let shape_columns = ryo_table::table::schema::Shape::as_ref(&shape);
    let file_idx = usize::try_from(u32::from(ctx.file)).unwrap_or(usize::MAX);
    let Some(&path) = ctx.paths.get(file_idx) else {
        return Err(FileRefusal::Answer(ToolMessage::from(
            FINDING_NO_SOURCE_ORIGIN.to_owned(),
        )));
    };
    let batch = words.with_write(|dict| -> Result<LocatedBatch, FileRefusal> {
        let origin = dict.intern_path(path).map_err(FileRefusal::Answer)?;
        let mut typed_rows = Vec::new();
        let mut row_spans = Vec::new();
        for pos in ctx.located.nodes.iter() {
            let span = ryo_tree::tree_read::types::Element::from((ctx.tree, pos)).span;
            let mut values = Vec::with_capacity(ctx.located.columns.len());
            for col in ctx.located.columns {
                let raw = match col {
                    LocationColumn::File => u64::from(u32::from(origin)),
                    LocationColumn::Span => {
                        (u64::from(u32::from(span.start)) << 32_u32)
                            | u64::from(u32::from(span.end))
                    }
                    LocationColumn::Node => {
                        (u64::from(u32::from(origin)) << 32_u32) | u64::from(u32::from(pos))
                    }
                };
                values.push(TypedWord::from(raw));
            }
            let row_num = RowNumber::from(u32::try_from(row_spans.len()).unwrap_or(u32::MAX));
            row_spans.push(span);
            typed_rows.push(TypedCandidate {
                row: row_num,
                words: values.into_boxed_slice(),
            });
        }
        let candidates = retain_candidates(
            typed_rows,
            ctx.rows,
            ctx.subject,
            ctx.keys,
            shape_columns,
            dict,
        );
        Ok(LocatedBatch {
            candidates,
            spans: row_spans,
        })
    })?;
    emit_candidates(buffers, &shape, batch.candidates, |row_num| {
        let idx = usize::try_from(u32::from(row_num)).unwrap_or(usize::MAX);
        let place = match batch.spans.get(idx) {
            Some(&span) => locate_span(span),
            None => AnswerPlace {
                line: Line::from(0_u32),
                column: LineColumn::from(0_u32),
            },
        };
        Ok(place)
    })
}
