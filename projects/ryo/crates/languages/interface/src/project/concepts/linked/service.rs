//! `LinkedProject::new` and `ProjectEngine` implementation with manifest dispatch.
use super::interface::LinkedServicePort;
use super::interface::ManifestPlan;
use super::types::RegisteredManifest;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{
    Bytes, ManifestName, ObservedEntries, PrimaryFileRole, ProjectEntries, SourcePath,
};
use crate::connection::concepts::declared::types::WantedMatch;
use crate::connection::concepts::manifest::interface::{ManifestReader, ManifestServicePort};
use crate::connection::concepts::manifest::types::ManifestSelection;
use crate::connection::concepts::manifest::types::{
    ManifestInput, PerFileSupport, ProjectRequest, Resolved, SupportAnswer,
};
use crate::connection::concepts::manifest_item::interface::ManifestRoute;
use crate::connection::concepts::points::types::{LanguageCount, LanguageOutcome, LanguagePoint};
use crate::connection::concepts::project_rows::types::ProjectFileRows;
use crate::connection::errors::ProjectError;
use crate::connection::types::Coverage;
use crate::project::concepts::project_entry::interface::{
    CollectServicePort as _, ProjectEntryServicePort,
};
use crate::project::concepts::provider::interface::{
    PerFileHandle, PerFileServicePort, ProviderServicePort as ProjectUseCase,
};
use crate::project::concepts::provider::types::NoPerFileReader;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, OutcomeName, PointName,
};
use rustc_hash::FxHashSet;
use ryo_relations::catalog::types::{CatalogMembership, Relation};
use ryo_relations::cells::interface::RelationsItem;
use ryo_relations::cells::types::FileId;
use ryo_relations::rows::interface::RowsServicePort as Rows;

