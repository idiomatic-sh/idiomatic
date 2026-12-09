//! Shape builders, engine relation classification, column extent checks, and line counting.

use super::types::{EngineRelationKind, ExtentBounds, WordTranslationCache};
use crate::scan::constants::{FILE_COLUMN_NAME, NULL_WORD};
use crate::scan::errors::{FileRefusal, ProviderFault};
use crate::scan::types::FileBytes;
use ryo_language::FileRelation;
use ryo_operators::FileBuffers;
use ryo_relations::{
    Catalog, DIAGNOSTIC_BASE, Description, LanguageName, NO_SPAN, NameRef, Provenance, Relation,
    RelationName,
};
use ryo_symbols::Dictionary;
use ryo_table::{
    CellKind, ColumnName, ColumnNumber, ColumnRead as _, Count, ReservedWords, RowNumber, Shape,
    ShapeColumn, StoredRead as _, TableColumns, Tables,
};

/// Classifies an engine filesystem relation using injected `Catalog` and `Description` metadata
/// without naming any catalog enum variants.
#[must_use = "Inspect the EngineRelationKind to decide whether the engine synthesizes this relation."]
pub(crate) fn classify_engine_relation<Cat, Desc>(
    catalog: &Cat,
    description: &Desc,
    relation: Relation,
) -> Option<EngineRelationKind>
where
    Cat: Catalog,
    Desc: Description,
{
    if description.provenance_of(relation) != Provenance::Engine {
        return None;
    }
    match catalog.kinds(relation) {
        [CellKind::File] => Some(EngineRelationKind::File),
        [CellKind::File, CellKind::Flag] => Some(EngineRelationKind::Executable),
        [CellKind::File, CellKind::Number] => Some(EngineRelationKind::LineCount),
        [CellKind::File, CellKind::Symbol, CellKind::Span] => Some(EngineRelationKind::ReadFailure),
        _ => None,
    }
}

/// Builds the table [`Shape`] of a catalog relation from `catalog`.
#[must_use = "Pass the catalog Shape to FileBuffers::prepare before filling."]
pub(crate) fn catalog_shape<Cat>(catalog: &Cat, relation: Relation) -> Shape
where
    Cat: Catalog,
{
    let columns = catalog
        .columns(relation)
        .iter()
        .map(|&col| ShapeColumn {
            name: ColumnName::from(<&str>::from(catalog.column_name(col)).to_owned()),
            kind: catalog.kind(col),
        })
        .collect::<Vec<_>>();
    Shape::from(columns)
}

/// Builds the table [`Shape`] of a language-declared [`FileRelation`].
#[must_use = "Pass the named relation Shape to FileBuffers::prepare before filling."]
pub(crate) fn named_shape(schema: &FileRelation) -> Shape {
    let columns = schema
        .columns
        .iter()
        .map(|col| ShapeColumn {
            name: ColumnName::from(<&str>::from(col.name).to_owned()),
            kind: col.kind,
        })
        .collect::<Vec<_>>();
    Shape::from(columns)
}

