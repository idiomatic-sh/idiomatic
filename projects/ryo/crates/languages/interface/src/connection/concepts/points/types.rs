//! Measuring point, count, and outcome identifiers and their closed vocabulary conversions.
use ryo_relations::catalog::types::Relation;

/// Stable measuring points entered by the language contract and services.
///
/// The nine provider-emitted variants (`WalkSyntax`, `WalkTree`, `WalkModel`,
/// `WalkRecognize`, `WalkFinished`, `Projection`, `ProjectContext`,
/// `ProjectManifest`, and `ProjectSpread`) are gated behind `#[cfg(test)]`
/// because `LanguagePoint` is crate-private (`dead_code = "deny"` and
/// `no-lint-suppressions` forbid unused non-test variants) and those points are
/// emitted by language adapter crates rather than by `ryo_language` itself;
/// their wire spellings are verified by unit and contract tests until the
/// language adapter crates arrive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LanguagePoint {
    /// Reading a walk's static vocabulary once at link.
    Vocabulary,
    /// Exporting kind, field, and fixed names from the linked languages.
    LinkedVocabularies,
    /// Binding the numbered walk and project engines to one shared registration.
    Connection,
    /// Freezing a walk's base fixed-name dictionary.
    VocabularyFreeze,
    /// Opening one worker's reader.
    Open,
    /// Opening one worker's per-file dictionary layers.
    OpenLayer,
    /// Walking one file through the numbered reader.
    Walk,
    /// Clearing a worker's per-file dictionary layers.
    WalkClear,
    /// Preparing the file tree writer for one file.
    WalkWriter,
    /// Parsing source syntax inside a walk.
    #[cfg(test)]
    WalkSyntax,
    /// Building the file tree inside a walk.
    #[cfg(test)]
    WalkTree,
    /// Building a language's file model inside a walk.
    #[cfg(test)]
    WalkModel,
    /// Recognizing a source path inside a walk.
    #[cfg(test)]
    WalkRecognize,
    /// Finishing the file tree writer inside a walk.
    #[cfg(test)]
    WalkFinished,
    /// Numbering a parsed model, preparing requested facts and delivering it.
    NumberedVisit,
    /// Handing a walked file to the consumer.
    Consume,
    /// Building per-element token words for syntax-tree queries.
    TokenWords,
    /// Submitting one written set of relation columns to a table sink.
    SubmitColumns,
    /// Writing a nonempty tree diagnostic batch to the language relation sink.
    DiagnosticRows,
    /// Building a cold expression-shape index.
    ShapeIndex,
    /// Classifying a file of structural keys in reverse order.
    KeyClasses,
    /// Reading one parser input buffer up to the first invalid byte.
    ReadPrefix,
    /// Writing per-file project notes.
    Notes,
    /// Filling one catalog relation for a file.
    Fill(Relation),
    /// Filling declared named file-scope relations.
    Named,
    /// Projecting one native tree relation.
    #[cfg(test)]
    Projection(Relation),
    /// Reading a repository's project across linked languages.
    Project,
    /// Collecting project entry candidates across linked languages.
    ProjectEntries,
    /// Selecting requested manifest relations this project supports.
    ManifestDemand,
    /// Sorting and deduplicating candidate paths before observation.
    ProjectCandidates,
    /// Appending observation paths from a single selected provider.
    ProjectAppend,
    /// Forwarding validated project rows and partial reports to the destination writer.
    ProjectDelivery,
    /// Resolving manifests for one language.
    ProjectResolve,
    /// Reading one file's project rows.
    ProjectFileRows,
    /// Collecting one file's project entry candidates.
    ProjectFileEntries,
    /// Building project context inside a project read.
    #[cfg(test)]
    ProjectContext,
    /// Reading one manifest inside a project read.
    #[cfg(test)]
    ProjectManifest,
    /// Spreading project work across files.
    #[cfg(test)]
    ProjectSpread,
}

/// Closed vocabulary of measurement count names recorded by language services.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LanguageCount {
    /// Consulted project dependencies.
    Consulted,
    /// Linked languages contributing a vocabulary.
    Languages,
    /// Collected or appended candidate project entries.
    Entries,
    /// Written rows of a catalog relation fill.
    Rows,
    /// Requested named file-scope relations.
    Relations,
    /// Refused manifests returned by project resolution.
    Refused,
    /// Walked tree elements and token words.
    Elements,
    /// Input source bytes or written per-file project note bytes.
    Bytes,
}

/// Closed vocabulary of fallible operation outcomes recorded by language services.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LanguageOutcome {
    /// A catalog relation fill wrote rows (complete or partial).
    Written,
    /// A catalog relation fill was refused as absent.
    Absent,
    /// Project resolution succeeded.
    Resolved,
    /// Project resolution returned `ProjectError::Context`.
    Context,
    /// Project resolution returned `ProjectError::Manifest`.
    Manifest,
    /// Walk or project operation returned `Unsupported`.
    Unsupported,
    /// File walk succeeded.
    Walked,
    /// File walk refused a worker with inconsistent metadata.
    WorkerMismatch,
    /// File walk returned `WalkError::Library`.
    Library,
    /// File walk rejected malformed source.
    Rejected,
}