/// Hold one provider and a shared worker kit for every project operation.
pub(super) struct LinkedService<P, I, D, M, A> {
    /// Provider for repository requests.
    project: P,
    /// Recorder shared by this worker.
    instruments: I,
    /// Manifest routing selected when linking.
    plan: D,
    /// Checks which manifest relations are requested.
    manifests: M,
    /// Collector for additional observation paths.
    entries: A,
}
impl<P, I: Instruments, D, M, A> LinkedService<P, I, D, M, A> {
    /// Bind a project provider to its manifest and entry policies.
    pub(super) fn new(project: P, plan: D, instruments: I, manifests: M, entries: A) -> Self {
        Self {
            project,
            instruments,
            plan,
            manifests,
            entries,
        }
    }
}
impl<P, I, D: Debug, M, A> Debug for LinkedService<P, I, D, M, A> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(LinkedService))
            .field(stringify!(plan), &self.plan)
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
        fn write_wanted<P,I,D,M,A>(
            language: &LinkedService<P,I,D,M,A>,
            input: &ManifestInput<'_, P::Derived>,
            symbols: &mut Symbols,
            out: &mut ProjectFileRows,
        ) where
            P: ProjectUseCase,
            I: Instruments,
            D: ManifestPlan<P,M>,
            M: ManifestServicePort,

        {
            $(
                if input.request.wanted.contains(&Relation::$variant) {
                    let supported=language.project.$module::<M>();
                    if let SupportAnswer::Reads(registered) = <&SupportAnswer<_>>::from(&supported) {
                        let item = <D::$variant as ManifestRoute<ryo_relations::catalog::schema::$variant,P::Derived,M>>::ROUTE;
                        let ManifestReader::Declared { read, .. } = match &item { ManifestSelection::Registered => registered, ManifestSelection::Declared(reader) => reader };
                        read(&language.manifests,input,symbols,(&mut *out).into());
                    }
                }
            )*
        }

        /// Returns static project coverage for `relation`.
        fn manifest_coverage<P, M>(language: &P, relation: Relation) -> Coverage
        where
            M: ManifestServicePort,
    P: ProjectUseCase + ?Sized,
        {
            match relation {
                $( Relation::$variant => match <&SupportAnswer<_>>::from(&language.$module::<M>()) {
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

/// Test the requested set against the provider's declared file support.
fn wants_per_file(
    wanted: &[Relation],
    support: PerFileSupport,
    relations: &[Relation],
) -> WantedMatch {
    if support != PerFileSupport::Supported || wanted.is_empty() {
        return WantedMatch::Unmatched;
    }
    match relations {
        [] => WantedMatch::Unmatched,
        [only] => {
            if wanted.contains(only) {
                WantedMatch::Matched
            } else {
                WantedMatch::Unmatched
            }
        }
        many => {
            let mut supported_set: FxHashSet<Relation> = FxHashSet::default();
            supported_set.extend(many.iter().copied());
            if wanted
                .iter()
                .any(|relation| supported_set.contains(relation))
            {
                WantedMatch::Matched
            } else {
                WantedMatch::Unmatched
            }
        }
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

impl<P: ProjectUseCase, I> ManifestPlan<P, I> for RegisteredManifest {
    ryo_relations::each_relation!(registered_readers);
}

impl<R: RelationsItem, D, I> ManifestRoute<R, D, I> for RegisteredManifest
where
    CatalogMembership: From<[R; 0]>,
    ProjectFileRows: Rows<R::Row>,
{
    const ROUTE: ManifestSelection<ManifestReader<R, D, I>> = ManifestSelection::Registered;
}
impl<
    P: ProjectUseCase,
    I: Instruments,
    D: ManifestPlan<P, M>,
    M: ManifestServicePort,
    A: ProjectEntryServicePort,
> LinkedService<P, I, D, M, A>
{
    /// Check for a requested relation supported by the provider.
    fn wants_any_supported(&self, wanted: &[Relation]) -> WantedMatch {
        self.manifests
            .select(wanted.iter().map(|&relation| self.coverage(relation)))
    }
}

impl<P, I, D, M: ManifestServicePort, A: ProjectEntryServicePort> LinkedServicePort
    for LinkedService<P, I, D, M, A>
where
    D: ManifestPlan<P, M>,
    P: ProjectUseCase,
    I: Instruments,
{
    fn coverage(&self, relation: Relation) -> Coverage {
        manifest_coverage::<_, M>(&self.project, relation)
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
        if wants_per_file(request.wanted, P::PerFile::SUPPORT, P::PerFile::RELATIONS)
            == WantedMatch::Unmatched
        {
            return;
        }
        let PerFileHandle::Supported(per_file) = self.project.per_file() else {
            return;
        };
        let instruments = &self.instruments;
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
        let instruments = &self.instruments;
        let point = PointName::from(LanguagePoint::ProjectFileRows);
        let start = instruments.enter(point);
        let outcome = if P::PerFile::SUPPORT == PerFileSupport::Unsupported {
            Err(ProjectError::Unsupported)
        } else if wants_per_file(request.wanted, P::PerFile::SUPPORT, P::PerFile::RELATIONS)
            == WantedMatch::Unmatched
        {
            Ok(Resolved {
                refused: Vec::new(),
                unlisted: Vec::new(),
                consulted: Vec::new(),
                observed_entries: self.project.receipt(observed).to_vec(),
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
        out: &mut ProjectFileRows,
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
                observed_entries: self.project.receipt(request.observed_entries).to_vec(),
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
        A::Collector::from((&self.entries, self.project.entry_source())).collect(request, entries);
    }
}
impl PerFileServicePort for NoPerFileReader {
    const SUPPORT: PerFileSupport = PerFileSupport::Unsupported;
    const RELATIONS: &'static [Relation] = &[];

    fn file_entries(
        &self,
        request: &ProjectRequest<'_>,
        file: FileId,
        bytes: &Bytes,
        out: &mut ProjectEntries,
    ) {
        match (request, file, bytes, out, *self) {}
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
        match (request, file, bytes, observed, symbols, rows, *self) {}
    }
}
