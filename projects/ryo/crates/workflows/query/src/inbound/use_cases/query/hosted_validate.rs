//! Complete hosted-relation schema identity, cell-type, nullability, file-uniqueness, and span-bounds validation.

use super::multi_file::{BUILTIN_FILES_RELATION, CorpusFileMeta, MultiFileError};
use super::sealed::{ColumnNullability, ExpectedHostedColumn, ExpectedHostedSchema};
use super::types::SourceFile;
use ryo_language::Flag;
use ryo_operators::compare::schema::{CompareCell, CompareRow, ExtractProgram, RelationTable};
use ryo_plan::compare_plan::types::CompareCellType;
use std::collections::{BTreeMap, BTreeSet};

/// Count logical lines using the canonical Stage-1 `FileLines` line-start definition.
pub(super) fn count_lines(bytes: &[u8]) -> u64 {
    ryo_operators::direct_match::concepts::evaluator::service::extent::count_logical_lines(bytes)
}

/// Build the built-in `files` relation (`path`, `lines`, `bytes`) from accepted files plus any
/// caller-supplied additional corpus file metadata (e.g. non-target-language files in a multi-language repo).
pub(super) fn build_accepted_files_table(
    files: &[SourceFile],
    additional_files: &[CorpusFileMeta],
    rejected_indices: &BTreeSet<usize>,
) -> Result<RelationTable, MultiFileError> {
    let mut rows = Vec::with_capacity(
        files
            .len()
            .saturating_sub(rejected_indices.len())
            .saturating_add(additional_files.len()),
    );
    for (idx, file) in files.iter().enumerate() {
        if rejected_indices.contains(&idx) {
            continue;
        }
        let bytes = &file.source.0;
        let line_count = count_lines(bytes);
        let Ok(lines_i64) = i64::try_from(line_count) else {
            return Err(MultiFileError::Query(super::errors::QueryError::Cache(
                super::errors::CacheError::EncodingOverflow,
            )));
        };
        let Ok(bytes_i64) = i64::try_from(bytes.len()) else {
            return Err(MultiFileError::Query(super::errors::QueryError::Cache(
                super::errors::CacheError::EncodingOverflow,
            )));
        };
        rows.push(CompareRow {
            cells: Box::new([
                CompareCell::File(Box::from(file.path.0.as_str())),
                CompareCell::Number(lines_i64),
                CompareCell::Number(bytes_i64),
            ]),
        });
    }
    for extra in additional_files {
        let Ok(lines_i64) = i64::try_from(extra.lines) else {
            return Err(MultiFileError::Query(super::errors::QueryError::Cache(
                super::errors::CacheError::EncodingOverflow,
            )));
        };
        let Ok(bytes_i64) = i64::try_from(extra.bytes) else {
            return Err(MultiFileError::Query(super::errors::QueryError::Cache(
                super::errors::CacheError::EncodingOverflow,
            )));
        };
        rows.push(CompareRow {
            cells: Box::new([
                CompareCell::File(Box::from(extra.path.0.as_str())),
                CompareCell::Number(lines_i64),
                CompareCell::Number(bytes_i64),
            ]),
        });
    }
    Ok(RelationTable {
        name: Box::from(BUILTIN_FILES_RELATION),
        columns: Box::new([Box::from("path"), Box::from("lines"), Box::from("bytes")]),
        rows,
    })
}

/// Check whether a hosted row references any syntax-rejected file via `File` or `Span` cells.
fn row_references_rejected(row: &CompareRow, rejected_paths: &BTreeSet<&str>) -> Flag {
    for cell in &row.cells {
        match cell {
            CompareCell::File(path) if rejected_paths.contains(path.as_ref()) => {
                return Flag::Raised;
            }
            CompareCell::Span { file, .. } if rejected_paths.contains(file.as_ref()) => {
                return Flag::Raised;
            }
            CompareCell::Absent
            | CompareCell::Text(_)
            | CompareCell::Number(_)
            | CompareCell::File(_)
            | CompareCell::Span { .. } => {}
        }
    }
    Flag::Lowered
}

