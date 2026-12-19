// ignore: idiomatic.arch/file-length - Cohesive answer publication, certified location emission, and persistent 32-way radix chunk-tree dictionary service (`service/` groups are prohibited at top-level concept tier).
//! Publish retained materialized rows and certified locations.
use super::constants::{CHUNK_BITS, CHUNK_MASK, CHUNK_WIDTH};
use super::interface::{AnswersServicePort, AnswersSessionServicePort, LocationsServicePort};
use super::types::{
    AbsentWord, AdmittedFiles, AnswerPlace, AnswerPlaces, AnswerText, AnswerWord, AnswerWords,
    AnswerWordsIndex, AnswerWordsRead, CertifiedLocationContext, CertifiedOutputContext,
    CertifiedPublish, ChunkBranch, ChunkChild, ChunkLeaf, ChunkLen, ChunkShift, LocatedBatch,
    NodeOrigin, PathOrdinal, PersistentTextChunks, PublishAnswers, RowAdmission, RowKeeping,
    StoredText, TypedCandidate, TypedWord,
};
use crate::scan::constants::{
    FINDING_NO_SOURCE_ORIGIN, LOCATION_FILE_COLUMN, LOCATION_NODE_COLUMN, LOCATION_SPAN_COLUMN,
    NODE_NO_SOURCE_ORIGIN, NULL_WORD,
};
use crate::scan::errors::FileRefusal;
use crate::scan::types::{ScanOutcome, ScanPoint};
use crate::screen::concepts::exact::types::{
    ExactConstant, ExactFlag, ExactOutputColumn, LocationColumn,
};
use crate::screen::constants::EMPTY_BYTES;
use core::borrow::Borrow;
use core::cmp::Ordering;
use core::fmt::{Debug, Display, Formatter, Result as FmtResult};
use core::marker::PhantomData;
use core::ops::Index;
use instrumentation::Instruments;
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_language::author::types::{SourcePath, ToolMessage};
use ryo_operators::prepare::types::PreparedNode;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::{NodeTable, TextCarriage};
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_relations::cells::types::{FileId, Flag, Integer};
use ryo_symbols::lookup::types::{TextBytes, TextCount, TextId};
use ryo_table::answer_write::interface::AnswerWriteServicePort as _;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{
    AnswerLocation, ByteSpan, CellKind, CellWord, ColumnName, Half, Offset, Position, RowCount,
    RowNumber, ShapeColumn,
};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::locate::types::{Line, LineColumn};
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;
use ryo_tree::tree_read::types::{Element, Presence, TokenText};
use std::collections::{BTreeMap, btree_map::Entry};
use std::sync::Arc;

impl StoredText {
    /// Clones the text into an owned [`AnswerText`].
    #[must_use = "Return or compare the owned AnswerText."]
    fn to_answer_text(&self) -> AnswerText {
        AnswerText::from(self.0.as_ref().to_owned())
    }
}

/// Inserts `value` at append position `idx`, cloning only shared nodes along the active path.
fn insert_chunk_node(
    slot: &mut Option<ChunkChild>,
    shift: ChunkShift,
    idx: ChunkLen,
    value: StoredText,
) {
    let shift_val = u32::from(shift);
    let raw_idx = usize::from(idx);
    if shift_val == 0_u32 {
        let child = slot.get_or_insert_with(|| {
            ChunkChild::Leaf(Arc::new(ChunkLeaf {
                len: ChunkLen::from(0_usize),
                items: [const { None }; CHUNK_WIDTH],
            }))
        });
        let ChunkChild::Leaf(arc) = child else {
            return;
        };
        let leaf = Arc::make_mut(arc);
        let pos = raw_idx & CHUNK_MASK;
        if let Some(entry) = leaf.items.get_mut(pos) {
            *entry = Some(value);
            leaf.len = ChunkLen::from(usize::from(leaf.len).max(pos + 1_usize));
        }
        return;
    }
    let child = slot.get_or_insert_with(|| {
        ChunkChild::Branch(Arc::new(ChunkBranch {
            len: ChunkLen::from(0_usize),
            children: [const { None }; CHUNK_WIDTH],
        }))
    });
    let ChunkChild::Branch(arc) = child else {
        return;
    };
    let branch = Arc::make_mut(arc);
    let child_idx = (raw_idx >> shift_val) & CHUNK_MASK;
    if let Some(child_slot) = branch.children.get_mut(child_idx) {
        insert_chunk_node(
            child_slot,
            ChunkShift::from(shift_val - CHUNK_BITS),
            idx,
            value,
        );
        branch.len = ChunkLen::from(usize::from(branch.len).max(child_idx + 1_usize));
    }
}

