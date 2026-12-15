//! Measuring point, count, and outcome identifiers and their closed vocabulary conversions.
use super::constants as ids;
use instrumentation as perf;
use instrumentation::{CountName, OutcomeName, PointName};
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

/// Generate the relation-specific names used by the point conversion.
macro_rules! relation_point_fns {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        /// Resolve each fill through the declared relation vocabulary.
        const fn fill_point_name(relation: Relation) -> PointName {
            match relation {
                $( $( Relation::$variant => const {
                    perf::point_literal(ids::fill_bytes(Relation::$variant))
                }, )* )*
            }
        }
        /// Resolve projection names in the same relation order.
        #[cfg(test)]
        const fn projection_point_name(relation: Relation) -> PointName {
            match relation {
                $( $( Relation::$variant => const {
                    perf::point_literal(ids::projection_bytes(Relation::$variant))
                }, )* )*
            }
        }
    };
}
ryo_relations::each_relation!(relation_point_fns);

impl From<LanguagePoint> for PointName {
    fn from(point: LanguagePoint) -> Self {
        match point {
            LanguagePoint::Connection => const { perf::point_literal(ids::POINT_CONNECTION) },
            LanguagePoint::LinkedVocabularies => {
                const { perf::point_literal(ids::POINT_LINKED_VOCABULARIES) }
            }
            LanguagePoint::Vocabulary => const { perf::point_literal(ids::POINT_VOCABULARY) },
            LanguagePoint::VocabularyFreeze => {
                const { perf::point_literal(ids::POINT_VOCABULARY_FREEZE) }
            }
            LanguagePoint::Open => const { perf::point_literal(ids::POINT_OPEN) },
            LanguagePoint::OpenLayer => const { perf::point_literal(ids::POINT_OPEN_LAYER) },
            LanguagePoint::Walk => const { perf::point_literal(ids::POINT_WALK) },
            LanguagePoint::WalkClear => const { perf::point_literal(ids::POINT_WALK_CLEAR) },
            LanguagePoint::WalkWriter => const { perf::point_literal(ids::POINT_WALK_WRITER) },
            #[cfg(test)]
            LanguagePoint::WalkSyntax => const { perf::point_literal(ids::POINT_WALK_SYNTAX) },
            #[cfg(test)]
            LanguagePoint::WalkTree => const { perf::point_literal(ids::POINT_WALK_TREE) },
            #[cfg(test)]
            LanguagePoint::WalkModel => const { perf::point_literal(ids::POINT_WALK_MODEL) },
            #[cfg(test)]
            LanguagePoint::WalkRecognize => {
                const { perf::point_literal(ids::POINT_WALK_RECOGNIZE) }
            }
            #[cfg(test)]
            LanguagePoint::WalkFinished => const { perf::point_literal(ids::POINT_WALK_FINISHED) },
            LanguagePoint::NumberedVisit => {
                const { perf::point_literal(ids::POINT_NUMBERED_VISIT) }
            }
            LanguagePoint::Consume => const { perf::point_literal(ids::POINT_CONSUME) },
            LanguagePoint::ReadPrefix => const { perf::point_literal(ids::POINT_READ_PREFIX) },
            LanguagePoint::KeyClasses => const { perf::point_literal(ids::POINT_KEY_CLASSES) },
            LanguagePoint::ShapeIndex => const { perf::point_literal(ids::POINT_SHAPE_INDEX) },
            LanguagePoint::DiagnosticRows => {
                const { perf::point_literal(ids::POINT_DIAGNOSTIC_ROWS) }
            }
            LanguagePoint::SubmitColumns => {
                const { perf::point_literal(ids::POINT_SUBMIT_COLUMNS) }
            }
            LanguagePoint::TokenWords => const { perf::point_literal(ids::POINT_TOKEN_WORDS) },
            LanguagePoint::Notes => const { perf::point_literal(ids::POINT_NOTES) },
            LanguagePoint::Fill(relation) => fill_point_name(relation),
            LanguagePoint::Named => const { perf::point_literal(ids::POINT_NAMED) },
            #[cfg(test)]
            LanguagePoint::Projection(relation) => projection_point_name(relation),
            LanguagePoint::Project => const { perf::point_literal(ids::POINT_PROJECT) },
            LanguagePoint::ProjectDelivery => {
                const { perf::point_literal(ids::POINT_PROJECT_DELIVERY) }
            }
            LanguagePoint::ProjectAppend => {
                const { perf::point_literal(ids::POINT_PROJECT_APPEND) }
            }
            LanguagePoint::ManifestDemand => {
                const { perf::point_literal(ids::POINT_MANIFEST_DEMAND) }
            }
            LanguagePoint::ProjectCandidates => {
                const { perf::point_literal(ids::POINT_PROJECT_CANDIDATES) }
            }
            LanguagePoint::ProjectEntries => {
                const { perf::point_literal(ids::POINT_PROJECT_ENTRIES) }
            }
            LanguagePoint::ProjectResolve => {
                const { perf::point_literal(ids::POINT_PROJECT_RESOLVE) }
            }
            LanguagePoint::ProjectFileRows => {
                const { perf::point_literal(ids::POINT_PROJECT_FILE_ROWS) }
            }
            LanguagePoint::ProjectFileEntries => {
                const { perf::point_literal(ids::POINT_PROJECT_FILE_ENTRIES) }
            }
            #[cfg(test)]
            LanguagePoint::ProjectContext => {
                const { perf::point_literal(ids::POINT_PROJECT_CONTEXT) }
            }
            #[cfg(test)]
            LanguagePoint::ProjectManifest => {
                const { perf::point_literal(ids::POINT_PROJECT_MANIFEST) }
            }
            #[cfg(test)]
            LanguagePoint::ProjectSpread => {
                const { perf::point_literal(ids::POINT_PROJECT_SPREAD) }
            }
        }
    }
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

impl From<LanguageCount> for CountName {
    fn from(count: LanguageCount) -> Self {
        match count {
            LanguageCount::Languages => const { perf::count_literal(ids::COUNT_LANGUAGES) },
            LanguageCount::Consulted => const { perf::count_literal(ids::COUNT_CONSULTED) },
            LanguageCount::Entries => const { perf::count_literal(ids::COUNT_ENTRIES) },
            LanguageCount::Rows => const { perf::count_literal(ids::COUNT_ROWS) },
            LanguageCount::Relations => const { perf::count_literal(ids::COUNT_RELATIONS) },
            LanguageCount::Refused => const { perf::count_literal(ids::COUNT_REFUSED) },
            LanguageCount::Elements => const { perf::count_literal(ids::COUNT_ELEMENTS) },
            LanguageCount::Bytes => const { perf::count_literal(ids::COUNT_BYTES) },
        }
    }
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
}

impl From<LanguageOutcome> for OutcomeName {
    fn from(outcome: LanguageOutcome) -> Self {
        match outcome {
            LanguageOutcome::Written => const { perf::outcome_literal(ids::OUTCOME_WRITTEN) },
            LanguageOutcome::Absent => const { perf::outcome_literal(ids::OUTCOME_ABSENT) },
            LanguageOutcome::Resolved => const { perf::outcome_literal(ids::OUTCOME_RESOLVED) },
            LanguageOutcome::Context => const { perf::outcome_literal(ids::OUTCOME_CONTEXT) },
            LanguageOutcome::Manifest => const { perf::outcome_literal(ids::OUTCOME_MANIFEST) },
            LanguageOutcome::Unsupported => {
                const { perf::outcome_literal(ids::OUTCOME_UNSUPPORTED) }
            }
            LanguageOutcome::Walked => const { perf::outcome_literal(ids::OUTCOME_WALKED) },
            LanguageOutcome::WorkerMismatch => {
                const { perf::outcome_literal(ids::OUTCOME_WORKER_MISMATCH) }
            }
            LanguageOutcome::Library => const { perf::outcome_literal(ids::OUTCOME_LIBRARY) },
        }
    }
}
