//! Path validation, closed plan verification, and Decision 22 candidate span placement.

use super::types::LocateCache;
use crate::cross_file::constants::{
    MSG_DUPLICATE_ADMITTED_PATH, MSG_REVERSED_SPAN, MSG_UNDECLARED_PATH_PREFIX,
    MSG_UNVERIFIED_SCOPE_PREFIX, NULL_WORD,
};
use crate::cross_file::types::RequestFile;
use crate::scan::concepts::answers::types::AnswerPlace;
use crate::scan::concepts::completeness::types::IncompleteRead;
use crate::scan::errors::{FileRefusal, ProjectRefusal};
use crate::scan::types::FileBytes;
use instrumentation::{Instruments, Off};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::{FilePath, SourcePath, ToolMessage};
use ryo_operators::{
    FileBuffers, OperatorCatalog as _, OperatorCatalogService, OperatorName, PlanNodeId,
    PreparedProgram,
};
use ryo_programs::BoundEmit;
use ryo_relations::{
    Catalog as _, CatalogService, FileId, NO_SPAN, NameRef, RelationsItem as _,
    filesystem_file::FilesystemFile,
};
use ryo_table::{CellKind, Offset, RowNumber, Shape, StoredRead as _, Tables};
use ryo_tree::{Line, LineColumn, Locate};
use std::collections::BTreeSet;

/// Extracts the path of any [`RequestFile`] variant.
#[must_use = "Use the file path to match inventory entries and report diagnostics."]
pub(crate) fn request_file_path<'r>(file: &'r RequestFile<'r>) -> SourcePath<'r> {
    match file {
        RequestFile::Read { path, .. } | RequestFile::Absent { path, .. } => *path,
        RequestFile::Unread { refused, .. } => SourcePath::from(refused.path.as_ref()),
    }
}

/// Extracts the [`FileId`] of any [`RequestFile`] variant.
#[must_use = "Use the FileId to address frontiers and file bytes."]
pub(crate) const fn request_file_id(file: &RequestFile<'_>) -> FileId {
    match *file {
        RequestFile::Read { file, .. }
        | RequestFile::Unread { file, .. }
        | RequestFile::Absent { file, .. } => file,
    }
}

/// Returns the canonical catalog name of the file inventory relation without repeating a literal.
#[must_use = "Compare or wrap the inventory relation name."]
pub(crate) fn filesystem_file_name() -> NameRef<'static> {
    CatalogService.name(FilesystemFile::relation())
}

/// Formats the undeclared-path refusal using the path string itself.
fn undeclared_path_refusal(path: SourcePath<'_>) -> FileRefusal {
    let text = path.as_ref();
    FileRefusal::Project(ProjectRefusal::from(format!(
        "{MSG_UNDECLARED_PATH_PREFIX}{text}"
    )))
}

