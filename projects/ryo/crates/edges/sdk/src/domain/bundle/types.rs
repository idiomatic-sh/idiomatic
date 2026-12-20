//! Caller-facing contract and construction policies for a registered language bundle.
use crate::domain::cache::types::PackCacheDirectory;
use crate::domain::catalog::types::{
    CatalogText, GrammarProductions, LanguageSkips, LinkedLanguages, OperatorLookup,
    OperatorSummaries, RelationLookup, RelationSummaries,
};
use crate::resources::query::lint::interface::LintEntryServicePort;
use crate::resources::query::lint::types::Linter;
use crate::resources::query::run::types::{MemoryBudget, Workers};
use crate::resources::query::validate::interface::ValidateEntryServicePort;
use crate::resources::query::validate::types::Validator;
use ryo_language::author::types::FilePath;
use ryo_language::connection::types::Recognition;
use ryo_relations::description::types::RelationName;

/// Worker pool policy passed into `build_linter`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinterPool {
    /// Execute every job inline on the calling thread without spawning a Rayon pool.
    CurrentThread,
    /// Execute jobs on a Rayon pool sized to the requested worker count (clamped to host CPUs).
    Workers(Workers),
    /// Execute jobs on a Rayon pool sized to host parallelism.
    Host,
    /// Reject execution because no worker pool is available.
    Unavailable(CatalogText),
}

/// Findings and rule-pack cache policy passed into `build_linter`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinterCache {
    /// Discard findings between rounds and write nothing to disk.
    Off,
    /// Retain findings in memory within the constructed `Linter`.
    Memory,
    /// Persist findings and compiled `.ryopack` artifacts in `directory` scoped to the running binary.
    At(PackCacheDirectory),
}

/// Caller-facing contract over a registered bundle of language providers: constructs static
/// [`Linter`] and [`Validator`] handles and inspects linked-language and catalog metadata without
/// exposing any internal Ryo DI traits.
pub trait LanguageBundleServicePort: Clone + Send + Sync + 'static {
    /// Builds a reusable [`Linter`] over this bundle's languages with the selected worker pool,
    /// resident-memory budget, and cache policy.
    fn build_linter(
        &self,
        pool: LinterPool,
        memory: MemoryBudget,
        cache: LinterCache,
    ) -> Linter<impl LintEntryServicePort + 'static + use<Self>>;

    /// Builds a reusable [`Validator`] over this bundle's languages.
    fn build_validator(&self) -> Validator<impl ValidateEntryServicePort + 'static + use<Self>>;

    /// Returns every directory skipped by the linked languages, sorted by directory name.
    fn skipped(&self) -> LanguageSkips;

    /// Reports whether any linked language recognizes `path`.
    fn reads(&self, path: &FilePath) -> Recognition;

    /// Returns the registered languages in registration order with their build strings.
    fn languages(&self) -> LinkedLanguages;

    /// Lists every built-in catalog relation in name order with its one-line summary.
    fn list_relations(&self) -> RelationSummaries;

    /// Describes one built-in relation with its columns and per-language coverage.
    fn describe_relation(&self, name: &RelationName) -> RelationLookup;

    /// Lists every query operator in documentation order with its one-line summary.
    fn list_operators(&self) -> OperatorSummaries;

    /// Describes one query operator with its fields, notes, and example.
    fn describe_operator(&self, name: &CatalogText) -> OperatorLookup;

    /// Lists every RyoQL grammar production in documentation order.
    fn grammar(&self) -> GrammarProductions;
}
