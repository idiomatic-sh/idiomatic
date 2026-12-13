//! `LinkedProjectService::new` and `ProjectEngine` implementation with manifest dispatch.

use super::interface::{ManifestMeasurement, ManifestRoute, ManifestRoutes};
use super::types::{ManifestDispatcher, ManifestPlan, RegisteredManifest};
use crate::author::concepts::project_context::interface::ProjectContext;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{
    Bytes, ManifestName, ObservedEntries, PrimaryFileRole, ProjectEntries, SourcePath,
};
use crate::connection::concepts::manifest::interface::ProjectEngine;
use crate::connection::concepts::manifest::types::{
    ManifestInput, ManifestReader, PerFileSupport, ProjectRequest, Resolved, SupportAnswer,
    WantedMatch,
};
use crate::connection::concepts::manifest_demand::interface::ManifestDemand;
use crate::connection::concepts::points::types::{LanguageCount, LanguageOutcome, LanguagePoint};
use crate::connection::concepts::project_rows::types::ProjectFileRows;
use crate::connection::errors::ProjectError;
use crate::connection::types::Coverage;
use crate::project::interface::{
    PerFileCapability as _, PerFileHandle, ProjectEntryCollector, ProjectUseCase,
};
use core::fmt;
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, OutcomeName, PointName,
};
use ryo_relations::{FileId, Relation, RowWriter};

/// Wraps a language's `ProjectUseCase` and measuring kit as the `ProjectEngine` the engine calls.
pub struct LinkedProjectService<P, I, C, M, E, D = RegisteredManifest>
where
    P: ProjectUseCase,
    I: Instruments,
{
    /// Static routing plan chosen by the provider composition root.
    plan: core::marker::PhantomData<fn() -> D>,
    /// Worker shared by every selected manifest item across project requests.
    worker: P::Worker<I>,
    /// Projects ordered receipts when resolution is skipped.
    context: C,
    /// Selects wanted relations before resolving a project.
    demand: M,
    /// Appends observation paths before project resolution.
    entries: E,
    /// Measures project resolution independently of individual reader scopes.
    instruments: I,
    /// Measuring adapter injected at link time.
    pub(super) dispatcher: ManifestDispatcher<I>,
}

impl<P, I, C, M, E, D> fmt::Debug for LinkedProjectService<P, I, C, M, E, D>
where
    P: ProjectUseCase,
    I: Instruments,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(core::any::type_name::<Self>())
            .finish_non_exhaustive()
    }
}