/// Validates admitted request paths in order against the sorted project inventory, rejecting
/// unknown paths (`undeclared path {p}`) and duplicates (`duplicate admitted path`).
///
/// # Errors
///
/// Returns [`FileRefusal::Project`] on an undeclared or duplicate admitted path.
pub(crate) fn resolve_admitted_paths(
    files: &[RequestFile<'_>],
    inventory: &[FilePath],
    inventory_numbers: &[FileId],
) -> Result<Vec<FileId>, FileRefusal> {
    let mut admitted = Vec::with_capacity(files.len());
    let mut seen = BTreeSet::new();
    for file in files {
        let path = request_file_path(file);
        let Ok(slot) = inventory.binary_search_by(|inv| inv.as_ref().cmp(path.as_ref())) else {
            return Err(undeclared_path_refusal(path));
        };
        let Some(&num) = inventory_numbers.get(slot) else {
            return Err(undeclared_path_refusal(path));
        };
        if !seen.insert(num) {
            return Err(FileRefusal::Project(ProjectRefusal::from(
                MSG_DUPLICATE_ADMITTED_PATH.to_owned(),
            )));
        }
        admitted.push(num);
    }
    Ok(admitted)
}

/// Validates every demanded non-carried operator step in `plan` for cross-file scope safety.
///
/// # Errors
///
/// Returns [`FileRefusal::Project`] with `project scope is unverified for {op}` when an operator
/// is unverified in cross-file scope or when `order`/`subtree-class` runs on an uncertain input.
pub(crate) fn validate_closed_plan(
    plan: &PreparedProgram,
    root: PlanNodeId,
    carried_nodes: &FxHashSet<PlanNodeId>,
    incomplete: &[IncompleteRead],
) -> Result<(), FileRefusal> {
    let mut demanded = Vec::new();
    let mut visited = FxHashSet::default();
    let mut stack = vec![(root, false)];
    while let Some((node, done)) = stack.pop() {
        if done {
            demanded.push(node);
            continue;
        }
        if !visited.insert(node) {
            continue;
        }
        stack.push((node, true));
        if carried_nodes.contains(&node) {
            continue;
        }
        for &src in ryo_operators::prepare::service::inputs(plan, node) {
            if !visited.contains(&src) {
                stack.push((src, false));
            }
        }
    }

    let mut uncertain: FxHashSet<PlanNodeId> = incomplete.iter().map(|item| item.input).collect();
    let ops = OperatorCatalogService::new(Off);
    for node in demanded {
        let node_inputs = ryo_operators::prepare::service::inputs(plan, node);
        if node_inputs.iter().any(|src| uncertain.contains(src)) {
            let _ins = uncertain.insert(node);
        }
        if carried_nodes.contains(&node) {
            continue;
        }
        let call = ryo_operators::prepare::service::call(plan, node);
        let name = ops.name(call);
        let is_uncertain = uncertain.contains(&node);
        let verified = match name {
            OperatorName::Order | OperatorName::SubtreeClass => !is_uncertain,
            OperatorName::Antijoin
            | OperatorName::AsOf
            | OperatorName::Axis
            | OperatorName::Base
            | OperatorName::Capture
            | OperatorName::Closure
            | OperatorName::Cycles
            | OperatorName::Difference
            | OperatorName::Extend
            | OperatorName::GroupCount
            | OperatorName::GroupDigest
            | OperatorName::GroupMax
            | OperatorName::GroupMin
            | OperatorName::Intersection
            | OperatorName::Join
            | OperatorName::Project
            | OperatorName::Rank
            | OperatorName::Replace
            | OperatorName::Rows
            | OperatorName::Select
            | OperatorName::SpanBetween
            | OperatorName::SpanBounds
            | OperatorName::Union
            | OperatorName::Words => true,
            OperatorName::FitsRendered
            | OperatorName::Follow
            | OperatorName::GroupOrdinal
            | OperatorName::OrderedDfs
            | OperatorName::OrderedMatch
            | OperatorName::Prefixes
            | OperatorName::RenderSyntax
            | OperatorName::SourceMatches
            | OperatorName::Worklist => false,
        };
        if !verified {
            let word: &str = ops.word(name).into();
            return Err(FileRefusal::Project(ProjectRefusal::from(format!(
                "{MSG_UNVERIFIED_SCOPE_PREFIX}{word}"
            ))));
        }
    }
    Ok(())
}

/// Validates and locates every candidate row of `table` according to Decision 22:
/// rejects reversed spans first (even on candidates discarded by deduplication), tries key spans
/// in order then subject span, skips spans ending beyond file bytes, and defaults to `(0, 0)`.
///
/// # Errors
///
/// Returns [`FileRefusal::Answer`] if any span cell has `end < start`.
pub(crate) fn locate_emit_candidates<S, L, I>(
    buffers: &mut FileBuffers<S>,
    table: &S::Table,
    shape: &Shape,
    emit: &BoundEmit,
    file_bytes: &FxHashMap<FileId, FileBytes<'_>>,
    locate_cache: &mut LocateCache<L>,
    instruments: &I,
) -> Result<Vec<AnswerPlace>, FileRefusal>
where
    S: Tables,
    L: Locate + Clone,
    I: Instruments,
{
    let columns = ryo_table::table::service::columns(shape);
    let absent_span =
        (u64::from(u32::from(NO_SPAN.start)) << 32_u32) | u64::from(u32::from(NO_SPAN.end));
    let reader = ryo_operators::run::service::read(buffers, table);
    let row_count = usize::from(reader.rows());
    let subj_idx = usize::try_from(u32::from(emit.subject)).unwrap_or(usize::MAX);
    let subj_kind = columns.get(subj_idx).map(|col| col.kind);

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
    if subj_kind == Some(CellKind::Span) && !span_cols.contains(&emit.subject) {
        span_cols.push(emit.subject);
    }

    let mut places = Vec::with_capacity(row_count);
    for row_idx in 0_usize..row_count {
        let rn = RowNumber::from(u32::try_from(row_idx).unwrap_or(u32::MAX));
        for &col in &span_cols {
            let raw = u64::from(reader.cell(rn, col));
            if raw == NULL_WORD || raw == absent_span {
                continue;
            }
            let start = raw >> 32_u32;
            let end = raw & u64::from(u32::MAX);
            if end < start {
                return Err(FileRefusal::Answer(ToolMessage::from(
                    MSG_REVERSED_SPAN.to_owned(),
                )));
            }
        }

        let subj_raw = u64::from(reader.cell(rn, emit.subject));
        let subj_file = if subj_raw == NULL_WORD {
            None
        } else {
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
        };

        let mut answer_loc = AnswerPlace {
            line: Line::from(0_u32),
            column: LineColumn::from(0_u32),
        };
        if let Some(file_id) = subj_file
            && let Some(&bytes) = file_bytes.get(&file_id)
        {
            let raw_bytes: &[u8] = bytes.into();
            for &col in &span_cols {
                let raw = u64::from(reader.cell(rn, col));
                if raw == NULL_WORD || raw == absent_span {
                    continue;
                }
                let start = u32::try_from(raw >> 32_u32).unwrap_or(u32::MAX);
                let end = usize::try_from(raw & u64::from(u32::MAX)).unwrap_or(usize::MAX);
                if end <= raw_bytes.len() {
                    answer_loc =
                        locate_cache.locate(file_id, bytes, Offset::from(start), instruments);
                    break;
                }
            }
        }
        places.push(answer_loc);
    }
    Ok(places)
}
