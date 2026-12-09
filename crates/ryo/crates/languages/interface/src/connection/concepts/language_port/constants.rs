//! Constant refusal messages of the linked `LanguagePort` adapter.

/// Refusal when two languages name different manifests omitted from the run's file list.
pub(crate) const TWO_LANGUAGES_UNLISTED: &str =
    "two languages name different manifests the run does not list";

/// Refusal when a language returns an observation receipt that differs from the engine's batch.
pub(crate) const OBSERVATION_RECEIPT_DIFFERS: &str =
    "project observation receipt differs from the engine's batch";
