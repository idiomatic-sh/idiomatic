//! Per-file line/column locators and bounded on-disk source byte cache.
use super::super::types::{CachedDiskSource, LocateCache, PerFileLocators, ReadinessVerdict};
use crate::answers::types::AnswerPlace;
use crate::cross_file::constants::{
    MSG_ABSENT_FILE, MSG_REVERSED_SPAN, MSG_UNDECLARED_PATH_PREFIX, MSG_WITHHELD_SKIPPED, NULL_WORD,
};
use crate::cross_file::types::{CrossFilePartial, CrossFilePoint, PartialPlace, RequestFile};
use crate::scan::errors::{FileRefusal, PartialCause, ProjectRefusal};
use crate::scan::types::{FileBytes, PartialRead};
use instrumentation::Instruments;
use ryo_language::author::types::{ByteSlice, Bytes, FilePath, SourcePath, ToolMessage};
use ryo_programs::bind::types::BoundEmit;
use ryo_relations::cells::types::FileId;
use ryo_relations::{description::types::RelationName, row_writer::types::Missing};
use ryo_table::table::{
    schema::ColumnNumber,
    types::{CellKind, CellWord, Count, Offset, ShapeColumn},
};
use ryo_tree::locate::{
    interface::LocateServicePort as Locate,
    types::{Line, LineColumn, Place, PlaceBytes},
};

impl<L, I> PerFileLocators<L, I>
where
    L: Locate + Clone,
    I: Instruments,
{
    /// Locates byte `offset` in `file` using `bytes`, cloning `template` and calling `next_file`
    /// once on first visit.
    pub(super) fn locate(
        &mut self,
        file: FileId,
        bytes: FileBytes<'_>,
        offset: Offset,
    ) -> AnswerPlace {
        let locator = self.per_file.entry(file).or_insert_with(|| {
            let start = self
                .instruments
                .enter(CrossFilePoint::LocateNextFile.into());
            let mut cloned = self.template.clone();
            cloned.next_file();
            self.instruments.leave(start, &[]);
            cloned
        });
        let raw: &[u8] = bytes.into();
        match locator.place_of(PlaceBytes::from(raw), offset) {
            Place::At { line, column } => AnswerPlace { line, column },
            Place::Missing => AnswerPlace {
                line: Line::from(0_u32),
                column: LineColumn::from(0_u32),
            },
        }
    }
}

/// Evicts oldest resident `CachedDiskSource::Bytes` entries until adding `incoming_len`
/// fits within `on_disk_byte_budget` (or no prior entries remain), then records `loaded`.
pub(super) fn cache_disk_bytes<L, I>(
    cache: &mut LocateCache<L, I>,
    file_id: FileId,
    loaded: Bytes,
) {
    let incoming_len = <&[u8]>::from(ByteSlice::from(&loaded)).len();
    let budget = usize::from(cache.on_disk_byte_budget);
    let mut total = usize::from(cache.on_disk_bytes_total);
    while total.saturating_add(incoming_len) > budget {
        let Some(evict_id) = cache.on_disk_order.pop_front() else {
            break;
        };
        if let Some(CachedDiskSource::Bytes(old)) = cache.on_disk_bytes.remove(&evict_id) {
            total = total.saturating_sub(<&[u8]>::from(ByteSlice::from(&old)).len());
        }
    }
    let _prev = cache
        .on_disk_bytes
        .insert(file_id, CachedDiskSource::Bytes(loaded));
    cache.on_disk_order.push_back(file_id);
    cache.on_disk_bytes_total = Count::from(total.saturating_add(incoming_len));
}

/// Collects span columns used in `emit` in deterministic validation order.
pub(super) fn collect_span_columns(columns: &[ShapeColumn], emit: &BoundEmit) -> Vec<ColumnNumber> {
    let mut span_cols = Vec::with_capacity(emit.key.len() + 1_usize);
    for &key_col in &emit.key {
        let idx = usize::try_from(u32::from(key_col)).unwrap_or(usize::MAX);
        if columns
            .get(idx)
            .is_some_and(|col| col.kind == CellKind::Span)
        {
            span_cols.push(key_col);
        }
    }
    let subj_idx = usize::try_from(u32::from(emit.subject)).unwrap_or(usize::MAX);
    if columns.get(subj_idx).map(|col| col.kind) == Some(CellKind::Span)
        && !span_cols.contains(&emit.subject)
    {
        span_cols.push(emit.subject);
    }
    span_cols
}

