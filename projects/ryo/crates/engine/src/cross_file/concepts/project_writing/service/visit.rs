//! Population catalog metadata lookup, visit inventory resolution, and visit row indexing for project writing.
use super::super::types::{VisitFileMatch, VisitRowPlan};
use crate::cross_file::concepts::joined::schema::CheckedFileId;
use crate::cross_file::concepts::population::types::{
    PopulationCatalog, VisitContext, VisitDrainTarget,
};
use crate::cross_file::concepts::project_collect::types::{ProjectRowCollector, RawWord};
use crate::cross_file::constants::{
    EMPTY_RELATION_NAME, MSG_NOT_IN_INVENTORY_SUFFIX, MSG_UNREQUESTED_RELATION_PREFIX, NULL_WORD,
};
use crate::scan::errors::{FileRefusal, ProjectRefusal};
use crate::scan::types::PartialRead;
use ryo_language::author::types::{FilePath, ObservedEntries, SourcePath};
use ryo_language::connection::concepts::manifest::types::ProjectRequest;
use ryo_relations::catalog::types::{NameRef, Relation};
use ryo_relations::cells::types::FileId;
use ryo_table::table::types::{CellKind, CellWord, Count};

/// Returns column cell kinds for `relation` from `catalog`.
pub(super) fn catalog_kinds(
    catalog: &PopulationCatalog,
    relation: Relation,
) -> &'static [CellKind] {
    catalog.kinds.get(&relation).copied().unwrap_or(&[])
}

/// Returns the catalog name of `relation` from `catalog`.
pub(super) fn catalog_name(catalog: &PopulationCatalog, relation: Relation) -> NameRef<'static> {
    catalog
        .names
        .get(&relation)
        .copied()
        .unwrap_or_else(|| NameRef::from(EMPTY_RELATION_NAME))
}

/// Borrows a [`VisitContext`] as a zero-clone [`ProjectRequest`] paired with `observed`.
pub(super) fn visit_request<'a, P>(
    visit: &'a VisitContext<P>,
    observed: &'a ObservedEntries,
) -> ProjectRequest<'a> {
    ProjectRequest {
        root: &visit.root,
        repository: visit.repository,
        search_scope: &visit.search_scope,
        given_inventory: &visit.given_inventory,
        observed_entries: observed,
        manifests: &[],
        files: &visit.files,
        notes: &[],
        wanted: &visit.wanted,
    }
}

/// Resolves `path` against sorted project inventory paths to its checked project file id.
pub(super) fn resolve_inventory_file_id(
    files: &[FilePath],
    path: SourcePath<'_>,
) -> Result<FileId, FileRefusal> {
    let at_idx = files
        .binary_search_by(|listed| listed.as_ref().cmp(path.as_ref()))
        .map_err(|_pos| {
            FileRefusal::Project(ProjectRefusal::from(format!(
                "{}{MSG_NOT_IN_INVENTORY_SUFFIX}",
                path.as_ref()
            )))
        })?;
    Ok(CheckedFileId::try_from(Count::from(at_idx))
        .map_err(FileRefusal::Table)?
        .0)
}

/// Returns whether every `CellKind::File` column in `row_words` belongs to `target_file` (or null).
fn row_matches_visit_file(
    kinds: &[CellKind],
    row_words: &[RawWord],
    target_file: CellWord,
    no_file: CellWord,
) -> VisitFileMatch {
    let target_raw = u64::from(target_file);
    let no_file_raw = u64::from(no_file);
    for (&kind, &raw_word) in kinds.iter().zip(row_words.iter()) {
        if kind == CellKind::File
            && raw_word.0 != no_file_raw
            && raw_word.0 != NULL_WORD
            && raw_word.0 != target_raw
        {
            return VisitFileMatch::OtherFile;
        }
    }
    VisitFileMatch::Matches
}

/// Validates all rows in `collector` against `target.visit_rels` and collects filtered partials.
pub(super) fn validate_and_index_visit_rows(
    collector: &ProjectRowCollector,
    target: &VisitDrainTarget<'_>,
    partials_out: &mut Vec<PartialRead>,
) -> Result<VisitRowPlan, FileRefusal> {
    let target_file = CellWord::from(u64::from(u32::from(target.inventory_at)));
    let no_file = CellWord::from(u64::from(u32::from(FileId::NO_FILE)));
    let mut per_rel: Vec<Vec<Count>> = vec![Vec::new(); target.visit_rels.len()];
    let mut written_rows = 0_usize;
    let mut word_offset = 0_usize;

    for row in &collector.rows {
        let width = row.width.0;
        let row_end = word_offset.saturating_add(width);
        let row_words = collector.words.get(word_offset..row_end).unwrap_or(&[]);
        let Some(pos) = target
            .visit_rels
            .iter()
            .position(|&rel| rel == row.relation)
        else {
            let name: &str = catalog_name(target.catalog, row.relation).into();
            return Err(FileRefusal::Project(ProjectRefusal::from(format!(
                "{MSG_UNREQUESTED_RELATION_PREFIX}{name}"
            ))));
        };
        let kinds = catalog_kinds(target.catalog, row.relation);
        if row_matches_visit_file(kinds, row_words, target_file, no_file) == VisitFileMatch::Matches
        {
            if let Some(offsets) = per_rel.get_mut(pos) {
                offsets.push(Count::from(word_offset));
            }
            written_rows = written_rows.saturating_add(1_usize);
        }
        word_offset = row_end;
    }

    for partial in &collector.partials {
        match partial.file {
            None => partials_out.push(PartialRead {
                relation: partial.relation.into(),
                cause: partial.cause.clone(),
                lacking: partial.missing,
            }),
            Some(file_id) if file_id == target.inventory_at => {
                partials_out.push(PartialRead {
                    relation: partial.relation.into(),
                    cause: partial.cause.clone(),
                    lacking: partial.missing,
                });
            }
            Some(_) => {}
        }
    }
    Ok(VisitRowPlan {
        per_rel,
        rows: Count::from(written_rows),
    })
}
