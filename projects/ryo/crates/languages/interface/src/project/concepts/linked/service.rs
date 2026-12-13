//! `LinkedProject::new` and `ProjectEngine` implementation with manifest dispatch.

use super::interface::{ManifestRoute, ManifestRoutes};
use super::types::{LinkedProject, ManifestDispatcher, ManifestPlan, RegisteredManifest};
use crate::author::concepts::project_context::interface::ProjectContext as _;
use crate::author::concepts::project_context::service::ProjectContextService;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{
    Bytes, ManifestName, ObservedEntries, PrimaryFileRole, ProjectEntries, SourcePath,
};
use crate::connection::concepts::manifest::interface::ProjectEngine;
use crate::connection::concepts::manifest::service::ManifestDemand;
use crate::connection::concepts::manifest::types::{
    ManifestInput, ManifestReader, PerFileSupport, ProjectRequest, Resolved, SupportAnswer,
    WantedMatch,
};
use crate::connection::concepts::points::types::{LanguageCount, LanguageOutcome, LanguagePoint};
use crate::connection::concepts::project_rows::types::ProjectFileRows;
use crate::connection::errors::ProjectError;
use crate::connection::types::Coverage;
use crate::project::interface::{PerFileHandle, PerFileProject as _, ProjectUseCase};
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, OutcomeName, PointName,
};
use ryo_relations::{FileId, Relation, RowWriter};

/// Generates manifest coverage lookup and wanted-relation dispatch across the catalog.
macro_rules! manifest_readings {
    (
        syntax { $( $syntax_variant:ident $syntax_module:ident $syntax_row:ident $syntax_column:ident ; )* }
        manifest { $( $variant:ident $module:ident $row:ident $column:ident ; )* }
        engine { $( $engine_variant:ident $engine_module:ident $engine_row:ident $engine_column:ident ; )* }
    ) => {
        /// Emits rows for every wanted manifest relation supported by `language`.
        fn write_wanted<P, I, D>(
            language: &LinkedProject<P, I, D>,
            input: &ManifestInput<'_, P::Derived>,
            symbols: &mut Symbols,
            out: &mut dyn RowWriter,
        ) where
            P: ProjectUseCase,
            I: Instruments,
            D: ManifestPlan<P>,
            ManifestDispatcher<I>: ManifestRoutes<P, D, P::Worker<I>>,
        {
            $(
                if input.request.wanted.contains(&Relation::$variant) {
                    if let SupportAnswer::Reads(reader) = language.project.$module::<I>().as_answer() {
                        ManifestRoute::<D::$variant, _, _, P::Worker<I>>::emit(&language.dispatcher, reader, |item| {
                            (item.read)(&language.worker, input, symbols, out);
                        });
                    }
                }
            )*
        }

        /// Returns static project coverage for `relation`.
        fn manifest_coverage<P, I>(language: &P, relation: Relation) -> Coverage
        where
            I: Instruments,
    P: ProjectUseCase + ?Sized,
        {
            match relation {
                $( Relation::$variant => match language.$module::<I>().as_answer() {
                    SupportAnswer::Reads(_) => Coverage::Answers,
                    SupportAnswer::NotInThisLanguage(cause) => Coverage::Absent(*cause),
                }, )*
                $( Relation::$syntax_variant => Coverage::Elsewhere, )*
                $( Relation::$engine_variant => Coverage::Elsewhere, )*
            }
        }
    };
}

ryo_relations::each_relation!(manifest_readings);

/// Reports whether `wanted` intersects the relations this language resolves per-file.
fn wants_per_file<P>(wanted: &[Relation]) -> WantedMatch
where
    P: ProjectUseCase + ?Sized,
{
    if P::PerFile::SUPPORT == PerFileSupport::Supported
        && wanted
            .iter()
            .any(|relation| P::PerFile::RELATIONS.contains(relation))
    {
        WantedMatch::Matched
    } else {
        WantedMatch::Unmatched
    }
}

impl<P, I> LinkedProject<P, I>
where
    P: ProjectUseCase<Worker<I> = I>,
    I: Instruments,
{
    /// Wraps a language's `ProjectUseCase` and measuring kit as a `ProjectEngine`.
    #[must_use = "discarding the linked project drops the configured project engine"]
    pub fn new(project: P, instruments: I) -> Self {
        Self::with_manifests(project, instruments)
    }
}

