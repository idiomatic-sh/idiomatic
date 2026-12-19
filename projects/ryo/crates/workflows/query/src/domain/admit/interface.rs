//! Pure request admission contract: host relation validation, compatible-group partitioning,
//! source-language resolution, observation compatibility, parameter typing, and refusal routing.

use super::errors::AdmitError;
use super::types::{
    AdmittedRuleSpec, CompatibleGroup, HostRelation, ParameterValue, RefusalDisposition,
    ResolvedSourceLanguage, RuleOrdinalMap, SlotHosted, SourceLanguage,
};
use ryo_operators::compare::types::PlanConstant;
use ryo_plan::lower::types::ContextObservation;
use ryo_programs::load::errors::RuleRefusal;
use ryo_relations::description::types::{HostedRelation, LanguageName};

/// Pure admission operations for query request validation, partitioning, and rule normalization.
pub(crate) trait AdmitServicePort: Send + Sync {
    /// Validates a request's host relations for unique names, matching row widths, and matching cell
    /// kinds, returning the validated [`HostedRelation`] declarations in input order.
    ///
    /// # Errors
    ///
    /// Returns [`AdmitError::DuplicateHostRelation`], [`AdmitError::HostRowWidth`], or
    /// [`AdmitError::HostCellKind`] on the first schema violation.
    fn validate_host_relations(
        &self,
        relations: &[HostRelation],
    ) -> Result<Vec<HostedRelation>, AdmitError>;

    /// Partitions validated request slots into compatible load groups in first-occurrence order.
    fn partition_compatible_groups(&self, slot_hosted: &[SlotHosted]) -> Vec<CompatibleGroup>;

    /// Resolves a request's [`SourceLanguage`] against linked language names in connection order.
    ///
    /// # Errors
    ///
    /// Returns [`AdmitError::SourceLanguage`] when a named language is not present in `languages`.
    fn resolve_source_language(
        &self,
        requested: &SourceLanguage,
        languages: &[LanguageName],
    ) -> Result<ResolvedSourceLanguage, AdmitError>;

    /// Assigns deterministic zero-based rule ordinals to a slice of rules.
    fn assign_rule_ordinals(&self, rules: &[AdmittedRuleSpec]) -> RuleOrdinalMap;

    /// Resolves every consumer rule's observation declarations against the request's candidate
    /// producers in consumer and producer order.
    ///
    /// # Errors
    ///
    /// Returns [`AdmitError::ObservationBindings`] when a named producer is missing, incompatible,
    /// or when an observation resolves to zero producers.
    fn resolve_observations(
        &self,
        rules: &[AdmittedRuleSpec],
        ordinals: &RuleOrdinalMap,
    ) -> Result<Vec<Vec<ContextObservation>>, AdmitError>;

    /// Converts a typed [`ParameterValue`] into a kernel [`PlanConstant`].
    fn parameter_value_to_constant(&self, value: &ParameterValue) -> PlanConstant;

    /// Classifies a load-time [`RuleRefusal`] into its direct error or refusal-port consultation
    /// path.
    fn classify_rule_refusal(&self, refusal: &RuleRefusal) -> RefusalDisposition;
}
