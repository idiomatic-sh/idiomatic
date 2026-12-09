//! Worker-to-destination table packing (`WorkerTransfer`), per-source mapping, and join helpers.

use super::interface::CarryNumbers;
use super::types::Handover;
use crate::cross_file::concepts::joined::types::JoinedHandovers;
use crate::scan::concepts::answers::types::AbsentWord;
use crate::scan::concepts::crossing_origins::types::CarrySource;
use crate::scan::types::FileLanguage;
use rustc_hash::FxHashMap;
use ryo_language::SourcePath;
use ryo_relations::FileId;
use ryo_symbols::{Dictionary, FrozenDictionary, Intern as _, Lookup as _, TextBytes, TextId};
use ryo_table::{
    CellKind, CellWord, ColumnNumber, ColumnRead as _, Half, PackTables, PackedColumn, RowNumber,
    StoredRead as _, TableColumns as _, TableError, Tables,
};

/// One source table offered to [`WorkerTransfer::carry`].
pub(crate) struct CarryBlock<'t, B, T> {
    /// Block identifier passed through to the publish callback.
    pub block: B,
    /// Source table handle to pack.
    pub table: &'t T,
    /// Retained column ordinals; unmentioned columns collapse to NULL constants.
    pub retained: &'t [ColumnNumber],
}

/// Per-worker canonical file and word renumbering tables produced during handover join.
pub(crate) struct CanonicalMaps {
    /// Worker-local file ID -> joined canonical file ID per worker.
    pub file_maps: Vec<Vec<Half>>,
    /// Worker-local word ID -> joined canonical word ID per worker.
    pub word_maps: Vec<Vec<Half>>,
}

/// The packing capability and numbering for this source and destination.
pub(crate) struct WorkerTransfer<'a, S, N> {
    /// Packing store or worker buffers.
    store: &'a mut S,
    /// Per-source file and symbol mapper.
    numbers: &'a mut N,
}

impl<'a, S, N> WorkerTransfer<'a, S, N>
where
    S: PackTables,
    N: CarryNumbers,
{
    /// Bind the worker resources once for the tables produced by this source.
    pub(crate) const fn new(store: &'a mut S, numbers: &'a mut N) -> Self {
        Self { store, numbers }
    }

    /// Publish each packed block before requesting another table from this source.
    ///
    /// # Errors
    ///
    /// Returns the first packing error. Earlier blocks remain published.
    pub(crate) fn carry<'t, B>(
        &mut self,
        home: CellWord,
        blocks: impl IntoIterator<Item = CarryBlock<'t, B, S::Table>>,
        mut publish: impl FnMut(B, S::Packed),
    ) -> Result<(), TableError>
    where
        S::Table: 't,
    {
        for item in blocks {
            publish(item.block, self.pack(item.table, home, item.retained)?);
        }
        Ok(())
    }

    /// Translate only retained identifiers, then give the columns to their representation owner.
    ///
    /// # Errors
    ///
    /// Returns [`TableError`] on unknown source files, invalid nodes, unknown words, missing
    /// public absent identity, or packing mismatches.
    pub(crate) fn pack(
        &mut self,
        table: &S::Table,
        home: CellWord,
        retained: &[ColumnNumber],
    ) -> Result<S::Packed, TableError> {
        let origin = self.numbers.file(home)?;
        let reader = self.store.columns(table);
        let width = usize::from(reader.width());
        let rows = usize::from(reader.rows());
        let absent = CellWord::from(u64::MAX);
        if rows == 0_usize {
            let columns = std::iter::repeat_n(absent, width).map(PackedColumn::Constant);
            return self.store.pack(table, CellWord::from(0_u64), columns);
        }
        let mut columns = Vec::with_capacity(width);
        columns.resize_with(width, || PackedColumn::Constant(absent));
        for &requested in retained {
            if let Ok(index) = usize::try_from(u32::from(requested))
                && let Some(slot) = columns.get_mut(index)
            {
                *slot = PackedColumn::Original;
            }
        }
        for (ordinal, slot) in (0_u32..=u32::MAX).zip(&mut columns) {
            if !matches!(slot, PackedColumn::Original) {
                continue;
            }
            let column = ColumnNumber::from(ordinal);
            let kind = reader.kind(column);
            if matches!(kind, CellKind::Span | CellKind::Number | CellKind::Flag) {
                continue;
            }
            let last = u32::try_from(rows - 1_usize).map_err(|_err| TableError::TooManyRows)?;
            let cursor = reader.column(column);
            let ordinals = (0_u32..=last).map(RowNumber::from);
            if kind == CellKind::File && ordinals.clone().all(|row| cursor.at(row) == home) {
                *slot = PackedColumn::Constant(origin);
                continue;
            }
            let mut translated = Vec::with_capacity(rows);
            for row in ordinals {
                let word = cursor.at(row);
                let mapped = match kind {
                    _ if word == absent => word,
                    CellKind::File if word == home => origin,
                    CellKind::File => self.numbers.file(word)?,
                    CellKind::Symbol => self.numbers.word(word)?,
                    CellKind::Node => {
                        let node = u32::try_from(u64::from(word))
                            .map_err(|_err| TableError::UnboundNode { node: word })?;
                        CellWord::from((u64::from(origin) << 32_u32) | u64::from(node))
                    }
                    CellKind::Span | CellKind::Number | CellKind::Flag => word,
                };
                translated.push(mapped);
            }
            *slot = PackedColumn::Translated(translated);
        }
        self.store.pack(table, origin, columns)
    }
}

