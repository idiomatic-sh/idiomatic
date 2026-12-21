//! The analysis port, implemented with ryo's static SDK: one reusable `Validator` and one reusable
//! `Linter` built over the linked `LanguageBundle`, plus catalog inspection.

use std::num::NonZeroUsize;

use ryo::query::{
    CatalogText as RyoCatalogText, HostKind, HostedRelation, LanguageBundle,
    LintEntryServicePort as LintEngine, Linter, LinterCache, LinterPool, MemoryBudget, MemoryBytes,
    OperatorLookup, RefusedKind, RelationLookup, RelationName,
    ValidateEntryServicePort as ValidateEngine, ValidateError, ValidateRequest, Validator, Workers,
};

use super::constants::{
    FILE_KIND, NO_REPORT, OPERATORS_LISTED, PLACED, PLACED_SUMMARY, RELATIONS_LISTED, TEXT_KIND,
    UNKNOWN_OPERATION,
};
use super::schemas::{self, error, operator_page, placed_columns, relation_page, report};
use crate::outbound::analysis::errors::AnalysisError;
use crate::outbound::analysis::interface::AnalysisPort;
use crate::outbound::analysis::types::{
    AnalysisReport, AnalysisRequest, AnalysisSettings, InvalidReason, Memory, QueryVerdict,
};
use tastemaker_values::domain::catalog::types::{
    CatalogColumn, CatalogEntries, CatalogEntry, CatalogName, CatalogText, Grammar, OperatorAnswer,
    Production, RelationAnswer, RelationPage,
};
use tastemaker_values::domain::definitions::types::QueryText;

/// The ryo analysis adapter, over the languages the edge linked and the settings it set.
#[derive(Debug)]
pub(crate) struct AnalysisRyoAdapter<L, U, V> {
    /// The languages the edge linked, which every call and catalog lookup runs over.
    languages: L,
    /// ryo's linter over the languages, built once when the worker pool succeeded, or why the pool was unavailable.
    engine: Result<Linter<U>, AnalysisError>,
    /// ryo's validator over the languages, built once and reused across every validation call.
    validator: Validator<V>,
}

impl AnalysisRyoAdapter<(), (), ()> {
    /// The adapter over `languages`, every call run under `settings` and keeping its work in `cache`.
    #[must_use]
    pub(crate) fn with_cache<L>(
        languages: L,
        settings: AnalysisSettings,
        cache: LinterCache,
    ) -> AnalysisRyoAdapter<L, impl LintEngine + 'static, impl ValidateEngine + 'static>
    where
        L: LanguageBundle,
    {
        let validator = languages.build_validator();
        let memory = budget(settings.memory);
        let engine = settings.pool.0.map_err(engine).map(|pool| {
            let linter_pool = NonZeroUsize::new(pool.current_num_threads()).map_or(
                LinterPool::CurrentThread,
                |workers| {
                    if workers.get() <= 1 {
                        LinterPool::CurrentThread
                    } else {
                        LinterPool::Workers(Workers(workers))
                    }
                },
            );
            languages.build_linter(linter_pool, memory, cache)
        });
        AnalysisRyoAdapter {
            languages,
            engine,
            validator,
        }
    }

    /// The adapter over `languages`, running every lint call inline on the caller's thread with no
    /// cache and no extra worker pool (for hosted count/verdict calls and parallel scenario checks).
    #[must_use]
    pub(crate) fn inline<L>(
        languages: L,
        memory: Memory,
    ) -> AnalysisRyoAdapter<L, impl LintEngine + 'static, impl ValidateEngine + 'static>
    where
        L: LanguageBundle,
    {
        let validator = languages.build_validator();
        let engine =
            Ok(languages.build_linter(LinterPool::CurrentThread, budget(memory), LinterCache::Off));
        AnalysisRyoAdapter {
            languages,
            engine,
            validator,
        }
    }

    /// The adapter over `languages` and `settings`, keeping its work where `store` says.
    #[must_use]
    pub(crate) fn kept<L>(
        languages: L,
        settings: AnalysisSettings,
        store: &tastemaker_values::domain::settings::types::Store,
    ) -> AnalysisRyoAdapter<
        L,
        impl LintEngine + 'static + use<L>,
        impl ValidateEngine + 'static + use<L>,
    >
    where
        L: LanguageBundle,
    {
        Self::with_cache(languages, settings, schemas::cache(store))
    }
}

