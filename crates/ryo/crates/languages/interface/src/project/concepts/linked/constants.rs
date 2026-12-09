//! Measuring count and outcome constants for `LinkedProject`.

use instrumentation::{CountName, OutcomeName, count_literal, outcome_literal};

/// Count name for candidate entries appended by `file_entries`.
pub(super) const COUNT_ENTRIES: CountName = count_literal(b"entries");

/// Count name for refused manifests returned by `project`.
pub(super) const COUNT_REFUSED: CountName = count_literal(b"refused");

/// Outcome recorded when project resolution succeeds.
pub(super) const OUTCOME_RESOLVED: OutcomeName = outcome_literal(b"resolved");

/// Outcome recorded when project resolution returns `ProjectError::Context`.
pub(super) const OUTCOME_CONTEXT: OutcomeName = outcome_literal(b"context");

/// Outcome recorded when project resolution returns `ProjectError::Manifest`.
pub(super) const OUTCOME_MANIFEST: OutcomeName = outcome_literal(b"manifest");

/// Outcome recorded when per-file project resolution returns `ProjectError::Unsupported`.
pub(super) const OUTCOME_UNSUPPORTED: OutcomeName = outcome_literal(b"unsupported");