impl PersistentTextChunks {
    /// Appends `value` to the persistent tree, reusing uniquely owned tail leaves in place.
    fn push(&mut self, value: StoredText) {
        let idx = usize::from(self.len);
        while (idx >> CHUNK_BITS) >= (1_usize << u32::from(self.shift)) {
            let old_root = core::mem::take(&mut self.root);
            let mut children = [const { None }; CHUNK_WIDTH];
            if let Some(first) = children.first_mut() {
                *first = old_root;
            }
            self.root = Some(ChunkChild::Branch(Arc::new(ChunkBranch {
                len: ChunkLen::from(1_usize),
                children,
            })));
            self.shift = ChunkShift::from(u32::from(self.shift) + CHUNK_BITS);
        }
        insert_chunk_node(&mut self.root, self.shift, ChunkLen::from(idx), value);
        self.len = ChunkLen::from(idx + 1_usize);
    }

    /// Borrows the entry at `idx` in O(log₃₂ N) (≤ 7 hops) without locking.
    #[must_use = "Inspect the resolved text entry."]
    fn get(&self, idx: ChunkLen) -> Option<&StoredText> {
        let raw_idx = usize::from(idx);
        if raw_idx >= usize::from(self.len) {
            return None;
        }
        let mut node = self.root.as_ref()?;
        let mut shift = u32::from(self.shift);
        while shift > 0_u32 {
            let ChunkChild::Branch(branch) = node else {
                return None;
            };
            let child_idx = (raw_idx >> shift) & CHUNK_MASK;
            node = branch.children.get(child_idx)?.as_ref()?;
            shift -= CHUNK_BITS;
        }
        let ChunkChild::Leaf(leaf) = node else {
            return None;
        };
        leaf.items.get(raw_idx & CHUNK_MASK)?.as_ref()
    }
}

impl AnswerWords {
    /// Borrows a previously interned symbol text by answer `TextId`.
    #[must_use = "Inspect the resolved symbol text for row comparison or decoding."]
    fn symbol_text(&self, id: TextId) -> Option<&StoredText> {
        match usize::try_from(u32::from(id)) {
            Ok(idx) => self.symbols.get(ChunkLen::from(idx)),
            Err(_) => None,
        }
    }

    /// Borrows a previously interned path text by [`PathOrdinal`].
    #[must_use = "Inspect the resolved path text for row comparison or decoding."]
    fn path_text(&self, id: PathOrdinal) -> Option<&StoredText> {
        match usize::try_from(u32::from(id)) {
            Ok(idx) => self.paths.get(ChunkLen::from(idx)),
            Err(_) => None,
        }
    }
}

impl From<&AnswerWordsIndex> for AnswerWords {
    #[inline]
    fn from(index: &AnswerWordsIndex) -> Self {
        index.words.clone()
    }
}

impl Display for AnswerText {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.as_ref())
    }
}

impl Borrow<str> for StoredText {
    #[inline]
    fn borrow(&self) -> &str {
        self.0.as_ref()
    }
}

impl From<&str> for StoredText {
    #[inline]
    fn from(value: &str) -> Self {
        Self(value.into())
    }
}

