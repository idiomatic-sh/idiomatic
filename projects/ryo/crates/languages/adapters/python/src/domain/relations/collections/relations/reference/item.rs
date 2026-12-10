//! The `reference` relation of the language: every name reference in a Python file.

use crate::domain::keyed_rows::interface::KeyedRows as _;
use crate::domain::keyed_rows::service::KeyedRowsService;
use crate::domain::lexical_facts::interface::LexicalFacts as _;
use crate::domain::lexical_facts::service::LexicalFactsService;
use crate::domain::model_view::types::PythonWalk;

/// Reads the `reference` rows of one Python file from its syntax tree.
pub(crate) struct ReferenceItem;

ryo_language::fills! {
    ReferenceItem => ryo_language::Reference, walk(PythonWalk) |file, words, rows| {
        LexicalFactsService.reference_rows(file, words, rows);
    }
    key(ryo_language::Column::Reference(ryo_language::ReferenceColumn::Occurrence)) |file, words, key, rows| {
        KeyedRowsService.reference_rows_of(file, words, key, rows);
    }
}
