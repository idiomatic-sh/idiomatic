//! Packed word suffixes, worker handover transfer state sealing, and join vocabulary builders.
use super::super::types::DistinctVocabulary;
use crate::cross_file::concepts::joined::schema::CheckedFileId;
use crate::cross_file::types::{FinalizeState, Handover, PackedSuffix, SuffixEnd, WordSlot};
use rustc_hash::FxHashMap;
use ryo_language::author::types::{ByteSlice, Bytes, FilePath, SourcePath};
use ryo_relations::cells::types::FileId;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{TextBytes, TextCount, TextId};
use ryo_table::table::errors::TableError;
use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Release the transfer vocabulary of `handover` after freezing both suffixes.
pub(super) fn seal_handover<S>(handover: &mut Handover<S>, empty: Dictionary)
where
    S: Tables,
{
    let frozen_count = WordSlot(u64::from(TextCount::from(&handover.prefix)));
    let total_words = WordSlot(u64::from(TextCount::from(&handover.words)));
    handover.reserved_prefix =
        capture_suffix_range(&handover.words, frozen_count, handover.prefix_count);
    handover.finalized_suffix =
        capture_suffix_range(&handover.words, handover.prefix_count, total_words);
    // Drop per-worker transfer dictionary, reverse path map, and reserved reason map immediately
    // once finalized so idle worker handovers do not retain hash tables until coordinator join.
    handover.words = empty;
    handover.path_ids = FxHashMap::default();
    handover.reserved_reasons = FxHashMap::default();
    handover.paths.shrink_to_fit();
    handover.records.shrink_to_fit();
    handover.finalized = FinalizeState::Finalized;
}

/// Interns `path` in `handover`'s transfer world on first encounter and returns its ordinal.
pub(super) fn intern_handover_path<S>(
    handover: &mut Handover<S>,
    path: SourcePath<'_>,
) -> Result<FileId, TableError>
where
    S: Tables,
{
    let owned = FilePath::from(path.as_ref().to_owned());
    if let Some(&existing) = handover.path_ids.get(&owned) {
        return Ok(existing);
    }
    let id = CheckedFileId::try_from(Count::from(handover.paths.len()))?.0;
    handover.paths.push(owned.clone());
    let _prev = handover.path_ids.insert(owned, id);
    Ok(id)
}

/// Captures all word spellings in `start..end` from `words` into one contiguous suffix buffer.
pub(super) fn capture_suffix_range(
    words: &Dictionary,
    start: WordSlot,
    end: WordSlot,
) -> PackedSuffix {
    if end.0 <= start.0 {
        return PackedSuffix::default();
    }
    let count = usize::try_from(end.0 - start.0).unwrap_or(0_usize);
    let mut total_bytes = 0_usize;
    for slot in start.0..end.0 {
        if let Ok(raw) = u32::try_from(slot) {
            let bytes: &[u8] = &words[TextId::from(raw)];
            total_bytes = total_bytes.saturating_add(bytes.len());
        }
    }
    let mut raw_bytes = Vec::with_capacity(total_bytes);
    let mut ends = Vec::with_capacity(count);
    for slot in start.0..end.0 {
        if let Ok(raw) = u32::try_from(slot) {
            let bytes: &[u8] = &words[TextId::from(raw)];
            raw_bytes.extend_from_slice(bytes);
            ends.push(SuffixEnd(raw_bytes.len()));
        }
    }
    PackedSuffix {
        bytes: Bytes::from(raw_bytes),
        ends,
    }
}

/// Returns the number of packed word spellings in `suffix`.
pub(super) fn suffix_len(suffix: &PackedSuffix) -> Count {
    Count::from(suffix.ends.len())
}

/// Iterates over every packed word spelling in `suffix` as a borrowed `TextBytes` slice.
pub(super) fn suffix_iter(suffix: &PackedSuffix) -> impl Iterator<Item = TextBytes<'_>> {
    let bytes: &[u8] = ByteSlice::from(&suffix.bytes).into();
    let mut prev = 0_usize;
    suffix.ends.iter().map(move |&SuffixEnd(end)| {
        let start = prev;
        prev = end;
        TextBytes::from(bytes.get(start..end).unwrap_or(&[]))
    })
}

/// Collects and deterministically sorts distinct finalized suffix words and file paths across `handed`.
pub(super) fn collect_distinct_vocabulary<S>(handed: &[Handover<S>]) -> DistinctVocabulary<'_>
where
    S: Tables,
{
    let total_words: usize = handed
        .iter()
        .map(|handover| usize::from(suffix_len(&handover.finalized_suffix)))
        .sum();
    let total_paths: usize = handed.iter().map(|handover| handover.paths.len()).sum();
    let mut words: Vec<TextBytes<'_>> = Vec::with_capacity(total_words);
    let mut paths: Vec<SourcePath<'_>> = Vec::with_capacity(total_paths);
    for handover in handed {
        words.extend(suffix_iter(&handover.finalized_suffix));
        for path in &handover.paths {
            paths.push(SourcePath::from(path.as_ref()));
        }
    }
    words.sort_unstable_by(|left, right| <&[u8]>::from(*left).cmp(<&[u8]>::from(*right)));
    words.dedup();
    paths.sort_unstable();
    paths.dedup();
    DistinctVocabulary { words, paths }
}