/// Validates that a span cell does not have `end < start`.
pub(super) fn validate_span_cell(cell: CellWord, absent_span: CellWord) -> Result<(), FileRefusal> {
    let raw = u64::from(cell);
    if raw == NULL_WORD || raw == u64::from(absent_span) {
        return Ok(());
    }
    let start = raw >> 32_u32;
    let end = raw & u64::from(u32::MAX);
    if end < start {
        return Err(FileRefusal::Answer(ToolMessage::from(
            MSG_REVERSED_SPAN.to_owned(),
        )));
    }
    Ok(())
}

/// Extracts the subject [`FileId`] from a `File` or `Node` cell word, or `None` when null/other.
pub(super) fn subject_file_of(subj_kind: Option<CellKind>, subj_word: CellWord) -> Option<FileId> {
    let subj_raw = u64::from(subj_word);
    if subj_raw == NULL_WORD {
        return None;
    }
    match subj_kind {
        Some(CellKind::File) => match u32::try_from(subj_raw) {
            Ok(raw_id) => Some(FileId::from(raw_id)),
            Err(_) => None,
        },
        Some(CellKind::Node) => match u32::try_from(subj_raw >> 32_u32) {
            Ok(raw_id) => Some(FileId::from(raw_id)),
            Err(_) => None,
        },
        _ => None,
    }
}

/// Formats the undeclared-path refusal using the path string itself.
pub(super) fn undeclared_path_refusal(path: SourcePath<'_>) -> FileRefusal {
    let text = path.as_ref();
    FileRefusal::Project(ProjectRefusal::from(format!(
        "{MSG_UNDECLARED_PATH_PREFIX}{text}"
    )))
}

/// Builds one file-scoped partial entry for `fs_relation` with `cause`.
pub(super) fn named_file_partial(
    path: FilePath,
    fs_relation: &RelationName,
    cause: &PartialCause,
) -> CrossFilePartial {
    CrossFilePartial {
        at: PartialPlace::File(path),
        read: PartialRead {
            relation: fs_relation.clone().into(),
            cause: cause.clone(),
            lacking: Missing::Any,
        },
    }
}

/// Builds a withheld verdict reporting each missing inventory path for empty split requests.
pub(super) fn build_withheld_inventory_verdict(
    fs_relation: &RelationName,
    inventory: &[FilePath],
    mut partial: Vec<CrossFilePartial>,
) -> ReadinessVerdict {
    let cause = PartialCause::from(MSG_WITHHELD_SKIPPED.to_owned());
    let mut withheld_partials = Vec::with_capacity(inventory.len() + partial.len());
    for inv_path in inventory {
        withheld_partials.push(named_file_partial(inv_path.clone(), fs_relation, &cause));
    }
    withheld_partials.append(&mut partial);
    ReadinessVerdict::Withheld {
        partial: withheld_partials,
        skipped: Vec::new(),
    }
}

/// Appends absent-file partial diagnostics once per absent request file for uncut rules reading `filesystem.file`.
pub(super) fn append_absent_uncut_partials(
    fs_relation: &RelationName,
    files: &[RequestFile<'_>],
    partial: &mut Vec<CrossFilePartial>,
) {
    let cause = PartialCause::from(MSG_ABSENT_FILE.to_owned());
    for req_file in files {
        if let RequestFile::Absent { path, .. } = req_file {
            let already_reported = partial.iter().any(|entry| match &entry.at {
                PartialPlace::File(existing) => existing.as_ref() == path.as_ref(),
                PartialPlace::Repository => false,
            });
            if !already_reported {
                partial.push(named_file_partial(
                    FilePath::from(path.as_ref().to_owned()),
                    fs_relation,
                    &cause,
                ));
            }
        }
    }
}