/// Generates manifest coverage lookup and wanted-relation dispatch across the catalog.
macro_rules! manifest_readings {
    (
        syntax { $( $syntax_variant:ident $syntax_module:ident $syntax_row:ident $syntax_column:ident ; )* }
        manifest { $( $variant:ident $module:ident $row:ident $column:ident ; )* }
        engine { $( $engine_variant:ident $engine_module:ident $engine_row:ident $engine_column:ident ; )* }
    ) => {
        /// Emits rows for every wanted manifest relation supported by `language`.
        fn write_wanted<P, I, C, M, E, D>(
            language: &LinkedProjectService<P, I, C, M, E, D>,
            input: &ManifestInput<'_, P::Derived>,
            symbols: &mut Symbols,
            out: &mut dyn RowWriter,
        ) where
            P: ProjectUseCase,
            I: Instruments,
            E: ProjectEntryCollector<Project = P>,
            D: ManifestPlan<P>,
            ManifestDispatcher<I>: ManifestRoutes<P, D, P::Worker<I>>,
        {
            $(
                if input.request.wanted.contains(&Relation::$variant) {
                    if let SupportAnswer::Reads(reader) = language.entries.provider().$module::<I>().as_ref() {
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
                $( Relation::$variant => match language.$module::<I>().as_ref() {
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

impl<P, I, C, M, E> LinkedProjectService<P, I, C, M, E>
where
    P: ProjectUseCase<Worker<I> = I>,
    I: Instruments,
    C: ProjectContext + Send + Sync,
    M: ManifestDemand,
    E: ProjectEntryCollector<Project = P>,
{
    /// Wraps a language's `ProjectUseCase` and measuring kit as a `ProjectEngine`.
    #[must_use = "discarding the linked project drops the configured project engine"]
    pub fn new(
        entries: E,
        dispatcher: ManifestDispatcher<I>,
        context: C,
        demand: M,
        instruments: I,
    ) -> Self {
        Self::with_manifests(entries, dispatcher, context, demand, instruments)
    }
}

impl<I: Instruments> ManifestDispatcher<I> {
    /// Bind one kit to all routes chosen for this project.
    #[must_use = "a dispatcher must be linked before running readers"]
    pub fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> ManifestMeasurement for ManifestDispatcher<I> {
    #[inline]
    #[track_caller]
    fn measure(&self, point: PointName, emit: impl FnOnce()) {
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
    I: Instruments,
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

impl<P, I, C, M, E, D> LinkedProjectService<P, I, C, M, E, D>
where
    P: ProjectUseCase,
    I: Instruments,
    D: ManifestPlan<P>,
    ManifestDispatcher<I>: ManifestRoutes<P, D, P::Worker<I>>,
    C: ProjectContext + Send + Sync,
    M: ManifestDemand,
    E: ProjectEntryCollector<Project = P>,
{
    /// Reports whether `wanted` intersects the relations this language resolves per-file.
    fn wants_per_file(&self, wanted: &[Relation]) -> WantedMatch {
        if self.per_file_support() == PerFileSupport::Supported
            && wanted
                .iter()
                .any(|relation| self.per_file_relations().contains(relation))
        {
            WantedMatch::Matched
        } else {
            WantedMatch::Unmatched
        }
    }

    /// Skip manifest resolution when no requested relation is supported by this project.
    fn wants_any_supported(&self, wanted: &[Relation]) -> WantedMatch {
        self.demand
            .select(wanted.iter().map(|&relation| self.coverage(relation)))
    }

    /// Bind the concrete project and its chosen manifest plan to the root kit.
    #[must_use = "discarding the linked project drops its manifest dispatch plan"]
    pub fn with_manifests(
        entries: E,
        dispatcher: ManifestDispatcher<I>,
        context: C,
        demand: M,
        instruments: I,
    ) -> Self
    where
        P: ProjectUseCase<Worker<I> = I>,
    {
        let worker = instruments.clone();
        Self::with_readers(entries, dispatcher, worker, context, demand, instruments)
    }

    /// Bind all manifest items to one provider-selected worker for the lifetime of the link.
    #[must_use = "discarding the linked project drops its manifest readers"]
    pub fn with_readers(
        entries: E,
        dispatcher: ManifestDispatcher<I>,
        worker: P::Worker<I>,
        context: C,
        demand: M,
        instruments: I,
    ) -> Self {
        Self {
            worker,
            context,
            demand,
            entries,
            instruments,
            dispatcher,
            plan: core::marker::PhantomData,
        }
    }
}

impl<P, I, C, M, E, D> ProjectEngine for LinkedProjectService<P, I, C, M, E, D>
where
    D: ManifestPlan<P>,
    ManifestDispatcher<I>: ManifestRoutes<P, D, P::Worker<I>>,
    P: ProjectUseCase,
    I: Instruments,
    C: ProjectContext + Send + Sync,
    M: ManifestDemand,
    E: ProjectEntryCollector<Project = P>,
{
    fn coverage(&self, relation: Relation) -> Coverage {
        manifest_coverage::<_, I>(self.entries.provider(), relation)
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
        if self.wants_per_file(request.wanted) == WantedMatch::Unmatched {
            return;
        }
        let PerFileHandle::Supported(per_file) = self.entries.provider().per_file() else {
            return;
        };
        let instruments = &self.instruments;
        let start = instruments.enter(PointName::from(LanguagePoint::ProjectFileEntries));
        let before = entries.0.len();
        (per_file.writers().entries)(per_file, request, file, bytes, entries);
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
        let instruments = &self.instruments;
        let point = PointName::from(LanguagePoint::ProjectFileRows);
        let start = instruments.enter(point);
        let outcome = if P::PerFile::SUPPORT == PerFileSupport::Unsupported {
            Err(ProjectError::Unsupported)
        } else if self.wants_per_file(request.wanted) == WantedMatch::Unmatched {
            Ok(Resolved {
                refused: Vec::new(),
                unlisted: Vec::new(),
                consulted: Vec::new(),
                observed_entries: self.context.receipt(observed),
                derived: (),
            })
        } else {
            match self.entries.provider().per_file() {
                PerFileHandle::Unsupported => Err(ProjectError::Unsupported),
                PerFileHandle::Supported(per_file) => (per_file.writers().rows)(
                    per_file, request, file, bytes, observed, symbols, rows,
                ),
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
        self.entries.provider().manifests()
    }

    fn primary_role(&self, path: SourcePath<'_>) -> PrimaryFileRole {
        self.entries.provider().primary_role(path)
    }

    fn project(
        &self,
        request: &ProjectRequest<'_>,
        symbols: &mut Symbols,
        // ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary (boxed/erased provider objects)
        out: &mut dyn RowWriter,
    ) -> Result<Resolved, ProjectError> {
        let instruments = &self.instruments;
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
                observed_entries: self.context.receipt(request.observed_entries),
                derived: (),
            });
        }
        let resolved = self.entries.provider().resolve(request);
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
        self.entries.collect(request, entries);
    }
}
