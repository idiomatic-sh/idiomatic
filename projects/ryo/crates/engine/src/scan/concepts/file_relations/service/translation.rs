//! Translate symbols in shared host columns and file-owned tables.

use super::super::types::{GroupTableCopy, LineCells, WordTranslationCache};
use super::super::types::{NamedEntry, NamedReadResult};
use super::FileRelationsService;
use crate::answers::types::AbsentWord;
use crate::host_tables::types::HostValue;
use crate::scan::constants::NULL_WORD;
use crate::scan::errors::{FileRefusal, PartialCause};
use crate::scan::types::FileBytes;
use crate::scan::types::PartialRead;
use instrumentation::Instruments;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::FileRows;
use ryo_relations::description::types::RelationName;
use ryo_relations::row_writer::types::Missing;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{BodyMatch, TextBytes, TextCount, TextId};
use ryo_table::table::interface::TableServicePort;
use ryo_table::table::types::TableOrdinal;
use ryo_table::table::types::{CellWord, Count, Half, ReservedWords, WordMap, WordRenumbering};
use ryo_tree::tree_read::types::Presence;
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
            for id in (0..=u32::MAX).take_while(|&id| u64::from(id) < base_len) {
                let id = TextId::from(id);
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
        if let Ok(first) = u32::try_from(next_start) {
            for id in (first..=u32::MAX).take_while(|&id| u64::from(id) < end) {
                let id = TextId::from(id);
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

    /// Encode one borrowed value directly into a host writer's column.
    pub(super) fn translate_host(&self, value: HostValue<'_>, words: &mut Dictionary) -> CellWord {
        match value {
            HostValue::Word(word) => word,
            HostValue::Text(text) => {
                CellWord::from(u64::from(u32::from(self.dictionaries.intern(words, text))))
            }
        }
    }
    /// Encode one line without retaining its text outside the dictionary.
    pub(super) fn line_cells(
        &self,
        bytes: FileBytes<'_>,

        line_num: Count,
        start: Count,
        end: Count,
        run_words: &mut Dictionary,
    ) -> LineCells {
        let start_idx = usize::from(start);
        let end_idx = usize::from(end);
        let raw: &[u8] = bytes.into();
        let line_slice = raw.get(start_idx..end_idx).unwrap_or(&[]);
        let sym = if core::str::from_utf8(line_slice).is_ok() {
            self.dictionaries
                .intern(run_words, TextBytes::from(line_slice))
        } else {
            let normalized = String::from_utf8_lossy(line_slice);
            self.dictionaries
                .intern(run_words, TextBytes::from(normalized.as_bytes()))
        };
        let span_start = TableOrdinal::from_index(start_idx).0;
        let span_end = TableOrdinal::from_index(end_idx).0;
        let span_word = (u64::from(span_start) << 32_u32) | u64::from(span_end);
        let line_word = u64::try_from(usize::from(line_num)).unwrap_or(u64::MAX);
        LineCells {
            number: CellWord::from(line_word),
            span: CellWord::from(span_word),
            symbol: CellWord::from(u64::from(u32::from(sym))),
        }
    }
}

impl<T> NamedReadResult<T> {
    /// Record provider diagnostics and indicate whether the slot can be committed.
    pub(super) fn record(
        &mut self,
        rel_name: &RelationName,
        answer: Result<FileRows, WalkError>,
    ) -> Presence {
        let rows_status = match answer {
            Ok(status) => status,
            Err(err) => {
                self.errors.push(NamedEntry {
                    relation: rel_name.clone(),
                    value: FileRefusal::Relation {
                        relation: rel_name.clone(),
                        cause: PartialCause::from(err.to_string()),
                    },
                });
                return Presence::Absent;
            }
        };
        if let FileRows::Partial(message) = rows_status {
            self.partials.push(NamedEntry {
                relation: rel_name.clone(),
                value: PartialRead {
                    relation: rel_name.clone().into(),
                    cause: PartialCause::from(message.as_ref().to_owned()),
                    lacking: Missing::Any,
                },
            });
        }
        Presence::Present
    }
}
