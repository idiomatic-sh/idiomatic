//! `LinkedProject::new` and `ProjectEngine` implementation with manifest dispatch.

use super::types::{LinkedProject, LinkedProjectState};
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{
    Bytes, ManifestName, ObservedEntries, PrimaryFileRole, ProjectEntries, SourcePath,
};
use crate::connection::concepts::manifest::interface::ProjectEngine;
use crate::connection::concepts::manifest::types::{
    ManifestInput, ProjectRequest, Resolved, SupportAnswer,
};
use crate::connection::concepts::points::types::{LanguageCount, LanguageOutcome, LanguagePoint};
use crate::connection::concepts::project_rows::types::ProjectFileRows;
use crate::connection::errors::ProjectError;
use crate::connection::types::Coverage;
use crate::project::interface::ProjectUseCase;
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
        fn write_wanted<P>(
            language: &P,
            input: &ManifestInput<'_, P::Derived>,
            symbols: &mut Symbols,
            out: &mut dyn RowWriter,
        ) where
            P: ProjectUseCase + ?Sized,
        {
            $(
                if input.request.wanted.contains(&Relation::$variant) {
                    if let SupportAnswer::Reads(reader) = language.$module().as_answer() {
                        (reader.read)(input, symbols, out);
                    }
                }
            )*
        }

        /// Returns static project coverage for `relation`.
        fn manifest_coverage<P>(language: &P, relation: Relation) -> Coverage
        where
            P: ProjectUseCase + ?Sized,
        {
            match relation {
                $( Relation::$variant => match language.$module().as_answer() {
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

impl<P, I> LinkedProject<P, I>
where
    P: ProjectUseCase,
    I: Instruments,
{
    /// Wraps a language's `ProjectUseCase` and measuring kit as a `ProjectEngine`.
    #[must_use = "discarding the linked project drops the configured project engine"]
    pub fn new(project: P, instruments: I) -> Self {
        Self::from(LinkedProjectState {
            project,
            instruments,
        })
    }
}

impl<P, I> ProjectEngine for LinkedProject<P, I>
where
    P: ProjectUseCase,
    I: Instruments,
{
    fn coverage(&self, relation: Relation) -> Coverage {
        let state: &LinkedProjectState<P, I> = self.as_ref();
        manifest_coverage(&state.project, relation)
    }

    fn file_entries(
        &self,
        request: &ProjectRequest,
        file: FileId,
        bytes: &Bytes,
        entries: &mut ProjectEntries,
    ) {
        let state: &LinkedProjectState<P, I> = self.as_ref();
        let instruments = &state.instruments;
        let start = instruments.enter(PointName::from(LanguagePoint::ProjectFileEntries));
        let before = entries.0.len();
        state.project.file_entries(request, file, bytes, entries);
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
        request: &ProjectRequest,
        file: FileId,
        bytes: &Bytes,
        observed: &ObservedEntries,
        symbols: &mut Symbols,
        rows: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        let state: &LinkedProjectState<P, I> = self.as_ref();
        let instruments = &state.instruments;
        let point = PointName::from(LanguagePoint::ProjectFileRows);
        let start = instruments.enter(point);
        let outcome = state
            .project
            .file_rows(request, file, bytes, observed, symbols, rows);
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
        let state: &LinkedProjectState<P, I> = self.as_ref();
        state.project.manifests()
    }

    fn primary_role(&self, path: SourcePath<'_>) -> PrimaryFileRole {
        let state: &LinkedProjectState<P, I> = self.as_ref();
        state.project.primary_role(path)
    }

    fn project(
        &self,
        request: &ProjectRequest,
        symbols: &mut Symbols,
        // ignore: idiomatic.arch/no-dyn-trait - outbound/language/api.txt heterogeneous language-plugin boundary
        out: &mut dyn RowWriter,
    ) -> Result<Resolved, ProjectError> {
        let state: &LinkedProjectState<P, I> = self.as_ref();
        let instruments = &state.instruments;
        let point = PointName::from(LanguagePoint::ProjectResolve);
        let start = instruments.enter(point);
        let resolved = state.project.resolve(request);
        match resolved {
            Ok(resolved) => {
                let input = ManifestInput {
                    request,
                    derived: &resolved.derived,
                };
                write_wanted(&state.project, &input, symbols, out);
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

    fn project_entries(&self, request: &ProjectRequest, entries: &mut ProjectEntries) {
        let state: &LinkedProjectState<P, I> = self.as_ref();
        state.project.project_entries(request, entries);
    }
}