/// Per-source mapper translating scan-side file and symbol IDs into a worker's [`Handover`].
pub(crate) struct SourceNumbers<'a, S>
where
    S: Tables,
{
    /// Source file paths, dictionary, reserved reasons, and absent identity.
    source: CarrySource<'a>,
    /// Destination worker handover owning transfer-world paths and words.
    handover: &'a mut Handover<S>,
    /// Per-source memoized file ID translations.
    files: FxHashMap<FileId, CellWord>,
    /// Per-source memoized word ID translations (pre-seeded with reserved reasons).
    words: FxHashMap<TextId, CellWord>,
}

impl<'a, S> SourceNumbers<'a, S>
where
    S: Tables,
{
    /// Binds one source mapper for a single `CrossFileSink::carry` call, pre-seeding reserved
    /// reason translations for the source language by declaration position and refusing length
    /// mismatches instead of silently truncating.
    ///
    /// # Errors
    ///
    /// Returns [`TableError::UnboundWord`] when `source.reserved` and the destination handover's
    /// reserved vocabulary for `source.language` differ in length.
    pub(crate) fn new(
        source: CarrySource<'a>,
        handover: &'a mut Handover<S>,
    ) -> Result<Self, TableError> {
        let mut words = FxHashMap::default();
        let dst_reasons: &[TextId] = match source.language {
            FileLanguage::Claimed(lang) => handover
                .state()
                .reserved_reasons
                .get(&lang)
                .map_or(&[][..], Vec::as_slice),
            FileLanguage::Unclaimed => &[],
        };
        if source.reserved.len() != dst_reasons.len() {
            let offending = source
                .reserved
                .get(dst_reasons.len())
                .map_or(CellWord::from(u64::MAX), |&id| {
                    CellWord::from(u64::from(u32::from(id)))
                });
            return Err(TableError::UnboundWord { word: offending });
        }
        for (idx, &src_id) in source.reserved.iter().enumerate() {
            if let Some(&dst_id) = dst_reasons.get(idx) {
                let _prev = words.insert(src_id, CellWord::from(u64::from(u32::from(dst_id))));
            }
        }
        Ok(Self {
            source,
            handover,
            files: FxHashMap::default(),
            words,
        })
    }
}

