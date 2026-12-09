//! Constant refusal messages and measuring count names of the linked `LanguagePort` adapter.

use instrumentation::{CountName, count_literal};

/// Refusal when two languages name different manifests omitted from the run's file list.
pub(crate) const TWO_LANGUAGES_UNLISTED: &str =
    "two languages name different manifests the run does not list";

/// Refusal when a language returns an observation receipt that differs from the engine's batch.
pub(crate) const OBSERVATION_RECEIPT_DIFFERS: &str =
    "project observation receipt differs from the engine's batch";

/// Measurement count name for consulted project dependencies.
pub(super) const COUNT_CONSULTED: CountName = count_literal(b"consulted");

/// Measurement count name for collected candidate project entries.
pub(super) const COUNT_ENTRIES: CountName = count_literal(b"entries");
