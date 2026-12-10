//! Shared per-file walk, fill, and named-relation request and answer types.

use super::concepts::file_project::interface::FileProject;
use crate::author::concepts::diagnostics::types::SyntaxCompleteness;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{ByteSlice, SourcePath, ToolMessage};
use core::fmt;
use ryo_relations::{AbsenceCause, FileId, Missing, NameRef, Relation};
use ryo_symbols::Dictionary;
use ryo_table::CellKind;
use ryo_tree::FileTree;

/// Explanatory sentence attached to a partial fill report.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct FillerSentence(String);

impl AsRef<str> for FillerSentence {
    #[inline]
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl From<String> for FillerSentence {
    #[inline]
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<FillerSentence> for String {
    #[inline]
    fn from(value: FillerSentence) -> Self {
        value.0
    }
}

/// Whether a file was assigned to a language explicitly by name or detected from its path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LanguageNaming {
    /// The caller explicitly named the language.
    Named,
    /// The language is being detected from the path.
    Detected,
}

/// Whether a language recognizes and reads a path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Recognition {
    /// The language declines the file.
    Declines,
    /// The language reads the file.
    Reads,
}

/// Whether a language consults project observations during file walks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ProjectUse {
    /// The language reads project context.
    Reads,
    /// The language ignores project context.
    Ignores,
}

/// Whether the caller requests per-file project notes during a walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NoteRequest {
    /// Write per-file notes for the project phase.
    Wanted,
    /// Skip writing per-file notes.
    Unwanted,
}

/// Whether the caller requests grammar field codes on tree edges during a walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FieldRequest {
    /// Populate field codes on tree elements.
    Wanted,
    /// Skip populating field codes.
    Unwanted,
}

/// Syntax and lexical completeness reported for a walked file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FileCompleteness {
    /// Whether syntax recovery left missing structure.
    pub syntax: SyntaxCompleteness,
    /// Whether tokenization completed without lexical loss.
    pub lexical: SyntaxCompleteness,
}

/// Whether every filled relation for a file is guaranteed complete.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FillCompleteness {
    /// Every fill of the file is complete.
    Complete,
    /// At least one fill of the file may be incomplete.
    Incomplete,
}

/// Whether a language answers a catalog relation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coverage {
    /// The language never answers this relation, for the stated cause.
    Absent(AbsenceCause),
    /// The language answers this relation.
    Answers,
    /// Another part of the contract (project or host) answers this relation.
    Elsewhere,
}

/// How many rows of a relation a fill produced relative to the request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FillExtent {
    /// The rows requested by the caller's demand.
    Asked,
    /// Every row of the file even though a key was requested.
    Whole,
}

/// Result returned by a generated per-relation `Fillers` function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fill {
    /// The relation is absent from this language.
    Absent(AbsenceCause),
    /// Rows were written with the indicated extent.
    Written(FillExtent),
}

/// Partial-fill evidence recorded when a filler could not read part of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartialRows {
    /// First reported explanation sentence.
    pub cause: FillerSentence,
    /// Scope of rows that may be missing.
    pub missing: Missing,
}

/// Outcome returned by `FactSource::fill`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FactAnswer {
    /// All requested or whole-relation rows were written completely.
    Answered(FillExtent),
    /// Rows were written in part with the first reported partial evidence.
    Partial(PartialRows),
    /// The relation was refused for the stated absence cause.
    Refused(AbsenceCause),
}

/// Outcome of filling one language-declared named file-scope relation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileRows {
    /// Every row of the named relation was written.
    Complete,
    /// Some rows of the named relation are missing.
    Partial(ToolMessage),
}

/// Relations needed by the active query set during a file walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RelationNeeds<'a>(pub &'a [Relation]);

/// One column of a language-declared named file-scope relation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileColumn {
    /// Column name as queries reference it.
    pub name: NameRef<'static>,
    /// Table cell storage kind for this column.
    pub kind: CellKind,
}

/// Schema of one language-declared named file-scope relation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileRelation {
    /// Relation name as queries reference it.
    pub name: NameRef<'static>,
    /// Columns in emission order.
    pub columns: &'static [FileColumn],
}

/// Per-file parameters passed to `WalkUseCase::walk` and `NumberedReader::visit`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WalkRequest<'a> {
    /// Repository-relative path of the file.
    pub path: SourcePath<'a>,
    /// Numeric identifier assigned to the file in this run.
    pub file: FileId,
    /// Raw source bytes of the file.
    pub source: ByteSlice<'a>,
    /// Whether the language was named explicitly or detected.
    pub naming: LanguageNaming,
    /// Whether the caller requests per-file project notes.
    pub notes: NoteRequest,
    /// Whether the caller requests field codes on tree edges.
    pub fields: FieldRequest,
}

/// Request passed to `FactSource::named` and `Fillers::named`.
pub struct NamedRequest<'a, 'w> {
    /// Finished syntax tree of the open file.
    pub tree: &'a FileTree,
    /// Surviving named schemas requested in name order.
    pub relations: &'a [&'a FileRelation],
    /// Original walk request for the open file.
    pub request: WalkRequest<'a>,
    /// Project observations borrowed for this file visit.
    // ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary (boxed/erased provider objects)
    pub project: &'a dyn FileProject,
    /// Dedicated per-file dictionary for named relation symbol cells.
    pub words: &'w mut Dictionary,
    /// Per-file symbol arena lent for the visit.
    pub symbols: &'w mut Symbols,
}

impl fmt::Debug for NamedRequest<'_, '_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(NamedRequest))
            .field(stringify!(relations), &self.relations)
            .field(stringify!(request), &self.request)
            .finish_non_exhaustive()
    }
}

/// Request passed to `TypedReader::visit` and `NumberedReader::visit`.
#[derive(Clone, Copy)]
pub struct VisitRequest<'a> {
    /// Original walk request for the open file.
    pub request: WalkRequest<'a>,
    /// Catalog relations needed by the active query set.
    pub needs: RelationNeeds<'a>,
    /// File-scope named relations requested for this walk.
    pub named: &'a [&'a FileRelation],
    /// Project observations borrowed for this file visit.
    // ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary
    pub project: &'a dyn FileProject,
}

impl fmt::Debug for VisitRequest<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!(VisitRequest))
            .field(stringify!(request), &self.request)
            .field(stringify!(needs), &self.needs)
            .field(stringify!(named), &self.named)
            .finish_non_exhaustive()
    }
}