/// Validates every cell of one column against `bounds`.
#[must_use = "Return a Provider refusal whenever a ProviderFault is detected."]
pub(crate) fn check_column_extent<R>(
    kind: CellKind,
    col_name: NameRef<'_>,
    reader: &R,
    column: ColumnNumber,
    bounds: ExtentBounds,
) -> Option<ProviderFault>
where
    R: TableColumns,
{
    let row_count = usize::from(reader.rows());
    let home = u64::from(u32::from(bounds.home));
    let elem_limit = u64::try_from(usize::from(bounds.elements)).unwrap_or(u64::MAX);
    let byte_limit = u64::try_from(usize::from(bounds.bytes)).unwrap_or(u64::MAX);
    let diag_base = u64::from(u32::from(DIAGNOSTIC_BASE));
    let absent_span =
        (u64::from(u32::from(NO_SPAN.start)) << 32_u32) | u64::from(u32::from(NO_SPAN.end));
    let col_str: &str = col_name.into();
    let cursor = reader.column(column);
    match kind {
        CellKind::Node => {
            for row_idx in 0_usize..row_count {
                let raw = u64::from(
                    cursor.at(RowNumber::from(u32::try_from(row_idx).unwrap_or(u32::MAX))),
                );
                if raw == NULL_WORD {
                    continue;
                }
                if (raw >> 32_u32) != home {
                    return Some(ProviderFault::NodeOfAnotherFile);
                }
                let local = raw & u64::from(u32::MAX);
                if local < diag_base && local >= elem_limit {
                    return Some(ProviderFault::NodeOutsideTable);
                }
            }
            None
        }
        CellKind::Span => {
            for row_idx in 0_usize..row_count {
                let raw = u64::from(
                    cursor.at(RowNumber::from(u32::try_from(row_idx).unwrap_or(u32::MAX))),
                );
                if raw == NULL_WORD || raw == absent_span {
                    continue;
                }
                let start = raw >> 32_u32;
                let end = raw & u64::from(u32::MAX);
                if end < start || end > byte_limit {
                    return Some(ProviderFault::SpanOutsideFile);
                }
            }
            None
        }
        CellKind::File if col_str == FILE_COLUMN_NAME => {
            for row_idx in 0_usize..row_count {
                let raw = u64::from(
                    cursor.at(RowNumber::from(u32::try_from(row_idx).unwrap_or(u32::MAX))),
                );
                if raw != NULL_WORD && raw != home {
                    return Some(ProviderFault::FileNotVisited);
                }
            }
            None
        }
        CellKind::File | CellKind::Symbol | CellKind::Number | CellKind::Flag => None,
    }
}

/// Validates a validated catalog relation fill, binding symbol words on the first nonempty `Symbol`
/// column and preserving interning before any subsequent extent fault.
///
/// # Errors
///
/// Returns [`FileRefusal::Provider`] when any `Node`, `Span`, or `File` column violates `bounds`.
#[expect(
    clippy::too_many_arguments,
    reason = "Catalog fill validation binds symbol words and checks extents in column order."
)]
pub(crate) fn validate_and_bind_catalog_fill<S, Cat>(
    catalog: &Cat,
    language: &LanguageName,
    relation: Relation,
    slot: &S::Validated,
    bounds: ExtentBounds,
    file_dict: &Dictionary,
    run_dict: &mut Dictionary,
    reserved: &ReservedWords,
    word_cache: &mut WordTranslationCache,
    buffers: &mut FileBuffers<S>,
) -> Result<S::Table, FileRefusal>
where
    S: Tables,
    Cat: Catalog,
{
    let cols = catalog.columns(relation);
    let mut words_bound = false;
    for (idx, &col) in cols.iter().enumerate() {
        let col_num = ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX));
        let kind = catalog.kind(col);
        let col_name = catalog.column_name(col);
        let (is_nonempty, fault) = {
            let raw_reader = ryo_operators::run::service::raw(buffers, slot);
            let nonempty = usize::from(raw_reader.rows()) > 0_usize;
            let fault = check_column_extent(kind, col_name, &raw_reader, col_num, bounds);
            (nonempty, fault)
        };
        if kind == CellKind::Symbol && is_nonempty && !words_bound {
            let map = word_cache.snapshot(file_dict, run_dict, reserved);
            ryo_operators::run::service::bind_words(buffers, slot, || map);
            words_bound = true;
        }
        if let Some(provider_fault) = fault {
            let rel_name: &str = catalog.name(relation).into();
            return Err(FileRefusal::Provider {
                language: language.clone(),
                relation: RelationName::from(rel_name.to_owned()),
                fault: provider_fault,
            });
        }
    }
    Ok(ryo_operators::run::service::bound(buffers, slot))
}

/// Counts lines in a file byte slice: number of `\n` plus one if the last byte is not `\n`.
#[must_use = "Write the computed line count into the engine line-count relation."]
pub(crate) fn count_lines(bytes: FileBytes<'_>) -> Count {
    let raw: &[u8] = bytes.into();
    let mut newlines = 0_usize;
    for &byte in raw {
        if byte == b'\n' {
            newlines += 1_usize;
        }
    }
    let trailing = usize::from(raw.last().is_some_and(|&byte| byte != b'\n'));
    Count::from(newlines.saturating_add(trailing))
}