impl<S> CarryNumbers for SourceNumbers<'_, S>
where
    S: Tables,
{
    fn file(&mut self, file: CellWord) -> Result<CellWord, TableError> {
        let raw =
            u32::try_from(u64::from(file)).map_err(|_err| TableError::UnboundFile { file })?;
        let src_id = FileId::from(raw);
        if let Some(&cached) = self.files.get(&src_id) {
            return Ok(cached);
        }
        let idx = usize::try_from(raw).map_err(|_err| TableError::UnboundFile { file })?;
        let Some(&path) = self.source.paths.get(idx) else {
            return Err(TableError::UnboundFile { file });
        };
        let dst = self.handover.intern_path(path)?;
        let mapped = CellWord::from(u64::from(u32::from(dst)));
        let _prev = self.files.insert(src_id, mapped);
        Ok(mapped)
    }

    fn word(&mut self, word: CellWord) -> Result<CellWord, TableError> {
        let raw =
            u32::try_from(u64::from(word)).map_err(|_err| TableError::UnboundWord { word })?;
        let src_id = TextId::from(raw);
        if self.source.absent == AbsentWord::Known(src_id) {
            return match self.handover.state().absent {
                AbsentWord::Known(dst_absent) => {
                    Ok(CellWord::from(u64::from(u32::from(dst_absent))))
                }
                AbsentWord::Missing => Err(TableError::MissingPublicNull),
            };
        }
        if let Some(&cached) = self.words.get(&src_id) {
            return Ok(cached);
        }
        if u64::from(raw) >= u64::from(self.source.symbols.count()) {
            return Err(TableError::UnboundWord { word });
        }
        let spelling = self.source.symbols.text(src_id);
        let dst_id = self.handover.state_mut().words.intern(spelling);
        let mapped = CellWord::from(u64::from(u32::from(dst_id)));
        let _prev = self.words.insert(src_id, mapped);
        Ok(mapped)
    }
}

/// Seeds the joined dictionary with the shared program prefix and reserved vocabulary slots.
pub(crate) fn seed_joined_words<S>(handed: &[Handover<S>]) -> Dictionary
where
    S: Tables,
{
    match handed.first().map(Handover::state) {
        Some(first) => {
            let mut words = ryo_symbols::intern::service::seeded(&first.prefix);
            let frozen_count = u64::from(first.prefix.count());
            for slot in frozen_count..first.prefix_count.0 {
                if let Ok(raw) = u32::try_from(slot) {
                    let bytes = first.words.text(TextId::from(raw));
                    let _id = words.reserve(bytes);
                }
            }
            words
        }
        None => ryo_symbols::intern::service::seeded(&FrozenDictionary::default()),
    }
}

/// Canonicalizes all suffix words and paths across every worker handover in deterministic sorted
/// order, producing worker-order-independent joined numbering and per-worker renumbering maps.
///
/// # Errors
///
/// Returns [`TableError::TooManyRows`] if the combined distinct path count exceeds `u32::MAX`.
pub(crate) fn canonicalize_handovers<S>(
    handed: &[Handover<S>],
    joined: &mut JoinedHandovers<S>,
) -> Result<CanonicalMaps, TableError>
where
    S: Tables,
{
    let mut distinct_words: Vec<&[u8]> = Vec::new();
    let mut distinct_paths: Vec<&str> = Vec::new();
    for handover in handed {
        let state = handover.state();
        for word_bytes in &state.finalized_suffix {
            distinct_words.push(<&[u8]>::from(word_bytes.as_slice()));
        }
        for path in &state.paths {
            distinct_paths.push(path.as_ref());
        }
    }
    distinct_words.sort_unstable();
    distinct_words.dedup();
    distinct_paths.sort_unstable();
    distinct_paths.dedup();

    for word_bytes in distinct_words {
        let _id = joined.words.intern(TextBytes::from(word_bytes));
    }
    for path in distinct_paths {
        let _id = joined.intern_path(SourcePath::from(path))?;
    }

    let mut file_maps = Vec::with_capacity(handed.len());
    let mut word_maps = Vec::with_capacity(handed.len());
    for handover in handed {
        let state = handover.state();
        let prefix = state.prefix_count.0;
        let prefix_usize = usize::try_from(prefix).unwrap_or(0_usize);
        let mut wmap = Vec::with_capacity(prefix_usize + state.finalized_suffix.len());
        for slot in 0_u64..prefix {
            let raw = u32::try_from(slot).map_err(|_err| TableError::TooManyRows)?;
            wmap.push(Half::from(raw));
        }
        for word_bytes in &state.finalized_suffix {
            let dst = joined
                .words
                .intern(TextBytes::from(<&[u8]>::from(word_bytes.as_slice())));
            wmap.push(Half::from(u32::from(dst)));
        }
        word_maps.push(wmap);

        let mut fmap = Vec::with_capacity(state.paths.len());
        for path in &state.paths {
            let dst = joined.intern_path(SourcePath::from(path.as_ref()))?;
            fmap.push(Half::from(u32::from(dst)));
        }
        file_maps.push(fmap);
    }
    Ok(CanonicalMaps {
        file_maps,
        word_maps,
    })
}