impl<L, U, V> AnalysisPort for AnalysisRyoAdapter<L, U, V>
where
    L: LanguageBundle,
    U: LintEngine + 'static,
    V: ValidateEngine + 'static,
{
    fn validate(&self, query: &QueryText) -> Result<QueryVerdict, AnalysisError> {
        let text = match schemas::query(query) {
            Ok(text) => text,
            Err(reason) => {
                return Ok(QueryVerdict::Invalid(InvalidReason(reason.into())));
            }
        };
        let (name, columns) = placed_columns();
        match self.validator.validate(ValidateRequest {
            // A definition's query reads only the relations it names and the placed rows: no other rule's output.
            observations: Vec::new(),
            text,
            hosted: vec![HostedRelation { name, columns }],
            named: Vec::new(),
        }) {
            Ok(_) => Ok(QueryVerdict::Valid),
            Err(refusal) => {
                let is_unknown_relation = matches!(
                    &refusal,
                    ValidateError::Refused { error } if error.kind == RefusedKind::UnknownRelation
                );
                let said = refusal.to_string();
                Ok(QueryVerdict::Invalid(InvalidReason(
                    if is_unknown_relation {
                        format!("{said}; {RELATIONS_LISTED}")
                    } else if said.starts_with(UNKNOWN_OPERATION) {
                        format!("{said}; {OPERATORS_LISTED}")
                    } else {
                        said
                    }
                    .into(),
                )))
            }
        }
    }

    fn lint(&self, request: AnalysisRequest) -> Result<AnalysisReport, AnalysisError> {
        let sdk = schemas::request(request)?;
        let linter = self.engine.as_ref().map_err(Clone::clone)?;
        let Some(outcome) = linter.lint(vec![sdk]).into_iter().next() else {
            return Err(engine(NO_REPORT));
        };
        outcome.map_err(error).map(report)
    }

    fn relations(&self) -> Result<CatalogEntries, AnalysisError> {
        Ok(CatalogEntries(
            self.languages
                .list_relations()
                .0
                .into_iter()
                .map(|relation| CatalogEntry {
                    name: CatalogName(relation.name.as_ref().into()),
                    summary: CatalogText(relation.summary.0.into()),
                })
                .chain(std::iter::once(placed_page().entry))
                .collect(),
        ))
    }

    fn relation(&self, name: &CatalogName) -> Result<RelationAnswer, AnalysisError> {
        if &*name.0 == PLACED {
            return Ok(RelationAnswer::Found(placed_page()));
        }
        let lookup = RelationName::from(name.0.to_string());
        Ok(match self.languages.describe_relation(&lookup) {
            RelationLookup::Found(described) => RelationAnswer::Found(relation_page(described)),
            RelationLookup::Unknown => RelationAnswer::Unknown,
        })
    }

    fn operators(&self) -> Result<CatalogEntries, AnalysisError> {
        Ok(CatalogEntries(
            self.languages
                .list_operators()
                .0
                .into_iter()
                .map(|operator| CatalogEntry {
                    name: CatalogName(operator.name.0.into()),
                    summary: CatalogText(operator.summary.0.into()),
                })
                .collect(),
        ))
    }

    fn operator(&self, name: &CatalogName) -> Result<OperatorAnswer, AnalysisError> {
        let lookup = RyoCatalogText::from(&*name.0);
        Ok(match self.languages.describe_operator(&lookup) {
            OperatorLookup::Found(described) => OperatorAnswer::Found(operator_page(described)),
            OperatorLookup::Unknown => OperatorAnswer::Unknown,
        })
    }

    fn grammar(&self) -> Result<Grammar, AnalysisError> {
        Ok(Grammar(
            self.languages
                .grammar()
                .0
                .into_iter()
                .map(|production| Production {
                    name: CatalogName(production.name.0.into()),
                    form: CatalogText(production.form.0.into()),
                    example: CatalogText(production.example.0.into()),
                })
                .collect(),
        ))
    }
}

/// A zero byte limit delegates to the machine budget, just like an unspecified limit.
fn budget(memory: Memory) -> MemoryBudget {
    match memory {
        Memory::Bytes(bytes) if bytes.0 != 0 => MemoryBudget::Bytes(MemoryBytes(bytes.0)),
        Memory::Machine | Memory::Bytes(_) => MemoryBudget::Machine,
    }
}

/// The port's failure for an engine or pool error.
fn engine(reason: impl std::fmt::Display) -> AnalysisError {
    AnalysisError::Engine {
        reason: reason.to_string(),
    }
}

/// The catalog's page for `tastemaker.placed`: its columns, and no language, since Tastemaker supplies it.
fn placed_page() -> RelationPage {
    let entry = CatalogEntry {
        name: CatalogName(PLACED.into()),
        summary: CatalogText(PLACED_SUMMARY.into()),
    };
    let columns = placed_columns().1.into_iter();
    let columns = columns.map(|column| CatalogColumn {
        kind: CatalogName(
            if column.kind == HostKind::File {
                FILE_KIND
            } else {
                TEXT_KIND
            }
            .into(),
        ),
        name: CatalogName(column.name.as_ref().into()),
        words: Vec::new(),
    });
    RelationPage {
        entry,
        columns: columns.collect(),
        languages: Vec::new(),
    }
}
