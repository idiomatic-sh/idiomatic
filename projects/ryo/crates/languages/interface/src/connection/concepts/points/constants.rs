//! Wire byte names for language instrumentation points, counts, and outcomes.

use ryo_relations::catalog::types::Relation;

/// Wire name for `LanguagePoint::Connection`.
pub(super) const POINT_CONNECTION: &[u8] = b"language.connection.register";

/// Wire name for `LanguagePoint::LinkedVocabularies`.
pub(super) const POINT_LINKED_VOCABULARIES: &[u8] = b"language.linked_vocabularies";

/// Wire name for `LanguagePoint::Vocabulary`.
pub(super) const POINT_VOCABULARY: &[u8] = b"language.vocabulary";

/// Wire name for `LanguagePoint::VocabularyFreeze`.
pub(super) const POINT_VOCABULARY_FREEZE: &[u8] = b"language.vocabulary.freeze";

/// Wire name for `LanguagePoint::Open`.
pub(super) const POINT_OPEN: &[u8] = b"language.open";

/// Wire name for `LanguagePoint::OpenLayer`.
pub(super) const POINT_OPEN_LAYER: &[u8] = b"language.open.layer";

/// Wire name for `LanguagePoint::Walk`.
pub(super) const POINT_WALK: &[u8] = b"language.walk";

/// Wire name for `LanguagePoint::WalkClear`.
pub(super) const POINT_WALK_CLEAR: &[u8] = b"language.walk.clear";

/// Wire name for `LanguagePoint::WalkWriter`.
pub(super) const POINT_WALK_WRITER: &[u8] = b"language.walk.writer";

/// Wire name for `LanguagePoint::WalkSyntax`.
#[cfg(test)]
pub(super) const POINT_WALK_SYNTAX: &[u8] = b"language.walk.syntax";

/// Wire name for `LanguagePoint::WalkTree`.
#[cfg(test)]
pub(super) const POINT_WALK_TREE: &[u8] = b"language.walk.tree";

/// Wire name for `LanguagePoint::WalkModel`.
#[cfg(test)]
pub(super) const POINT_WALK_MODEL: &[u8] = b"language.walk.model";

/// Wire name for `LanguagePoint::WalkRecognize`.
#[cfg(test)]
pub(super) const POINT_WALK_RECOGNIZE: &[u8] = b"language.walk.recognize";

/// Wire name for `LanguagePoint::WalkFinished`.
#[cfg(test)]
pub(super) const POINT_WALK_FINISHED: &[u8] = b"language.walk.finished";

/// Wire name for `LanguagePoint::NumberedVisit`.
pub(super) const POINT_NUMBERED_VISIT: &[u8] = b"language.numbered_visit";

/// Wire name for `LanguagePoint::Consume`.
pub(super) const POINT_CONSUME: &[u8] = b"language.consume";

/// Wire name for `LanguagePoint::ReadPrefix`.
pub(super) const POINT_READ_PREFIX: &[u8] = b"language.source.prefix";

/// Wire name for `LanguagePoint::ShapeIndex`.
pub(super) const POINT_SHAPE_INDEX: &[u8] = b"language.shapes.index";

/// Wire name for `LanguagePoint::DiagnosticRows`.
pub(super) const POINT_DIAGNOSTIC_ROWS: &[u8] = b"language.diagnostics.rows";

/// Wire name for `LanguagePoint::SubmitColumns`.
pub(super) const POINT_SUBMIT_COLUMNS: &[u8] = b"language.columns.submit";

/// Wire name for `LanguagePoint::TokenWords`.
pub(super) const POINT_TOKEN_WORDS: &[u8] = b"language.token_words";

/// Wire name for `LanguagePoint::Notes`.
pub(super) const POINT_NOTES: &[u8] = b"language.notes";

/// Wire name for `LanguagePoint::Named`.
pub(super) const POINT_NAMED: &[u8] = b"language.named";

/// Wire name for `LanguagePoint::Project`.
pub(super) const POINT_PROJECT: &[u8] = b"language.project";

/// Wire name for `LanguagePoint::ProjectDelivery`.
pub(super) const POINT_PROJECT_DELIVERY: &[u8] = b"language.project.delivery";

/// Wire name for `LanguagePoint::ProjectAppend`.
pub(super) const POINT_PROJECT_APPEND: &[u8] = b"language.project.append";
/// Wire name for `LanguagePoint::ManifestDemand`.
pub(super) const POINT_MANIFEST_DEMAND: &[u8] = b"language.project.manifest_demand";

/// Wire name for `LanguagePoint::ProjectCandidates`.
pub(super) const POINT_PROJECT_CANDIDATES: &[u8] = b"language.project.candidates";