impl<I: Instruments> ManifestDispatcher<I> {
    /// Bind one kit to all routes chosen for this project.
    #[must_use = "a dispatcher must be linked before running readers"]
    pub fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Measure the complete item body, preserving the declaring item's source location.
    #[doc(hidden)]
    #[inline]
    #[track_caller]
    pub fn measure(&self, point: PointName, emit: impl FnOnce()) {
        let start = self.instruments.enter(point);
        emit();
        self.instruments.leave(start, &[]);
    }
}

/// Keep each relation's existing SDK reader when the caller has supplied no custom plan.
macro_rules! registered_readers {
    (
        syntax { $( $syntax:tt )* }
        manifest { $( $variant:ident $module:ident $row:ident $column:ident ; )* }
        engine { $( $engine:tt )* }
    ) => {
        $(type $variant = RegisteredManifest;)*
    }
}

impl<P: ProjectUseCase> ManifestPlan<P> for RegisteredManifest {
    ryo_relations::each_relation!(registered_readers);
}

impl<R, D, I, W> ManifestRoute<RegisteredManifest, R, D, W> for ManifestDispatcher<I>
where
    R: ryo_relations::RelationsItem,
    ryo_relations::CatalogMembership: From<[R; 0]>,
{
    #[inline]
    fn emit<F>(&self, registered: &ManifestReader<R, D, W>, emit: F)
    where
        F: FnOnce(&ManifestReader<R, D, W>),
    {
        emit(registered);
    }
}

impl<P, I, D> LinkedProject<P, I, D>
where
    P: ProjectUseCase,
    I: Instruments,
    D: ManifestPlan<P>,
    ManifestDispatcher<I>: ManifestRoutes<P, D, P::Worker<I>>,
{
    /// Skip manifest resolution when no requested relation is supported by this project.
    fn wants_any_supported(&self, wanted: &[Relation]) -> WantedMatch {
        ManifestDemand::new(&self.dispatcher.instruments)
            .select(wanted.iter().map(|&relation| self.coverage(relation)))
    }

    /// Bind the concrete project and its chosen manifest plan to the root kit.
    #[must_use = "discarding the linked project drops its manifest dispatch plan"]
    pub fn with_manifests(project: P, instruments: I) -> Self
    where
        P: ProjectUseCase<Worker<I> = I>,
    {
        Self::with_readers(project, instruments.clone(), instruments)
    }

    /// Bind all manifest items to one provider-selected worker for the lifetime of the link.
    #[must_use = "discarding the linked project drops its manifest readers"]
    pub fn with_readers(project: P, instruments: I, worker: P::Worker<I>) -> Self {
        Self {
            project,
            worker,
            dispatcher: ManifestDispatcher::new(instruments),
            plan: core::marker::PhantomData,
        }
    }
}

