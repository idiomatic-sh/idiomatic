//! Constructor and accessors for `LanguageConnection`.
use super::concepts::points::constants as ids;
use super::concepts::points::types::{LanguageCount, LanguageOutcome};
use super::types::NamedRequest;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use instrumentation as perf;
use instrumentation::{CountName, OutcomeName};
use ryo_relations::catalog::types::Relation;

use super::interface::ConnectionServicePort;
use super::types::{LanguageConnection, LanguageIdentity, Registration};
use crate::connection::concepts::points::types::LanguagePoint;
use crate::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use crate::connection::types::LanguageBuild;
use crate::project::concepts::linked::interface::LinkedServicePort as ProjectEngine;
use instrumentation::{Instruments, PointName};
use ryo_relations::description::types::LanguageName;
use std::sync::Arc;

/// Builds shared language registrations on the requesting worker.
pub(super) struct ConnectionService<W, P, I> {
    /// Worker for single-file requests.
    walk: W,
    /// Provider for repository requests.
    project: P,
    /// Recorder shared by this worker.
    instruments: I,
}

impl<W: WalkEngineServicePort, P: ProjectEngine, I: Instruments> ConnectionService<W, P, I> {
    /// Select the walk and project engines before linking.
    pub(super) fn new(walk: W, project: P, instruments: I) -> Self {
        Self {
            walk,
            project,
            instruments,
        }
    }
}

impl<W: WalkEngineServicePort, P: ProjectEngine, I: Instruments> ConnectionServicePort
    for ConnectionService<W, P, I>
{
    type Walk = W;
    type Project = P;

    fn connect(self, name: LanguageName, build: LanguageBuild) -> LanguageConnection<W, P> {
        let start = self
            .instruments
            .enter(PointName::from(LanguagePoint::Connection));
        let connection = LanguageConnection(Registration {
            identity: LanguageIdentity { name, build },
            walk: Arc::new(self.walk),
            project: Arc::new(self.project),
        });
        self.instruments.leave(start, &[]);
        connection
    }
}

impl Debug for NamedRequest<'_, '_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(NamedRequest))
            .field(stringify!(relations), &self.relations)
            .finish_non_exhaustive()
    }
}

impl<W, P> AsRef<Registration<W, P>> for LanguageConnection<W, P> {
    fn as_ref(&self) -> &Registration<W, P> {
        &self.0
    }
}

impl<W, P> Clone for LanguageConnection<W, P> {
    fn clone(&self) -> Self {
        Self(Registration {
            identity: self.0.identity.clone(),
            walk: Arc::clone(&self.0.walk),
            project: Arc::clone(&self.0.project),
        })
    }
}

impl<W, P> Debug for LanguageConnection<W, P> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(LanguageConnection))
            .field(stringify!(name), &self.0.identity.name)
            .field(stringify!(build), &self.0.identity.build)
            .finish_non_exhaustive()
    }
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
            LanguageOutcome::Rejected => const { perf::outcome_literal(ids::OUTCOME_REJECTED) },
            LanguageOutcome::Library => const { perf::outcome_literal(ids::OUTCOME_LIBRARY) },
        }
    }
}