/// Wire name for `LanguagePoint::ProjectEntries`.
pub(super) const POINT_PROJECT_ENTRIES: &[u8] = b"language.project_entries";

/// Wire name for `LanguagePoint::ProjectResolve`.
pub(super) const POINT_PROJECT_RESOLVE: &[u8] = b"language.project.resolve";

/// Wire name for `LanguagePoint::ProjectFileRows`.
pub(super) const POINT_PROJECT_FILE_ROWS: &[u8] = b"language.project.file_rows";

/// Wire name for `LanguagePoint::ProjectFileEntries`.
pub(super) const POINT_PROJECT_FILE_ENTRIES: &[u8] = b"language.project.file_entries";

/// Wire name for `LanguagePoint::ProjectContext`.
#[cfg(test)]
pub(super) const POINT_PROJECT_CONTEXT: &[u8] = b"language.project.context";

/// Wire name for `LanguagePoint::ProjectManifest`.
#[cfg(test)]
pub(super) const POINT_PROJECT_MANIFEST: &[u8] = b"language.project.manifest";

/// Wire name for `LanguagePoint::ProjectSpread`.
#[cfg(test)]
pub(super) const POINT_PROJECT_SPREAD: &[u8] = b"language.project.spread";

/// Wire name for `LanguageCount::Languages`.
pub(super) const COUNT_LANGUAGES: &[u8] = b"languages";

/// Wire name for `LanguageCount::Consulted`.
pub(super) const COUNT_CONSULTED: &[u8] = b"consulted";

/// Wire name for `LanguageCount::Entries`.
pub(super) const COUNT_ENTRIES: &[u8] = b"entries";

/// Wire name for `LanguageCount::Rows`.
pub(super) const COUNT_ROWS: &[u8] = b"rows";

/// Wire name for `LanguageCount::Relations`.
pub(super) const COUNT_RELATIONS: &[u8] = b"relations";

/// Wire name for `LanguageCount::Refused`.
pub(super) const COUNT_REFUSED: &[u8] = b"refused";

/// Wire name for `LanguageCount::Elements`.
pub(super) const COUNT_ELEMENTS: &[u8] = b"elements";

/// Wire name for `LanguageCount::Bytes`.
pub(super) const COUNT_BYTES: &[u8] = b"bytes";

/// Wire name for `LanguageOutcome::Written`.
pub(super) const OUTCOME_WRITTEN: &[u8] = b"written";

/// Wire name for `LanguageOutcome::Absent`.
pub(super) const OUTCOME_ABSENT: &[u8] = b"absent";

/// Wire name for `LanguageOutcome::Resolved`.
pub(super) const OUTCOME_RESOLVED: &[u8] = b"resolved";

/// Wire name for `LanguageOutcome::Context`.
pub(super) const OUTCOME_CONTEXT: &[u8] = b"context";

/// Wire name for `LanguageOutcome::Manifest`.
pub(super) const OUTCOME_MANIFEST: &[u8] = b"manifest";

/// Wire name for `LanguageOutcome::Unsupported`.
pub(super) const OUTCOME_UNSUPPORTED: &[u8] = b"unsupported";

/// Wire name for `LanguageOutcome::Walked`.
pub(super) const OUTCOME_WALKED: &[u8] = b"walked";

/// Wire name for `LanguageOutcome::WorkerMismatch`.
pub(super) const OUTCOME_WORKER_MISMATCH: &[u8] = b"worker-mismatch";

/// Wire name for `LanguageOutcome::Library`.
pub(super) const OUTCOME_LIBRARY: &[u8] = b"library";

/// Defines `fill_bytes` and `projection_bytes` across every active catalog relation.
macro_rules! relation_bytes_fns {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        /// Returns the wire byte spelling for `LanguagePoint::Fill(relation)`.
        pub(super) const fn fill_bytes(relation: Relation) -> &'static [u8] {
            match relation {
                $( $( Relation::$variant => concat!("language.fill.", stringify!($module)).as_bytes(), )* )*
            }
        }

        /// Returns the wire byte spelling for `LanguagePoint::Projection(relation)`.
        #[cfg(test)]
        pub(super) const fn projection_bytes(relation: Relation) -> &'static [u8] {
            match relation {
                $( $( Relation::$variant => concat!("language.projection.", stringify!($module)).as_bytes(), )* )*
            }
        }
    };
}

ryo_relations::each_relation!(relation_bytes_fns);

/// Wire name for `LanguagePoint::KeyClasses`.
pub(super) const POINT_KEY_CLASSES: &[u8] = b"language.keys.classify";