/// Filters hosted relation tables in place to drop rows referencing rejected files.
struct RejectedRowFilter<'a>(&'a BTreeSet<&'a str>);

impl RejectedRowFilter<'_> {
    /// Drop rows in `table` that reference any rejected file path.
    fn retain_accepted(&self, table: &mut RelationTable) {
        table
            .rows
            .retain(|row| row_references_rejected(row, self.0) == Flag::Lowered);
    }
}

/// Exclude hosted rows belonging to syntax-rejected files under `RejectedFilePolicy::ExcludeFromComparison`.
pub(super) fn filter_hosted_for_rejected(
    mut hosted_tables: Vec<RelationTable>,
    rejected_paths: &BTreeSet<&str>,
) -> Vec<RelationTable> {
    if rejected_paths.is_empty() {
        return hosted_tables;
    }
    let filter = RejectedRowFilter(rejected_paths);
    for table in &mut hosted_tables {
        filter.retain_accepted(table);
    }
    hosted_tables
}

/// Validate one cell against an expected column's exact logical type, nullability, and span bounds.
fn validate_typed_cell(
    cell: &CompareCell,
    expected: &ExpectedHostedColumn,
    file_lengths: &BTreeMap<&str, usize>,
) -> Result<(), MultiFileError> {
    match cell {
        CompareCell::Absent => {
            if expected.nullability != ColumnNullability::Nullable {
                return Err(MultiFileError::HostedSchemaMismatch);
            }
            Ok(())
        }
        CompareCell::Text(_) => {
            if expected.cell_type != CompareCellType::Text {
                return Err(MultiFileError::HostedSchemaMismatch);
            }
            Ok(())
        }
        CompareCell::Number(_) => {
            if expected.cell_type != CompareCellType::Number {
                return Err(MultiFileError::HostedSchemaMismatch);
            }
            Ok(())
        }
        CompareCell::File(path) => {
            if expected.cell_type != CompareCellType::File || path.trim().is_empty() {
                return Err(MultiFileError::HostedSchemaMismatch);
            }
            Ok(())
        }
        CompareCell::Span { file, start, end } => {
            if expected.cell_type != CompareCellType::Span
                || file.trim().is_empty()
                || start.0 > end.0
            {
                return Err(MultiFileError::HostedSchemaMismatch);
            }
            let Some(&source_len) = file_lengths.get(file.as_ref()) else {
                return Err(MultiFileError::HostedSchemaMismatch);
            };
            let Ok(end_usize) = usize::try_from(end.0) else {
                return Err(MultiFileError::HostedSchemaMismatch);
            };
            if end_usize > source_len {
                return Err(MultiFileError::HostedSchemaMismatch);
            }
            Ok(())
        }
    }
}

/// Stateful validator checking caller-hosted relation schemas, column uniqueness, and typed cells.
struct HostedRelationsValidator<'a> {
    /// Expected hosted relation schemas indexed by relation name.
    expected_by_name: BTreeMap<&'a str, &'a ExpectedHostedSchema>,
    /// Source byte length per unique file path for span-bounds validation.
    file_lengths: BTreeMap<&'a str, usize>,
    /// Column names seen within the current hosted table.
    col_names: BTreeSet<&'a str>,
}

impl<'a> HostedRelationsValidator<'a> {
    /// Validate one hosted row's width and every cell against `expected_columns`.
    fn validate_row(
        &self,
        row: &CompareRow,
        expected_columns: &[ExpectedHostedColumn],
    ) -> Result<(), MultiFileError> {
        if row.cells.len() != expected_columns.len() {
            return Err(MultiFileError::InvalidHostedRelation);
        }
        for (cell, expected_col) in row.cells.iter().zip(expected_columns.iter()) {
            validate_typed_cell(cell, expected_col, &self.file_lengths)?;
        }
        Ok(())
    }