impl<P, I, D> ProjectEngine for LinkedProject<P, I, D>
where
    D: ManifestPlan<P>,
    ManifestDispatcher<I>: ManifestRoutes<P, D, P::Worker<I>>,
    P: ProjectUseCase,
    I: Instruments,
{
    fn coverage(&self, relation: Relation) -> Coverage {
        manifest_coverage::<_, I>(&self.project, relation)
    }

    fn per_file_support(&self) -> PerFileSupport {
        P::PerFile::SUPPORT
    }

    fn per_file_relations(&self) -> &'static [Relation] {
        P::PerFile::RELATIONS
    }

    fn file_entries(
        &self,
        request: &ProjectRequest<'_>,
        file: FileId,
        bytes: &Bytes,
        entries: &mut ProjectEntries,
    ) {
        if wants_per_file::<P>(request.wanted) == WantedMatch::Unmatched {
            return;
        }
        let PerFileHandle::Supported(per_file) = self.project.per_file() else {
            return;
        };
        let instruments = &self.dispatcher.instruments;
        let start = instruments.enter(PointName::from(LanguagePoint::ProjectFileEntries));
        let before = entries.0.len();
        per_file.file_entries(request, file, bytes, entries);
        let added = u64::try_from(entries.0.len().saturating_sub(before)).unwrap_or(u64::MAX);
        instruments.leave(
            start,
            &[MeasurementCount {
                name: CountName::from(LanguageCount::Entries),
                value: CountAmount::from(added),
            }],
        );
    }

    fn file_rows(
        &self,
        request: &ProjectRequest<'_>,
        file: FileId,
        bytes: &Bytes,
        observed: &ObservedEntries,
        symbols: &mut Symbols,
        rows: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        let instruments = &self.dispatcher.instruments;
        let point = PointName::from(LanguagePoint::ProjectFileRows);
        let start = instruments.enter(point);
        let outcome = if P::PerFile::SUPPORT == PerFileSupport::Unsupported {
            Err(ProjectError::Unsupported)
        } else if wants_per_file::<P>(request.wanted) == WantedMatch::Unmatched {
            Ok(Resolved {
                refused: Vec::new(),
                unlisted: Vec::new(),
                consulted: Vec::new(),
                observed_entries: ProjectContextService.receipt(observed),
                derived: (),
            })
        } else {
            match self.project.per_file() {
                PerFileHandle::Unsupported => Err(ProjectError::Unsupported),
                PerFileHandle::Supported(per_file) => {
                    per_file.file_rows(request, file, bytes, observed, symbols, rows)
                }
            }
        };
        let verdict = match &outcome {
            Ok(_) => OutcomeName::from(LanguageOutcome::Resolved),
            Err(ProjectError::Context { .. }) => OutcomeName::from(LanguageOutcome::Context),
            Err(ProjectError::Manifest { .. }) => OutcomeName::from(LanguageOutcome::Manifest),
            Err(ProjectError::Unsupported) => OutcomeName::from(LanguageOutcome::Unsupported),
        };
        instruments.outcome(point, verdict);
        instruments.leave(start, &[]);
        outcome
    }

    fn manifest_names(&self) -> &'static [ManifestName] {
        self.project.manifests()
    }

    fn primary_role(&self, path: SourcePath<'_>) -> PrimaryFileRole {
        self.project.primary_role(path)
    }

    fn project(
        &self,
        request: &ProjectRequest<'_>,
        symbols: &mut Symbols,
        // ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary (boxed/erased provider objects)
        out: &mut dyn RowWriter,
    ) -> Result<Resolved, ProjectError> {
        let instruments = &self.dispatcher.instruments;
        let point = PointName::from(LanguagePoint::ProjectResolve);
        let start = instruments.enter(point);
        if self.wants_any_supported(request.wanted) == WantedMatch::Unmatched {
            instruments.outcome(point, OutcomeName::from(LanguageOutcome::Resolved));
            instruments.leave(
                start,
                &[MeasurementCount {
                    name: CountName::from(LanguageCount::Refused),
                    value: CountAmount::from(0_u64),
                }],
            );
            return Ok(Resolved {
                refused: Vec::new(),
                unlisted: Vec::new(),
                consulted: Vec::new(),
                observed_entries: ProjectContextService.receipt(request.observed_entries),
                derived: (),
            });
        }
        let resolved = self.project.resolve(request);
        match resolved {
            Ok(resolved) => {
                let input = ManifestInput {
                    request,
                    derived: &resolved.derived,
                };
                write_wanted(self, &input, symbols, out);
                let refused_count = u64::try_from(resolved.refused.len()).unwrap_or(u64::MAX);
                instruments.outcome(point, OutcomeName::from(LanguageOutcome::Resolved));
                instruments.leave(
                    start,
                    &[MeasurementCount {
                        name: CountName::from(LanguageCount::Refused),
                        value: CountAmount::from(refused_count),
                    }],
                );
                Ok(Resolved {
                    refused: resolved.refused,
                    unlisted: resolved.unlisted,
                    consulted: resolved.consulted,
                    observed_entries: resolved.observed_entries,
                    derived: (),
                })
            }
            Err(error) => {
                let verdict = match &error {
                    ProjectError::Context { .. } => OutcomeName::from(LanguageOutcome::Context),
                    ProjectError::Manifest { .. } => OutcomeName::from(LanguageOutcome::Manifest),
                    ProjectError::Unsupported => OutcomeName::from(LanguageOutcome::Unsupported),
                };
                instruments.outcome(point, verdict);
                instruments.leave(start, &[]);
                Err(error)
            }
        }
    }

    fn project_entries(&self, request: &ProjectRequest<'_>, entries: &mut ProjectEntries) {
        if self.wants_any_supported(request.wanted) == WantedMatch::Unmatched {
            return;
        }
        crate::project::service::ProjectEntryService::new(&self.dispatcher.instruments).collect(
            &self.project.entry_source(),
            request,
            entries,
        );
    }
}
