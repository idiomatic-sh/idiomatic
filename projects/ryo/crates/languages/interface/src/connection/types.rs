//! Shared per-file walk, fill, and named-relation request and answer types.
use crate::author::types::SyntaxCompleteness;
use crate::author::types::{ByteSlice, SourcePath, ToolMessage};

use ryo_relations::catalog::types::NameRef;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::LanguageName;
use ryo_relations::row_writer::types::Missing;
use ryo_relations::terms::types::AbsenceCause;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::types::CellKind;
use std::sync::Arc;

/// Co-mutated provider file model and per-file dictionary passed to catalog relation fillers.
#[derive(Debug)]
pub struct FillContext<'a, File: ?Sized> {
    /// Open provider file model borrowed for the visit.
    pub file: &'a mut File,
    /// Per-file dictionary layer for interning relation spellings.
    pub words: &'a mut Dictionary,
}

/// Explanatory sentence attached to a partial fill report.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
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

/// Static syntax-rendering capability reported by a language's `WalkEngine`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RenderSupport {
    /// The language implements syntax rendering through `Fillers::renderer`.
    Supported,
    /// The language does not implement syntax rendering; the wrapper answers uniformly
    /// with `RenderOutcome::Unsupported(RenderReason::from(NoSyntaxRenderer))`.
    Unsupported,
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

/// Whether any selected relation needs analysis while the parser owns the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FillDemand {
    /// Prepare the facts needed by analysis-dependent fills.
    Wanted,
    /// Only fills independent of parser analysis may be requested.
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

/// Whether the caller requests per-element token words populated during a file visit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum WordRequest {
    /// Only the node prefix is observable. No spelling column is required.
    NodesOnly,
    /// Populate per-element token words for syntax-tree screening.
    Wanted,
    /// Skip populating per-element token words.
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

/// Where the first incompleteness report originated.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PartialOrigin {
    /// No explicit file was supplied.
    Unspecified,
    /// The provider identified this file.
    File(FileId),
}

/// Partial-fill evidence recorded when a filler could not read part of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartialRows {
    /// Explicit file reported by the provider, if it identified one.
    pub origin: PartialOrigin,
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

/// Per-file parameters passed to `WalkUseCase::walk`.
///
/// Borrow the validated prefix with `ValidatedSource::from(request.source)`. Its
/// text includes a leading BOM and stops at the first invalid byte. The remaining
/// valid runs and `InvalidSequences` support recovery without revalidating input.
///
/// Defer tokens before opening a segment. Materialize the requested tokens after
/// closing nodes and before calling `embed` or `finished`. Sibling classifiers
/// can still take and publish fields after materialization.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WalkRequest<'a> {
    /// Repository-relative path of the file.
    pub path: SourcePath<'a>,
    /// Numeric identifier assigned to the file in this run.
    pub file: FileId,
    /// Raw source bytes of the file.
    pub source: ByteSlice<'a>,
    /// Whether the caller requests field codes on tree edges.
    pub fields: FieldRequest,
    /// Union of the provider's analysis requirements for the selected relations.
    pub fills: FillDemand,
}

/// Request passed to `FactSource::named` and the provider selected by `Fillers::named`.
pub struct NamedRequest<'a, 'w> {
    /// Surviving named schemas requested in name order.
    pub relations: &'a [&'a FileRelation],
    /// Dedicated per-file dictionary for named relation symbol cells.
    pub words: &'w mut Dictionary,
}

/// Request passed to `TypedReader::visit` and `NumberedReader::visit`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VisitRequest<'a> {
    /// Per-file parameters forwarded to `WalkUseCase::walk`.
    pub request: WalkRequest<'a>,
    /// Whether the language was named explicitly or detected from the path.
    pub naming: LanguageNaming,
    /// Whether the caller requests per-file project notes.
    pub notes: NoteRequest,
    /// Whether the caller wants per-element token words populated.
    pub words: WordRequest,
}

/// A single linked language carrying its name, build, walk engine, and project engine.
pub struct LanguageConnection<W, P>(pub(super) Registration<W, P>);

/// Shared, read-only view of a connection registered by the language service.
#[derive(Debug)]
pub struct Registration<W, P> {
    /// Identity shared by both registered engines.
    pub identity: LanguageIdentity,
    /// Selected per-file walk engine.
    pub walk: Arc<W>,
    /// Selected repository project engine.
    pub project: Arc<P>,
}

/// Language package name and registered build version.
#[derive(Clone, Debug)]
pub struct LanguageIdentity {
    /// Language selected by the caller.
    pub name: LanguageName,
    /// Version of its implementation.
    pub build: LanguageBuild,
}

/// Which build of a language crate is linked (its package version).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct LanguageBuild(String);

impl AsRef<str> for LanguageBuild {
    #[inline]
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl From<String> for LanguageBuild {
    #[inline]
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<LanguageBuild> for String {
    #[inline]
    fn from(value: LanguageBuild) -> Self {
        value.0
    }
}
