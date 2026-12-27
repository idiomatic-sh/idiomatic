//! Complete hosted-relation schema identity, cell-type, nullability, file-uniqueness, and span-bounds validation.

use super::multi_file::{BUILTIN_FILES_RELATION, MultiFileError};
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

/// Build the built-in `files` relation (`path`, `lines`, `bytes`) from accepted files only.
pub(super) fn build_accepted_files_table(
    files: &[SourceFile],
    rejected_indices: &BTreeSet<usize>,
) -> RelationTable {
    let mut rows = Vec::with_capacity(files.len().saturating_sub(rejected_indices.len()));
    for (idx, file) in files.iter().enumerate() {
        if rejected_indices.contains(&idx) {
            continue;
        }
        let bytes = &file.source.0;
        let line_count = count_lines(bytes);
        rows.push(CompareRow {
            cells: Box::new([
                CompareCell::File(Box::from(file.path.0.as_str())),
                CompareCell::Number(i64::try_from(line_count).unwrap_or(i64::MAX)),
                CompareCell::Number(i64::try_from(bytes.len()).unwrap_or(i64::MAX)),
            ]),
        });
    }
    RelationTable {
        name: Box::from(BUILTIN_FILES_RELATION),
        columns: Box::new([Box::from("path"), Box::from("lines"), Box::from("bytes")]),
        rows,
    }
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

/// Retain only rows of `table` that do not reference any syntax-rejected file path.
fn retain_accepted_rows(table: &mut RelationTable, rejected_paths: &BTreeSet<&str>) {
    table
        .rows
        .retain(|row| row_references_rejected(row, rejected_paths) == Flag::Lowered);
}

/// Exclude hosted rows belonging to syntax-rejected files under `RejectedFilePolicy::ExcludeFromComparison`.
pub(super) fn filter_hosted_for_rejected(
    mut hosted_tables: Vec<RelationTable>,
    rejected_paths: &BTreeSet<&str>,
) -> Vec<RelationTable> {
    if rejected_paths.is_empty() {
        return hosted_tables;
    }
    for table in &mut hosted_tables {
        retain_accepted_rows(table, rejected_paths);
    }
    hosted_tables
}

/// Validate that a `Span` cell references a known file in `request.files` with valid byte bounds.
fn validate_span_bounds(
    file: &str,
    start: u32,
    end: u32,
    file_lengths: &BTreeMap<&str, usize>,
) -> Result<(), MultiFileError> {
    if file.trim().is_empty() || start > end {
        return Err(MultiFileError::HostedSchemaMismatch);
    }
    let Some(&source_len) = file_lengths.get(file) else {
        return Err(MultiFileError::HostedSchemaMismatch);
    };
    let Ok(end_usize) = usize::try_from(end) else {
        return Err(MultiFileError::HostedSchemaMismatch);
    };
    if end_usize > source_len {
        return Err(MultiFileError::HostedSchemaMismatch);
    }
    Ok(())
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
            if expected.cell_type != CompareCellType::Span {
                return Err(MultiFileError::HostedSchemaMismatch);
            }
            validate_span_bounds(file.as_ref(), start.0, end.0, file_lengths)
        }
    }
}

/// Validate one hosted row's width and every cell against `expected_columns`.
fn validate_hosted_row(
    row: &CompareRow,
    expected_columns: &[ExpectedHostedColumn],
    file_lengths: &BTreeMap<&str, usize>,
) -> Result<(), MultiFileError> {
    if row.cells.len() != expected_columns.len() {
        return Err(MultiFileError::InvalidHostedRelation);
    }
    for (cell, expected_col) in row.cells.iter().zip(expected_columns.iter()) {
        validate_typed_cell(cell, expected_col, file_lengths)?;
    }
    Ok(())
}

/// Validate one hosted relation table's columns and rows against `expected_by_name`.
fn validate_hosted_table<'a>(
    table: &'a RelationTable,
    expected_by_name: &BTreeMap<&str, &ExpectedHostedSchema>,
    file_lengths: &BTreeMap<&str, usize>,
    col_names: &mut BTreeSet<&'a str>,
) -> Result<(), MultiFileError> {
    col_names.clear();
    for col in &table.columns {
        if col.trim().is_empty() || !col_names.insert(col.as_ref()) {
            return Err(MultiFileError::InvalidHostedRelation);
        }
    }
    let Some(expected) = expected_by_name.get(table.name.as_ref()) else {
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
        validate_hosted_row(row, &expected.columns, file_lengths)?;
    }
    Ok(())
}

/// Validate unique file identities, extracted/hosted relation names, column names/order, cell types,
/// nullability, and span bounds against declared `ExpectedHostedSchema`s.
pub(super) fn validate_relations(
    extract: &ExtractProgram,
    expected_hosted_schemas: &[ExpectedHostedSchema],
    hosted_tables: &[RelationTable],
    files: &[SourceFile],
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

    let mut col_names: BTreeSet<&str> = BTreeSet::new();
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
        validate_hosted_table(table, &expected_by_name, &file_lengths, &mut col_names)?;
    }
    Ok(())
}