impl AnswerWordsIndex {
    /// Interns a repository path with a single index lookup and persistent chunk append.
    fn intern_path(&mut self, path: SourcePath<'_>) -> Result<PathOrdinal, ToolMessage> {
        let path_str = path.as_ref();
        if let Some(&existing) = self.path_ids.get(path_str) {
            return Ok(existing);
        }
        let raw = u32::try_from(usize::from(self.words.paths.len))
            .map_err(|err| ToolMessage::from(err.to_string()))?;
        let ordinal = PathOrdinal::from(raw);
        let key = StoredText::from(path_str);
        self.words.paths.push(key.clone());
        let _old = self.path_ids.insert(key, ordinal);
        Ok(ordinal)
    }

    /// Validates UTF-8 and interns a symbol spelling with a single index lookup.
    fn intern_symbol(&mut self, bytes: TextBytes<'_>) -> Result<TextId, ToolMessage> {
        let raw: &[u8] = bytes.into();
        let text = core::str::from_utf8(raw).map_err(|err| ToolMessage::from(err.to_string()))?;
        if let Some(&existing) = self.symbol_ids.get(text) {
            return Ok(existing);
        }
        let raw_id = u32::try_from(usize::from(self.words.symbols.len))
            .map_err(|err| ToolMessage::from(err.to_string()))?;
        let id = TextId::from(raw_id);
        let key = StoredText::from(text);
        self.words.symbols.push(key.clone());
        let _old = self.symbol_ids.insert(key, id);
        Ok(id)
    }
}

