//! The `resolves` relation of the language: lexical resolution of references to definitions.

use crate::domain::keyed_rows::interface::KeyedRows as _;
use crate::domain::keyed_rows::service::KeyedRowsService;
use crate::domain::lexical_facts::interface::LexicalFacts as _;
use crate::domain::lexical_facts::service::LexicalFactsService;
use crate::domain::model_view::types::PythonWalk;

/// Reads the `resolves` rows of one Python file from its syntax tree.
pub(crate) struct ResolvesItem;

ryo_language::fills! {
    ResolvesItem => ryo_language::Resolves, walk(PythonWalk) |file, words, rows| {
        LexicalFactsService.resolves_rows(file, words, rows);
    }
    key(ryo_language::Column::Resolves(ryo_language::ResolvesColumn::Occurrence)) |file, words, key, rows| {
        KeyedRowsService.resolves_rows_of(file, words, key, rows);
    }
}