    /// Validate one hosted relation table's columns and rows against `self.expected_by_name`.
    fn validate_table(&mut self, table: &'a RelationTable) -> Result<(), MultiFileError> {
        self.col_names = BTreeSet::new();
        for col in &table.columns {
            if col.trim().is_empty() || !self.col_names.insert(col.as_ref()) {
                return Err(MultiFileError::InvalidHostedRelation);
            }
        }
        let Some(expected) = self.expected_by_name.get(table.name.as_ref()) else {
            for row in &table.rows {
                if row.cells.len() != table.columns.len() {
                    return Err(MultiFileError::InvalidHostedRelation);
                }
            }
            return Err(MultiFileError::HostedSchemaMismatch);
        };
        if table.columns.len() != expected.columns.len() {
            for row in &table.rows {
                if row.cells.len() != table.columns.len() {
                    return Err(MultiFileError::InvalidHostedRelation);
                }
            }
            return Err(MultiFileError::HostedSchemaMismatch);
        }
        for (actual_col, expected_col) in table.columns.iter().zip(expected.columns.iter()) {
            if actual_col.as_ref() != expected_col.name.as_ref() {
                return Err(MultiFileError::HostedSchemaMismatch);
            }
        }
        for row in &table.rows {
            self.validate_row(row, &expected.columns)?;
        }
        Ok(())
    }
}

/// Validate unique file identities, extracted/hosted relation names, column names/order, cell types,
/// nullability, and span bounds against declared `ExpectedHostedSchema`s.
pub(super) fn validate_relations(
    extract: &ExtractProgram,
    expected_hosted_schemas: &[ExpectedHostedSchema],
    hosted_tables: &[RelationTable],
    files: &[SourceFile],
    additional_files: &[CorpusFileMeta],
) -> Result<(), MultiFileError> {
    let mut file_lengths: BTreeMap<&str, usize> = BTreeMap::new();
    for file in files {
        if file_lengths
            .insert(file.path.0.as_str(), file.source.0.len())
            .is_some()
        {
            return Err(MultiFileError::DuplicateFilePath);
        }
    }
    for extra in additional_files {
        if file_lengths
            .insert(extra.path.0.as_str(), extra.bytes)
            .is_some()
        {
            return Err(MultiFileError::DuplicateFilePath);
        }
    }

    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for header in extract.relations() {
        let name = header.name.as_ref();
        if name == BUILTIN_FILES_RELATION {
            return Err(MultiFileError::ReservedRelationName);
        }
        if !seen.insert(name) {
            return Err(MultiFileError::DuplicateRelationName);
        }
    }

    let mut expected_by_name: BTreeMap<&str, &ExpectedHostedSchema> = BTreeMap::new();
    for schema in expected_hosted_schemas {
        let name = schema.name.as_ref();
        if name.trim().is_empty() {
            return Err(MultiFileError::InvalidHostedRelation);
        }
        if name == BUILTIN_FILES_RELATION {
            return Err(MultiFileError::ReservedRelationName);
        }
        if expected_by_name.insert(name, schema).is_some() {
            return Err(MultiFileError::DuplicateRelationName);
        }
    }

    let mut validator = HostedRelationsValidator {
        expected_by_name,
        file_lengths,
        col_names: BTreeSet::new(),
    };
    for table in hosted_tables {
        let name = table.name.as_ref();
        if name.trim().is_empty() {
            return Err(MultiFileError::InvalidHostedRelation);
        }
        if name == BUILTIN_FILES_RELATION {
            return Err(MultiFileError::ReservedRelationName);
        }
        if !seen.insert(name) {
            return Err(MultiFileError::DuplicateRelationName);
        }
        validator.validate_table(table)?;
    }
    Ok(())
}