impl Debug for PublishAnswers<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(PublishAnswers))
            .field(stringify!(emit), &self.emit)
            .field(stringify!(absent), &self.absent)
            .field(stringify!(paths), &self.paths.len())
            .finish_non_exhaustive()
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
fn comparable_cell(kind: CellKind, word: TypedWord, dict: &AnswerWords) -> ComparableCell<'_> {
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
    dict: &AnswerWords,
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
fn subject_admitted(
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
impl<S, R, P, L: Index<TextId, Output = [u8]>> PublicationWriter<'_, P, S, R, L>
where
    for<'d> TextCount: From<&'d L>,
{
    /// Resolves and interns one cell word during candidate typing.
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal::Answer`] if symbol UTF-8 or file-origin resolution fails.
    fn type_cell(
        &self,
        kind: CellKind,
        cell: CellWord,
        origin: NodeOrigin,
        absent: AbsentWord,

        paths: &[SourcePath<'_>],
        words: &mut AnswerWordsIndex,
    ) -> Result<TypedWord, FileRefusal> {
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
                let origin_id = words.intern_path(path).map_err(FileRefusal::Answer)?;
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
                let origin_id = words.intern_path(path).map_err(FileRefusal::Answer)?;
                Ok(TypedWord::from(u64::from(u32::from(origin_id))))
            }
            CellKind::Symbol => {
                let sym_id = TextId::from(
                    u32::try_from(raw)
                        .map_err(|err| FileRefusal::Answer(ToolMessage::from(err.to_string())))?,
                );
                if absent == AbsentWord::Known(sym_id) {
                    return Ok(TypedWord::from(NULL_WORD));
                }
                if raw >= u64::from(TextCount::from(self.source)) {
                    return Err(FileRefusal::Answer(ToolMessage::from(format!(
                        "symbol outside the source dictionary: {raw}"
                    ))));
                }
                let answer_id = words
                    .intern_symbol(TextBytes::from(&self.source[sym_id]))
                    .map_err(FileRefusal::Answer)?;
                Ok(TypedWord::from(u64::from(u32::from(answer_id))))
            }
            CellKind::Number | CellKind::Span | CellKind::Flag => Ok(TypedWord::from(raw)),
        }
    }
}
/// Deduplicates typed candidates according to `rows`, keeping lexicographically first payloads.
#[must_use = "Emit the retained TypedCandidate rows into S::Answers."]
fn retain_candidates(
    candidates: Vec<TypedCandidate>,
    rows: RowKeeping,
    subject: ColumnNumber,
    keys: &[ColumnNumber],
    columns: &[ShapeColumn],
    dict: &AnswerWords,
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
            Entry::Vacant(slot) => {
                let pos = kept.len();
                let _inserted = slot.insert(pos);
                kept.push(candidate);
            }
            Entry::Occupied(slot) => {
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

/// Worker policy for materialized and certified output.
pub(super) struct AnswersService<I> {
    /// Recorder for this worker and its borrowed operations.
    instruments: I,
}
impl<I: Instruments> AnswersService<I> {
    /// Keep the selected collaborators for this worker’s lifetime.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
/// Borrowed source dictionary and worker for one materialized result.
pub(super) struct PublicationWriter<'a, P, S, R, L> {
    /// Policy chosen when the worker opened.
    policy: &'a P,
    /// Worker that owns the answer allocation.
    runner: &'a mut R,
    /// Source for the requested row projection.
    source: &'a L,
    /// Store selected by the bound worker.
    store: PhantomData<fn() -> S>,
}
impl<'a, P, S, R, L> PublicationWriter<'a, P, S, R, L> {
    /// Borrow the selected inputs for one operation.
    pub(super) fn with(policy: &'a P, runner: &'a mut R, source: &'a L) -> Self {
        Self {
            policy,
            runner,
            source,
            store: PhantomData,
        }
    }
}
impl<'a, P, S, R, L> From<(&'a P, &'a mut R, &'a L)> for PublicationWriter<'a, P, S, R, L> {
    fn from((policy, runner, source): (&'a P, &'a mut R, &'a L)) -> Self {
        Self::with(policy, runner, source)
    }
}
/// Borrowed source locator and worker for certified positions.
pub(super) struct LocationWriter<'a, P, S, R, L> {
    /// Policy chosen when the worker opened.
    policy: &'a P,
    /// Worker that owns the answer allocation.
    runner: &'a mut R,
    /// Source for the requested row projection.
    source: &'a mut L,
    /// Store selected by the bound worker.
    store: PhantomData<fn() -> S>,
}
impl<'a, P, S, R, L> LocationWriter<'a, P, S, R, L> {
    /// Borrow the selected inputs for one operation.
    pub(super) fn with(policy: &'a P, runner: &'a mut R, source: &'a mut L) -> Self {
        Self {
            policy,
            runner,
            source,
            store: PhantomData,
        }
    }
}
impl<'a, P, S, R, L> From<(&'a P, &'a mut R, &'a mut L)> for LocationWriter<'a, P, S, R, L> {
    fn from((policy, runner, source): (&'a P, &'a mut R, &'a mut L)) -> Self {
        Self::with(policy, runner, source)
    }
}
impl<I: Instruments> AnswersServicePort for AnswersService<I> {
    type Session<'a, S, R, L>
        = PublicationWriter<'a, Self, S, R, L>
    where
        Self: 'a,
        S: Tables + 'a,
        R: RunServicePort<S> + 'a,
        L: Index<TextId, Output = [u8]> + 'a,
        for<'d> TextCount: From<&'d L>;
    type Locations<'a, S, R, L>
        = LocationWriter<'a, Self, S, R, L>
    where
        Self: 'a,
        S: Tables + 'a,
        R: RunServicePort<S> + 'a,
        L: FnMut(ByteSpan) -> AnswerPlace + 'a;
    fn intern_symbol(
        &self,
        words: &mut AnswerWordsIndex,
        bytes: TextBytes<'_>,
    ) -> Result<TextId, ToolMessage> {
        words.intern_symbol(bytes)
    }
    fn intern_path(
        &self,
        words: &mut AnswerWordsIndex,
        path: SourcePath<'_>,
    ) -> Result<PathOrdinal, ToolMessage> {
        words.intern_path(path)
    }

    fn read<'a>(&self, words: &'a AnswerWords) -> AnswerWordsRead<'a> {
        AnswerWordsRead { words }
    }
    fn text(&self, read: &AnswerWordsRead<'_>, cell: CellWord) -> AnswerWord {
        let raw = u64::from(cell);
        match u32::try_from(raw) {
            Ok(id) => match read.words.symbol_text(TextId::from(id)) {
                Some(text) => AnswerWord::Known(text.to_answer_text()),
                None => AnswerWord::Unknown,
            },
            Err(_) => AnswerWord::Unknown,
        }
    }

    fn path(&self, read: &AnswerWordsRead<'_>, cell: CellWord) -> AnswerWord {
        let raw = u64::from(cell);
        match u32::try_from(raw) {
            Ok(id) => match read.words.path_text(PathOrdinal::from(id)) {
                Some(path) => AnswerWord::Known(path.to_answer_text()),
                None => AnswerWord::Unknown,
            },
            Err(_) => AnswerWord::Unknown,
        }
    }
}
impl<I: Instruments, S: Tables, R: RunServicePort<S>, L: Index<TextId, Output = [u8]>>
    AnswersSessionServicePort for PublicationWriter<'_, AnswersService<I>, S, R, L>
where
    for<'d> TextCount: From<&'d L>,
{
    type Store = S;
    fn publish(&mut self, request: PublishAnswers<'_>) -> Result<S::Answers, FileRefusal> {
        self.policy
            .instruments
            .measure(ScanPoint::ScanPublish.into(), || {
                let PublishAnswers {
                    words,
                    plan,
                    emit,
                    absent,
                    paths,
                    places: AnswerPlaces::Indexed(places),
                } = request;
                let shape = PreparedNode::from((plan, emit.bound.node)).shape;
                let columns = Shape::as_ref(shape);
                let retained = match self.runner.table(emit.bound.node) {
                    NodeTable::Absent | NodeTable::Empty => Vec::new(),
                    NodeTable::Materialized(handle) => {
                        let reader = self.runner.as_ref().read(&handle);
                        let row_count = usize::from(reader.rows());
                        let width = columns.len();
                        let subj_idx =
                            usize::try_from(u32::from(emit.bound.subject)).unwrap_or(usize::MAX);
                        let subj_kind = match columns.get(subj_idx) {
                            Some(col) => col.kind,
                            None => CellKind::Number,
                        };
                        let subj_cursor = reader.column(emit.bound.subject);
                        let mut typed_rows = Vec::with_capacity(row_count);
                        for row_idx in 0_usize..row_count {
                            let row_num =
                                RowNumber::from(u32::try_from(row_idx).unwrap_or(u32::MAX));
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
                                let typed = self.type_cell(
                                    col.kind,
                                    cell,
                                    emit.origin,
                                    absent,
                                    paths,
                                    words,
                                )?;
                                values.push(typed);
                            }
                            typed_rows.push(TypedCandidate {
                                row: row_num,
                                words: values.into_boxed_slice(),
                            });
                        }
                        let dict = words.as_ref();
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
                        retained
                    }
                };
                let buffers = &mut *self.runner;
                let prepared = buffers.writes().prepare(shape);
                let mut writer = buffers
                    .writes()
                    .write_answers(&prepared, RowCount::from(retained.len()));
                for candidate in retained {
                    let location = indexed_place(places, candidate.row);
                    let packed = candidate
                        .words
                        .iter()
                        .map(|word| CellWord::from(u64::from(*word)))
                        .collect();
                    writer.answer(packed, location);
                }
                Ok(writer.finish())
            })
    }
}
/// Resolves one generalized [`ExactOutputColumn`] cell into a [`TypedWord`], returning `Ok(None)`
/// when a span, UTF-8 sequence, or kind code could fault and requires fallback to operator eval.
fn resolve_certified_cell<L, T>(
    col: &ExactOutputColumn,
    pos: Position,
    elem: Element<'_>,
    origin: PathOrdinal,
    absent_is_empty: Presence,
    ctx: &CertifiedOutputContext<'_, L, T>,
    words: &mut AnswerWordsIndex,
) -> Result<Option<TypedWord>, FileRefusal>
where
    L: Index<TextId, Output = [u8]>,
    for<'d> TextCount: From<&'d L>,
    T: TreeLookupServicePort,
{
    let span = elem.span;
    let raw = match col {
        ExactOutputColumn::Location(LocationColumn::File) => u64::from(u32::from(origin)),
        ExactOutputColumn::Location(LocationColumn::Span) => {
            (u64::from(u32::from(span.start)) << 32_u32) | u64::from(u32::from(span.end))
        }
        ExactOutputColumn::Location(LocationColumn::Node) => {
            (u64::from(u32::from(origin)) << 32_u32) | u64::from(u32::from(pos))
        }
        ExactOutputColumn::NodeKind => {
            let kind_code = usize::from(u16::from(elem.kind));
            let Some(&word) = ctx.kind_words.get(kind_code) else {
                return Ok(None);
            };
            let raw_word = u64::from(word);
            if raw_word == NULL_WORD {
                return Ok(Some(TypedWord::from(NULL_WORD)));
            }
            let sym_id = TextId::from(
                u32::try_from(raw_word)
                    .map_err(|err| FileRefusal::Answer(ToolMessage::from(err.to_string())))?,
            );
            if ctx.absent == AbsentWord::Known(sym_id) {
                return Ok(Some(TypedWord::from(NULL_WORD)));
            }
            if raw_word >= u64::from(TextCount::from(ctx.dictionary)) {
                return Err(FileRefusal::Answer(ToolMessage::from(format!(
                    "symbol outside the source dictionary: {raw_word}"
                ))));
            }
            let answer_id = words
                .intern_symbol(TextBytes::from(&ctx.dictionary[sym_id]))
                .map_err(FileRefusal::Answer)?;
            return Ok(Some(TypedWord::from(u64::from(u32::from(answer_id)))));
        }
        ExactOutputColumn::NodeText => {
            let kind_code = usize::from(u16::from(elem.kind));
            let bytes: &[u8] = if ctx.text_kinds.get(kind_code) == Some(&TextCarriage::Carries) {
                match ctx.tree_lookup.decoded_of(ctx.tree, pos) {
                    TokenText::Decoded(text) => <&str>::from(text).as_bytes(),
                    TokenText::AsWritten => {
                        let Ok(start) = usize::try_from(u32::from(span.start)) else {
                            return Ok(None);
                        };
                        let Ok(end) = usize::try_from(u32::from(span.end)) else {
                            return Ok(None);
                        };
                        let Some(slice) = <&[u8]>::from(ctx.source_bytes).get(start..end) else {
                            return Ok(None);
                        };
                        if core::str::from_utf8(slice).is_err() {
                            return Ok(None);
                        }
                        slice
                    }
                }
            } else {
                EMPTY_BYTES
            };
            if bytes.is_empty() && absent_is_empty == Presence::Present {
                NULL_WORD
            } else {
                let id = words
                    .intern_symbol(TextBytes::from(bytes))
                    .map_err(FileRefusal::Answer)?;
                u64::from(u32::from(id))
            }
        }
        ExactOutputColumn::Constant(ExactConstant::Symbol(text)) => {
            if text.0.is_empty() && absent_is_empty == Presence::Present {
                NULL_WORD
            } else {
                let id = words
                    .intern_symbol(TextBytes::from(text.0.as_bytes()))
                    .map_err(FileRefusal::Answer)?;
                u64::from(u32::from(id))
            }
        }
        ExactOutputColumn::Constant(ExactConstant::Number(n)) => i64::from(*n).cast_unsigned(),
        ExactOutputColumn::Constant(ExactConstant::Flag(ExactFlag::False)) => 0_u64,
        ExactOutputColumn::Constant(ExactConstant::Flag(ExactFlag::True)) => 1_u64,
    };
    Ok(Some(TypedWord::from(raw)))
}

/// Deduplicates typed candidates by full row equality in encounter order for distinct projections.
fn dedup_distinct_rows(candidates: Vec<TypedCandidate>) -> Vec<TypedCandidate> {
    let mut seen: FxHashSet<Box<[TypedWord]>> =
        FxHashSet::with_capacity_and_hasher(candidates.len(), FxBuildHasher);
    let mut kept = Vec::with_capacity(candidates.len());
    for candidate in candidates {
        if seen.insert(candidate.words.clone()) {
            kept.push(candidate);
        }
    }
    kept
}

/// Collects certified candidate rows for `ctx`, returning `Ok(None)` when any cell requires fallback.
fn collect_certified_batch<D, T>(
    words: &mut AnswerWordsIndex,
    ctx: &CertifiedOutputContext<'_, D, T>,
) -> Result<Option<LocatedBatch>, FileRefusal>
where
    D: Index<TextId, Output = [u8]>,
    for<'d> TextCount: From<&'d D>,
    T: TreeLookupServicePort,
{
    let shape_columns = Shape::as_ref(ctx.shape);
    if ctx.certified.columns.len() != shape_columns.len() {
        return Ok(None);
    }
    let file_idx = usize::try_from(u32::from(ctx.file)).unwrap_or(usize::MAX);
    let Some(&path) = ctx.paths.get(file_idx) else {
        return Err(FileRefusal::Answer(ToolMessage::from(
            FINDING_NO_SOURCE_ORIGIN.to_owned(),
        )));
    };
    let absent_is_empty = match ctx.absent {
        AbsentWord::Known(id)
            if u64::from(u32::from(id)) < u64::from(TextCount::from(ctx.dictionary))
                && ctx.dictionary[id].is_empty() =>
        {
            Presence::Present
        }
        AbsentWord::Known(_) | AbsentWord::Missing => Presence::Absent,
    };
    let origin = words.intern_path(path).map_err(FileRefusal::Answer)?;
    let mut typed_rows = Vec::new();
    let mut row_spans = Vec::new();
    for pos in ctx.certified.nodes {
        let elem = Element::from((ctx.tree, pos));
        let span = elem.span;
        let mut values = Vec::with_capacity(ctx.certified.columns.len());
        for col in ctx.certified.columns {
            let Some(typed) =
                resolve_certified_cell(col, pos, elem, origin, absent_is_empty, ctx, words)?
            else {
                return Ok(None);
            };
            values.push(typed);
        }
        let row_num = RowNumber::from(u32::try_from(row_spans.len()).unwrap_or(u32::MAX));
        row_spans.push(span);
        typed_rows.push(TypedCandidate {
            row: row_num,
            words: values.into_boxed_slice(),
        });
    }
    let candidates =
        if ctx.rows == RowKeeping::EveryRow && ctx.certified.distinct == Presence::Present {
            dedup_distinct_rows(typed_rows)
        } else {
            retain_candidates(
                typed_rows,
                ctx.rows,
                ctx.subject,
                ctx.keys,
                shape_columns,
                words.as_ref(),
            )
        };
    Ok(Some(LocatedBatch {
        candidates,
        spans: row_spans,
    }))
}

/// Builds the answer schema for a certified `LocatedNodes` emit.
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

impl<I: Instruments, S: Tables, R: RunServicePort<S>, L: FnMut(ByteSpan) -> AnswerPlace>
    LocationsServicePort for LocationWriter<'_, AnswersService<I>, S, R, L>
{
    type Store = S;
    fn publish_locations(
        &mut self,
        words: &mut AnswerWordsIndex,
        ctx: &CertifiedLocationContext<'_>,
    ) -> Result<S::Answers, FileRefusal> {
        let point = ScanPoint::ScanPublish.into();
        let result = self.policy.instruments.measure(point, || {
            let shape = location_shape(ctx.located.columns);
            let shape_columns = Shape::as_ref(&shape);
            let file_idx = usize::try_from(u32::from(ctx.file)).unwrap_or(usize::MAX);
            let Some(&path) = ctx.paths.get(file_idx) else {
                return Err(FileRefusal::Answer(ToolMessage::from(
                    FINDING_NO_SOURCE_ORIGIN.to_owned(),
                )));
            };
            let batch = {
                let origin = words.intern_path(path).map_err(FileRefusal::Answer)?;
                let mut typed_rows = Vec::new();
                let mut row_spans = Vec::new();
                for pos in ctx.located.nodes {
                    let span = Element::from((ctx.tree, pos)).span;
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
                    let row_num =
                        RowNumber::from(u32::try_from(row_spans.len()).unwrap_or(u32::MAX));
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
                    words.as_ref(),
                );
                LocatedBatch {
                    candidates,
                    spans: row_spans,
                }
            };
            let mut place = |row_num: RowNumber| {
                let idx = usize::try_from(u32::from(row_num)).unwrap_or(usize::MAX);
                match batch.spans.get(idx) {
                    Some(&span) => (self.source)(span),
                    None => AnswerPlace {
                        line: Line::from(0_u32),
                        column: LineColumn::from(0_u32),
                    },
                }
            };
            let retained = batch.candidates;
            let buffers = &mut *self.runner;
            let prepared = buffers.writes().prepare(&shape);
            let mut writer = buffers
                .writes()
                .write_answers(&prepared, RowCount::from(retained.len()));
            for candidate in retained {
                let pos = place(candidate.row);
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
        });
        if result.is_ok() {
            self.policy
                .instruments
                .outcome(point, ScanOutcome::Certified.into());
        }
        result
    }

    fn publish_certified<D, T>(
        &mut self,
        words: &mut AnswerWordsIndex,
        ctx: &CertifiedOutputContext<'_, D, T>,
    ) -> Result<CertifiedPublish<S::Answers>, FileRefusal>
    where
        D: Index<TextId, Output = [u8]>,
        for<'d> TextCount: From<&'d D>,
        T: TreeLookupServicePort,
    {
        let point = ScanPoint::ScanPublish.into();
        let result = self.policy.instruments.measure(point, || {
            let Some(batch) = collect_certified_batch(words, ctx)? else {
                return Ok(CertifiedPublish::Fallback);
            };
            let mut place = |row_num: RowNumber| {
                let idx = usize::try_from(u32::from(row_num)).unwrap_or(usize::MAX);
                match batch.spans.get(idx) {
                    Some(&span) => (self.source)(span),
                    None => AnswerPlace {
                        line: Line::from(0_u32),
                        column: LineColumn::from(0_u32),
                    },
                }
            };
            let retained = batch.candidates;
            let buffers = &mut *self.runner;
            let prepared = buffers.writes().prepare(ctx.shape);
            let mut writer = buffers
                .writes()
                .write_answers(&prepared, RowCount::from(retained.len()));
            for candidate in retained {
                let pos = place(candidate.row);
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
            Ok(CertifiedPublish::Published(writer.finish()))
        });
        if matches!(result, Ok(CertifiedPublish::Published(_))) {
            self.policy
                .instruments
                .outcome(point, ScanOutcome::Certified.into());
        }
        result
    }
}

impl Debug for AnswerWords {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(AnswerWords))
            .field(stringify!(paths), &self.paths.len)
            .field(stringify!(symbols), &self.symbols.len)
            .finish()
    }
}
impl Debug for AnswerWordsIndex {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(AnswerWordsIndex))
            .field(stringify!(paths), &self.words.paths.len)
            .field(stringify!(symbols), &self.words.symbols.len)
            .finish_non_exhaustive()
    }
}
impl Debug for AnswerWordsRead<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(AnswerWordsRead))
            .field(stringify!(paths), &self.words.paths.len)
            .field(stringify!(symbols), &self.words.symbols.len)
            .finish()
    }
}
impl Debug for CertifiedLocationContext<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(CertifiedLocationContext))
            .field(stringify!(file), &self.file)
            .field(stringify!(subject), &self.subject)
            .finish_non_exhaustive()
    }
}
impl<L, T> Debug for CertifiedOutputContext<'_, L, T> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(CertifiedOutputContext))
            .field(stringify!(file), &self.file)
            .field(stringify!(subject), &self.subject)
            .finish_non_exhaustive()
    }
}

/// Translate the original row ordinal into the location accompanying its retained answer.
fn indexed_place(places: &[AnswerPlace], rn: RowNumber) -> AnswerLocation {
    let idx = usize::try_from(u32::from(rn)).unwrap_or(usize::MAX);
    let pos = places.get(idx).copied().unwrap_or(AnswerPlace {
        line: Line::from(0_u32),
        column: LineColumn::from(0_u32),
    });
    AnswerLocation {
        line: Half::from(u32::from(pos.line)),
        column: Half::from(u32::from(pos.column)),
    }
}
