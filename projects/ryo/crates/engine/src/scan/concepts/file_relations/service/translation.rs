//! Translate symbols in shared host columns and file-owned tables.
use super::super::types::{GroupTableCopy, WordTranslationCache};
use super::FileRelationsService;
use crate::host_tables::types::HostValue;
use crate::scan::constants::NULL_WORD;
use crate::scan::types::AbsentWord;
use instrumentation::Instruments;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{BodyMatch, TextBytes, TextCount, TextId};
use ryo_table::table::interface::TableServicePort;
use ryo_table::table::types::{CellWord, Half, ReservedWords, WordMap, WordRenumbering};
impl<D: InternServicePort, Tab: TableServicePort, I: Instruments> FileRelationsService<D, Tab, I> {
    /// Translates one `Symbol` cell word from `copy.src_dict` into `dst_dict`, remapping the absent sentinel.
    pub(super) fn translate_symbol_cell<T>(
        &self,
        copy: &GroupTableCopy<'_, T>,
        cell: CellWord,
        dst_dict: &mut Dictionary,
    ) -> CellWord {
        let raw = u64::from(cell);
        if raw == NULL_WORD {
            return cell;
        }
        let Ok(src_u32) = u32::try_from(raw) else {
            return CellWord::from(NULL_WORD);
        };
        let src_id = TextId::from(src_u32);
        if copy.src_absent == AbsentWord::Known(src_id) {
            return match copy.dst_absent {
                AbsentWord::Known(dst_id) => CellWord::from(u64::from(u32::from(dst_id))),
                AbsentWord::Missing => CellWord::from(NULL_WORD),
            };
        }
        let dst_id = self
            .dictionaries
            .intern(dst_dict, TextBytes::from(&copy.src_dict[src_id]));
        CellWord::from(u64::from(u32::from(dst_id)))
    }
}
impl<D: InternServicePort, Tab: TableServicePort, I: Instruments> FileRelationsService<D, Tab, I> {
    /// Synchronizes cached translations with `file_dict` and builds an immutable [`WordMap`]
    /// snapshot for one validated fill slot.
    pub(super) fn build_map(
        &self,
        cache: &mut WordTranslationCache,
        file_dict: &Dictionary,
        run_dict: &mut Dictionary,
        reserved: &ReservedWords,
    ) -> WordMap {
        let base = file_dict.as_ref();
        let base_len = u64::from(TextCount::from(base));
        let same_base = match &cache.base_snapshot {
            Some(prev) => BodyMatch::from((prev, base)) == BodyMatch::Shared,
            None => false,
        };
        if !same_base {
            cache.base_words.clear();
            cache
                .base_words
                .reserve(usize::try_from(base_len).unwrap_or(0_usize));
            for offset in 0_u64..base_len {
                let id = TextId::from(u32::try_from(offset).unwrap_or(u32::MAX));
                let run_id = self
                    .dictionaries
                    .intern(run_dict, TextBytes::from(&base[id]));
                cache.base_words.push(Half::from(u32::from(run_id)));
            }
            cache.base_snapshot = Some(base.clone());
            cache.own_words.clear();
        }
        let end = u64::from(TextCount::from(file_dict));
        let next_start = base_len.saturating_add(u64::try_from(cache.own_words.len()).unwrap_or(0));
        if end > next_start {
            for offset in next_start..end {
                let id = TextId::from(u32::try_from(offset).unwrap_or(u32::MAX));
                let run_id = self
                    .dictionaries
                    .intern(run_dict, TextBytes::from(&file_dict[id]));
                cache.own_words.push(Half::from(u32::from(run_id)));
            }
        }
        let mut map = self
            .table
            .word_map(WordRenumbering(&cache.base_words), reserved.clone());
        for (idx, &run_half) in cache.own_words.iter().enumerate() {
            let file_offset = base_len.saturating_add(u64::try_from(idx).unwrap_or(0_u64));
            self.table.own(
                &mut map,
                CellWord::from(file_offset),
                CellWord::from(u64::from(u32::from(run_half))),
            );
        }
        map
    }

    /// Preserve a supplier's column allocation while translating its text.
    pub(super) fn translate_host<'a>(
        &self,
        column: impl ExactSizeIterator<Item = HostValue<'a>>,
        words: &mut Dictionary,
        cells: &mut Vec<CellWord>,
    ) {
        cells.clear();
        cells.reserve(column.len());
        for value in column {
            cells.push(match value {
                HostValue::Word(word) => word,
                HostValue::Text(text) => {
                    CellWord::from(u64::from(u32::from(self.dictionaries.intern(words, text))))
                }
            });
        }
    }
}
