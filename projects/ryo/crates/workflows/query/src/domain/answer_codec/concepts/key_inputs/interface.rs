//! Contract for deterministic length-prefixed hashing of rule parameters, observation bindings,
//! module catalogs, host relations, and project-context scope inputs.

use super::types::ProjectKeyInputs;
use crate::domain::admit::types::{AdmittedRuleSpec, HostRelation};
use crate::domain::answer_codec::types::{
    ContentDigest, DigestKey, ScopeLanguageSeed, ScopeRuleSeed,
};
use ryo_relations::description::types::HostedRelation;
use ryo_ryoql::ryo_ql_syntax::schema::QueryModuleCatalog;

/// Deterministic hashing for scope and admission key inputs.
pub(crate) trait KeyInputsServicePort: Send + Sync {
    /// Computes a deterministic length-prefixed digest over a [`QueryModuleCatalog`]'s sources.
    fn catalog_digest(&self, catalog: &QueryModuleCatalog) -> ContentDigest;

    /// Computes a deterministic length-prefixed digest of one caller-supplied [`HostRelation`],
    /// covering its name, ordered columns (name + kind), and every cell value.
    fn host_relation_digest(&self, relation: &HostRelation) -> ContentDigest;

    /// Computes a deterministic length-prefixed digest over project authority, given project
    /// inventory, search scope, and corpus backing mode.
    fn digest_project_inputs(&self, inputs: &ProjectKeyInputs<'_>) -> ContentDigest;

    /// Builds one [`ScopeRuleSeed`] from `spec` and its precomputed module catalog digest.
    fn build_scope_rule(
        &self,
        spec: &AdmittedRuleSpec,
        module_digest: ContentDigest,
    ) -> ScopeRuleSeed;

    /// Computes a deterministic admission cache key from pre-built rule seeds, host schemas, and
    /// language seeds without re-hashing module catalogs or rule parameters.
    fn group_admission_key_from_rules(
        &self,
        rules: &[ScopeRuleSeed],
        hosted: &[HostedRelation],
        languages: &[ScopeLanguageSeed],
    ) -> DigestKey;
}
