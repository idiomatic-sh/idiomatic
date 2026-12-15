//! The syntax tree, request and typed model for one file.
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::Bytes;
use crate::connection::types::{NoteRequest, WalkRequest, WordRequest};
use core::fmt::{Debug, Formatter, Result as FmtResult};
use instrumentation::CountAmount;
use ryo_relations::terms::types::Symbol;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::FileColumns;

/// Parsed syntax with an owned model or a short borrow for the visitor.
pub struct ParsedFile<'file, M> {
    /// Syntax columns for the completed file.
    pub tree: &'file FileColumns,
    /// Identifies the parsed input without copying source bytes.
    pub request: WalkRequest<'file>,
    /// The provider's typed file state, available for lazy reads during this visit.
    pub model: M,
}

impl<M> Debug for ParsedFile<'_, M> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(ParsedFile))
            .field(stringify!(file), &self.request.file)
            .field(stringify!(path), &self.request.path)
            .finish_non_exhaustive()
    }
}

/// Demand and buffers for this file, plus the counts checked after the walk.
pub(crate) struct NumberedVisitState<'a> {
    /// Project note demand for this file.
    pub(crate) notes_request: NoteRequest,
    /// Per-element spelling demand for this file.
    pub(crate) words_request: WordRequest,
    /// Reusable token words for syntax screening.
    pub(crate) words: &'a mut Vec<Symbol>,
    /// Catalog fills and rendering use this dictionary.
    pub(crate) fact_words: &'a mut Dictionary,
    /// Named relations have an independent dictionary.
    pub(crate) named_words: &'a mut Dictionary,
    /// Per-file notes for the project phase.
    pub(crate) notes: &'a mut Bytes,
    /// Symbol arena borrowed from the reader's caller.
    pub(crate) symbols: &'a mut Symbols,
    /// Element count recorded for the first model.
    pub(crate) elements: CountAmount,
    /// Every callback counts, including duplicate deliveries.
    pub(crate) visits: Count,
}
